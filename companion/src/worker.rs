//! The thread that owns the device. The window sends it requests and gets events back, so a slow
//! sweep never freezes the window.

use crate::audio::{Demod, Player};
use crate::protocol::{first_number, Device};
use crate::sim::SimDevice;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct ScanSettings {
    pub start: u64,
    pub stop: u64,
    pub points: usize,
    /// kHz, None for automatic
    pub rbw_khz: Option<f32>,
    /// dB, None for automatic
    pub atten_db: Option<u8>,
    /// None on a tinySA without one
    pub lna: Option<bool>,
    /// Removal of mirrors and spurs, None on a tinySA without Ultra mode
    pub spur: Option<Spur>,
}

/// Mirror and spur removal: every point measured more than once at different settings
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spur {
    Auto,
    Off,
    On,
}

impl Spur {
    pub fn arg(self) -> &'static str {
        match self {
            Spur::Auto => "auto",
            Spur::Off => "off",
            Spur::On => "on",
        }
    }
}

/// What the tinySA says to "ultra" without arguments. The task-screen firmware answers "ultra on" or
/// "ultra off"; the stock firmware only shows how the command is used.
pub fn ultra_state(reply: &str) -> Option<bool> {
    reply.lines().map(str::trim).find_map(|l| match l {
        "ultra on" => Some(true),
        "ultra off" => Some(false),
        _ => None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadioMode {
    Am,
    Fm,
    Nfm,
}

impl RadioMode {
    /// Filter width in kHz, and how far off the station to tune to put it on the filter's edge
    pub fn tuning(self) -> (f32, u64) {
        match self {
            RadioMode::Am => (10.0, 0),
            RadioMode::Fm => (300.0, 150_000),
            RadioMode::Nfm => (30.0, 15_000),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadioSettings {
    pub freq: u64,
    pub mode: RadioMode,
    /// For the Decode tab: its own filter width (kHz) and offset (Hz) in place of the mode's
    pub tune: Option<(f32, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Activity {
    Idle,
    /// Sweep again and again
    Sweep,
    /// Fetch the device's screen again and again
    Mirror,
    /// Play the radio through the PC's sound output
    Radio,
}

pub enum Request {
    Connect(Option<String>), // port name, None for the simulated device
    Disconnect,
    Settings(ScanSettings),
    Activity(Activity),
    SingleSweep,
    Capture,
    Touch(usize, usize),
    Release,
    /// A command from the console: the reply comes back as an event
    Command(String),
    /// Commands of the program itself: only trouble is reported
    Run(Vec<String>),
    /// Ask the tinySA for the sweep range set on it
    ReadRange,
    ReadInfo,
    /// Ask whether Ultra mode is enabled
    ReadUltra,
    /// Enable or disable Ultra mode and keep it in the tinySA's configuration
    SetUltra(bool),
    Radio(RadioSettings),
    Volume(f32),
    /// Write the radio's sound to this WAV file from now on, None to stop
    RecordAudio(Option<std::path::PathBuf>),
    /// Station presets as station commands; the answer to the last one is reported
    PushStations(Vec<String>),
}

pub enum Event {
    Connected { name: String, version: String, width: usize, height: usize },
    Disconnected(Option<String>),
    Sweep { start: u64, stop: u64, dbm: Vec<f32>, took: Duration },
    Screen { width: usize, height: usize, rgb: Vec<u8> },
    Reply { command: String, text: String },
    /// The tinySA refused the sweep
    Error(String),
    Notice(String),
    Battery(f32),
    DeviceRange(u64, u64),
    Info(String),
    /// The level samples of the radio stream as they came, for the Decode tab
    Samples(Vec<i16>),
    /// A weather radio alert was decoded from the sound: what it says, and its raw header
    WeatherAlert(String, String),
    /// Ultra mode enabled or not, None when the firmware does not say
    Ultra(Option<bool>),
    /// The radio started or stopped, with the reason when it stopped by itself
    Radio(bool, String),
    /// Loudest sample of the last moment, 0 to 1
    AudioLevel(f32),
}

pub fn open_port(name: &str) -> std::io::Result<Device> {
    let port = serialport::new(name, 115_200)
        .timeout(Duration::from_millis(20))
        .open()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("cannot open {name}: {e}")))?;
    Device::open(Box::new(port))
}

pub fn open(target: &Option<String>) -> std::io::Result<Device> {
    match target {
        Some(name) => open_port(name),
        None => Device::open(Box::new(SimDevice::new())),
    }
}

/// Serial ports that could be a tinySA: USB ones first; on macOS only the "cu." name of each.
pub fn list_ports() -> Vec<String> {
    let mut ports: Vec<(bool, String)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.port_name.contains("/dev/tty.") && !p.port_name.contains("Bluetooth") && !p.port_name.contains("debug-console"))
        .map(|p| {
            let usb = p.port_name.contains("usbmodem") || p.port_name.contains("ttyACM");
            (!usb, p.port_name)
        })
        .collect();
    ports.sort();
    ports.into_iter().map(|p| p.1).collect()
}

struct Worker {
    device: Option<Device>,
    settings: Option<ScanSettings>,
    applied: (Option<Option<f32>>, Option<Option<u8>>, Option<bool>, Option<Spur>),
    activity: Activity,
    radio: Option<RadioSettings>,
    streaming: bool,
    last_audio: Instant,
    last_level: Instant,
    peak: f32,
    player: Option<Player>,
    demod: Demod,
    last_battery: Option<Instant>,
    events: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    same: crate::same::Same,
    wav: Option<Wav>,
}

/// A WAV file being written: 16 bit, one channel. The sizes in its header are filled in at the end.
struct Wav {
    file: std::fs::File,
    samples: u32,
    path: std::path::PathBuf,
}

impl Wav {
    /// The rate the tinySA really sends at (measured: 8228 a second, nominal 8333)
    const RATE: u32 = 8228;

    fn create(path: std::path::PathBuf) -> std::io::Result<Wav> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = std::fs::File::create(&path)?;
        file.write_all(&wav_header(0, Self::RATE))?;
        Ok(Wav { file, samples: 0, path })
    }

    fn write(&mut self, sound: &[f32]) -> std::io::Result<()> {
        use std::io::Write;
        let bytes: Vec<u8> = sound.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        self.samples += sound.len() as u32;
        self.file.write_all(&bytes)
    }

    fn finish(mut self) -> std::io::Result<(std::path::PathBuf, f32)> {
        use std::io::{Seek, Write};
        self.file.seek(std::io::SeekFrom::Start(0))?;
        self.file.write_all(&wav_header(self.samples, Self::RATE))?;
        Ok((self.path, self.samples as f32 / Self::RATE as f32))
    }
}

pub fn wav_header(samples: u32, rate: u32) -> Vec<u8> {
    let data = samples * 2;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF");
    h.extend((36 + data).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes()); // PCM
    h.extend(1u16.to_le_bytes()); // one channel
    h.extend(rate.to_le_bytes());
    h.extend((rate * 2).to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend(b"data");
    h.extend(data.to_le_bytes());
    h
}

impl Worker {
    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
        (self.wake)();
    }

    /// Any failure on the link ends the connection: after a timeout the two sides are out of step.
    fn lost(&mut self, what: &str, e: std::io::Error) {
        self.device = None;
        self.activity = Activity::Idle;
        self.streaming = false;
        self.player = None;
        if let Some(w) = self.wav.take() {
            let _ = w.finish(); // what was recorded stays playable
        }
        self.emit(Event::Disconnected(Some(format!("{what}: {e}"))));
    }

    fn sweep(&mut self) {
        let (Some(dev), Some(s)) = (self.device.as_mut(), self.settings.clone()) else { return };
        let mut result = Ok(());
        if self.applied.0 != Some(s.rbw_khz) {
            let arg = s.rbw_khz.map(|v| v.to_string()).unwrap_or("auto".into());
            result = dev.command(&format!("rbw {arg}")).map(|_| ());
            self.applied.0 = Some(s.rbw_khz);
        }
        if result.is_ok() && self.applied.1 != Some(s.atten_db) {
            let arg = s.atten_db.map(|v| v.to_string()).unwrap_or("auto".into());
            result = dev.command(&format!("attenuate {arg}")).map(|_| ());
            self.applied.1 = Some(s.atten_db);
        }
        if let (true, Some(lna)) = (result.is_ok() && self.applied.2 != s.lna, s.lna) {
            result = dev.command(if lna { "lna on" } else { "lna off" }).map(|_| ());
            self.applied.2 = s.lna;
        }
        if let (true, Some(spur)) = (result.is_ok() && self.applied.3 != s.spur, s.spur) {
            result = dev.command(&format!("spur {}", spur.arg())).map(|_| ());
            self.applied.3 = s.spur;
        }
        let t = Instant::now();
        match result.and_then(|_| dev.scan(s.start, s.stop, s.points)) {
            Ok(dbm) => {
                let took = t.elapsed();
                self.emit(Event::Sweep { start: s.start, stop: s.stop, dbm, took });
                if took < Duration::from_millis(100) {
                    std::thread::sleep(Duration::from_millis(100) - took); // the demo device is instant
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Other => {
                self.activity = Activity::Idle; // the device said no: keep the connection
                self.emit(Event::Error(e.to_string()));
            }
            Err(e) => self.lost("sweep", e),
        }
    }

    fn capture(&mut self) {
        let Some(dev) = self.device.as_mut() else { return };
        let (width, height) = (dev.width, dev.height);
        match dev.capture() {
            Ok(rgb) => self.emit(Event::Screen { width, height, rgb }),
            Err(e) => self.lost("screen", e),
        }
    }

    fn battery(&mut self) {
        if self.last_battery.is_some_and(|t| t.elapsed() < Duration::from_secs(6)) {
            return;
        }
        self.last_battery = Some(Instant::now());
        let Some(dev) = self.device.as_mut() else { return };
        match dev.command("vbat") {
            Ok(text) => {
                if let Some(mv) = first_number(&text) {
                    self.emit(Event::Battery(mv / 1000.0));
                }
            }
            Err(e) => self.lost("battery", e),
        }
    }

    fn stop_audio(&mut self) {
        if !self.streaming {
            return;
        }
        self.streaming = false;
        if let Some(Err(e)) = self.device.as_mut().map(|d| d.audio_stop()) {
            self.lost("radio", e);
        }
    }

    fn radio_off(&mut self, why: &str) {
        self.stop_audio();
        self.player = None;
        if self.activity == Activity::Radio {
            self.activity = Activity::Idle;
        }
        self.emit(Event::Radio(false, why.to_string()));
    }

    /// One turn of the radio: start the stream when it is not running, then pass on what arrived.
    fn radio_step(&mut self) {
        let Some(r) = self.radio else { return };
        if self.device.is_none() {
            return;
        }
        if !self.streaming {
            if self.player.is_none() {
                match Player::new() {
                    Ok(p) => self.player = Some(p),
                    Err(e) => return self.radio_off(&e),
                }
            }
            let (rbw, offset) = r.tune.unwrap_or(r.mode.tuning());
            match self.device.as_mut().unwrap().audio_start(r.freq + offset, rbw) {
                Ok(()) => {
                    self.streaming = true;
                    self.last_audio = Instant::now();
                    self.emit(Event::Radio(true, String::new()));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Other => return self.radio_off(&e.to_string()),
                Err(e) => return self.lost("radio", e),
            }
        }
        let mut samples = Vec::new();
        if let Err(e) = self.device.as_mut().unwrap().audio_read(&mut samples) {
            return self.lost("radio", e);
        }
        if samples.is_empty() {
            if self.last_audio.elapsed() > Duration::from_millis(1500) {
                // touching the tinySA ends the stream
                self.radio_off("The tinySA stopped sending audio (was it touched?)");
            }
            return;
        }
        self.last_audio = Instant::now();
        self.emit(Event::Samples(samples.clone()));
        let sound: Vec<f32> = samples.iter().map(|&s| self.demod.process(s)).collect();
        self.peak = sound.iter().fold(self.peak, |m, v| m.max(v.abs()));
        if let Some(p) = &self.player {
            p.push(&sound);
        }
        if let Some(Err(e)) = self.wav.as_mut().map(|w| w.write(&sound)) {
            self.wav = None;
            self.emit(Event::Notice(format!("The sound recording stopped: {e}")));
        }
        for &v in &sound {
            match self.same.sample(v) {
                Some(crate::same::Heard::Alert(h)) => self.emit(Event::WeatherAlert(crate::same::describe(&h), h)),
                Some(crate::same::Heard::End) => self.emit(Event::WeatherAlert("End of the alert message".into(), "NNNN".into())),
                None => {}
            }
        }
        if self.last_level.elapsed() > Duration::from_millis(100) {
            self.last_level = Instant::now();
            self.emit(Event::AudioLevel(self.peak));
            self.peak = 0.0;
        }
    }

    fn handle(&mut self, r: Request) {
        if let Request::Volume(v) = r {
            self.demod.volume = v;
            return;
        }
        if let Request::RecordAudio(path) = r {
            if let Some(w) = self.wav.take() {
                match w.finish() {
                    Ok((p, secs)) => self.emit(Event::Notice(format!("Saved {secs:.0} s of sound in {}", p.display()))),
                    Err(e) => self.emit(Event::Notice(format!("Could not finish the sound file: {e}"))),
                }
            }
            if let Some(p) = path {
                match Wav::create(p) {
                    Ok(w) => self.wav = Some(w),
                    Err(e) => self.emit(Event::Notice(format!("Could not record the sound: {e}"))),
                }
            }
            return;
        }
        self.stop_audio(); // everything else needs the link, or changes what is played
        match r {
            Request::Connect(target) => {
                self.device = None;
                self.player = None;
                self.applied = (None, None, None, None);
                self.last_battery = None;
                match open(&target) {
                    Ok(d) => {
                        let name = target.unwrap_or("demo device".into());
                        self.emit(Event::Connected { name, version: d.version.clone(), width: d.width, height: d.height });
                        self.device = Some(d);
                    }
                    Err(e) => self.emit(Event::Disconnected(Some(e.to_string()))),
                }
            }
            Request::Disconnect => {
                self.device = None;
                self.player = None;
                self.activity = Activity::Idle;
                self.emit(Event::Disconnected(None));
            }
            Request::Settings(s) => self.settings = Some(s),
            Request::Activity(a) => {
                if self.activity == Activity::Radio && a != Activity::Radio {
                    self.player = None;
                }
                self.activity = a;
            }
            Request::SingleSweep => self.sweep(),
            Request::Capture => self.capture(),
            Request::Touch(x, y) => {
                if let Some(Err(e)) = self.device.as_mut().map(|d| d.touch(x, y)) {
                    self.lost("touch", e);
                }
            }
            Request::Release => {
                if let Some(Err(e)) = self.device.as_mut().map(|d| d.release()) {
                    self.lost("release", e);
                }
            }
            Request::Command(command) => {
                let Some(dev) = self.device.as_mut() else { return };
                self.applied = (None, None, None, None); // it may have changed what we set
                match dev.command_timeout(&command, Duration::from_secs(20)) {
                    Ok(text) => self.emit(Event::Reply { command, text }),
                    Err(e) => self.lost("command", e),
                }
            }
            Request::Run(commands) => {
                self.applied = (None, None, None, None);
                for command in commands {
                    let Some(dev) = self.device.as_mut() else { return };
                    match dev.command(&command) {
                        // a reply to a setting is the usage text: the tinySA did not take it
                        Ok(text) if text.contains("usage") || text.ends_with('?') => {
                            self.emit(Event::Notice(format!("The tinySA did not accept \"{command}\"")))
                        }
                        Ok(_) => {}
                        Err(e) => return self.lost("command", e),
                    }
                }
            }
            Request::ReadRange => {
                let Some(dev) = self.device.as_mut() else { return };
                match dev.command("sweep") {
                    Ok(text) => {
                        let n: Vec<u64> = text.split_whitespace().filter_map(|w| w.parse().ok()).collect();
                        if n.len() >= 2 && n[1] > n[0] {
                            self.emit(Event::DeviceRange(n[0], n[1]));
                        } else {
                            self.emit(Event::Notice("The tinySA is set to a single frequency".into()));
                        }
                    }
                    Err(e) => self.lost("command", e),
                }
            }
            Request::ReadInfo => {
                let Some(dev) = self.device.as_mut() else { return };
                match dev.command("info") {
                    Ok(text) => self.emit(Event::Info(text)),
                    Err(e) => self.lost("command", e),
                }
            }
            Request::ReadUltra | Request::SetUltra(_) => {
                let Some(dev) = self.device.as_mut() else { return };
                let mut result = Ok(String::new());
                if let Request::SetUltra(on) = r {
                    result = dev.command(if on { "ultra on" } else { "ultra off" }).and_then(|_| dev.command("saveconfig"));
                }
                match result.and_then(|_| dev.command("ultra")) {
                    Ok(text) => {
                        let state = ultra_state(&text);
                        // A firmware that does not report it took the command all the same
                        let state = match r {
                            Request::SetUltra(on) if state.is_none() => Some(on),
                            _ => state,
                        };
                        self.emit(Event::Ultra(state));
                    }
                    Err(e) => self.lost("command", e),
                }
            }
            Request::PushStations(commands) => {
                let mut last = String::new();
                for command in commands {
                    let Some(dev) = self.device.as_mut() else { return };
                    match dev.command(&command) {
                        Ok(text) if text.ends_with('?') => {
                            return self.emit(Event::Notice("This firmware does not take presets (it needs the task-screen firmware)".into()));
                        }
                        Ok(text) if text.contains("usage") || text.contains("no room") => {
                            return self.emit(Event::Notice(format!("The tinySA did not accept \"{command}\"")));
                        }
                        Ok(text) => last = text,
                        Err(e) => return self.lost("command", e),
                    }
                }
                self.emit(Event::Notice(if last.contains("saved") {
                    "Presets sent to the tinySA and saved on its SD card".into()
                } else {
                    "Presets sent to the tinySA. No SD card in it: they last until it is switched off".into()
                }));
            }
            Request::Radio(r) => self.radio = Some(r),
            Request::Volume(_) | Request::RecordAudio(_) => {}
        }
    }
}

pub fn run(requests: Receiver<Request>, events: Sender<Event>, wake: Box<dyn Fn() + Send>) {
    let mut w = Worker {
        device: None,
        settings: None,
        applied: (None, None, None, None),
        activity: Activity::Idle,
        radio: None,
        streaming: false,
        last_audio: Instant::now(),
        last_level: Instant::now(),
        peak: 0.0,
        player: None,
        demod: Demod::new(),
        last_battery: None,
        events,
        wake,
        same: crate::same::Same::new(),
        wav: None,
    };
    loop {
        // Everything asked for comes before the next sweep or screen, so the controls feel direct
        let busy = w.device.is_some() && w.activity != Activity::Idle;
        let first = if busy {
            match requests.try_recv() {
                Ok(r) => Some(r),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(_) => return,
            }
        } else {
            match requests.recv_timeout(Duration::from_millis(200)) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        };
        if let Some(r) = first {
            w.handle(r);
            while let Ok(r) = requests.try_recv() {
                w.handle(r);
            }
        }
        if w.device.is_some() {
            match w.activity {
                Activity::Sweep => {
                    w.battery();
                    w.sweep();
                }
                Activity::Mirror => {
                    w.battery();
                    w.capture();
                    std::thread::sleep(Duration::from_millis(150));
                }
                Activity::Radio => w.radio_step(),
                Activity::Idle => w.battery(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// The whole path the window uses, on the simulated tinySA: sweep, presets, generator, radio
    #[test]
    fn wav_header_is_right() {
        let h = wav_header(8228, 8228);
        assert_eq!(h.len(), 44);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(h[4..8].try_into().unwrap()), 36 + 16456);
        assert_eq!(u32::from_le_bytes(h[24..28].try_into().unwrap()), 8228);
        assert_eq!(u32::from_le_bytes(h[40..44].try_into().unwrap()), 16456);
    }

    #[test]
    fn worker_serves_the_window() {
        let (req, worker_req) = channel();
        let (worker_ev, ev) = channel();
        let t = std::thread::spawn(move || run(worker_req, worker_ev, Box::new(|| {})));
        let wait = |what: &str, ok: &dyn Fn(&Event) -> bool| loop {
            match ev.recv_timeout(Duration::from_secs(10)) {
                Ok(e) if ok(&e) => return e,
                Ok(_) => {}
                Err(_) => panic!("no {what}"),
            }
        };
        req.send(Request::Connect(None)).unwrap();
        wait("connection", &|e| matches!(e, Event::Connected { .. }));
        req.send(Request::Settings(ScanSettings { start: 87_500_000, stop: 108_000_000, points: 290, rbw_khz: None, atten_db: None, lna: Some(false), spur: Some(Spur::Off) })).unwrap();
        req.send(Request::Activity(Activity::Sweep)).unwrap();
        wait("sweep", &|e| matches!(e, Event::Sweep { dbm, .. } if dbm.len() == 290));
        req.send(Request::ReadUltra).unwrap();
        wait("ultra", &|e| matches!(e, Event::Ultra(Some(true))));
        req.send(Request::SetUltra(false)).unwrap();
        wait("ultra off", &|e| matches!(e, Event::Ultra(Some(false))));
        req.send(Request::SetUltra(true)).unwrap();
        wait("ultra on", &|e| matches!(e, Event::Ultra(Some(true))));
        req.send(Request::ReadRange).unwrap();
        wait("range", &|e| matches!(e, Event::DeviceRange(144_000_000, 148_000_000)));
        req.send(Request::PushStations(vec!["station clear".into(), "station add 88500000 fm KUT".into(), "station save".into()])).unwrap();
        wait("presets", &|e| matches!(e, Event::Notice(t) if t.contains("saved on its SD card")));
        // the radio plays, and stops for a command
        req.send(Request::Radio(RadioSettings { freq: 98_100_000, mode: RadioMode::Fm, tune: None })).unwrap();
        req.send(Request::Activity(Activity::Radio)).unwrap();
        match wait("radio", &|e| matches!(e, Event::Radio(..))) {
            Event::Radio(true, _) => {
                wait("sound", &|e| matches!(e, Event::AudioLevel(v) if *v > 0.05));
            }
            Event::Radio(false, why) => assert!(why.contains("sound output"), "{why}"), // a machine without sound
            _ => unreachable!(),
        }
        req.send(Request::Command("version".into())).unwrap();
        wait("reply", &|e| matches!(e, Event::Reply { text, .. } if text.contains("tinySA4")));
        // while it generates there is no radio
        req.send(Request::Activity(Activity::Idle)).unwrap();
        req.send(Request::Run(vec!["mode low output".into(), "output off".into(), "freq 10000000".into(), "level -60".into()])).unwrap();
        req.send(Request::Activity(Activity::Radio)).unwrap();
        wait("refusal", &|e| matches!(e, Event::Radio(false, _)));
        drop(req);
        t.join().unwrap();
    }
}
