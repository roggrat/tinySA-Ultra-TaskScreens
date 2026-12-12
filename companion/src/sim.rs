//! A made-up tinySA Ultra that speaks the serial protocol, for `--demo` and for the tests.
//! It has a few signals in the air and a screen with a test picture that shows where it was touched.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::time::Instant;

pub struct SimDevice {
    input: Vec<u8>,
    output: VecDeque<u8>,
    seed: u32,
    rbw_khz: f32,
    atten: f32,
    touch: Option<(usize, usize)>,
    generating: bool,
    /// Since when audio is being sent, and how many samples went out
    audio: Option<(Instant, u64)>,
    /// A signal to decode, repeated, for the frequencies the Decode tab looks at
    script: Vec<f32>,
    tap: crate::decode::Tap,
    pub log: Vec<String>,
    /// dB added to every signal, to try the overload warning: TINYSA_DEMO_BOOST=45
    boost: f64,
    ultra: bool,
    spur: bool,
}

const SIGNALS: &[(f64, f64, f64)] = &[
    // centre Hz, level dBm, width Hz
    (88.5e6, -48.0, 180e3), (94.9e6, -55.0, 180e3), (98.1e6, -42.0, 180e3), (101.7e6, -63.0, 180e3),
    (106.3e6, -51.0, 180e3), (146.52e6, -72.0, 12e3), (162.55e6, -68.0, 12e3), (433.92e6, -60.0, 30e3),
    (10e6, -30.0, 1e3), (20e6, -75.0, 1e3), (30e6, -82.0, 1e3),
    // these need Ultra mode
    (1090e6, -70.0, 2e6), (1296.1e6, -78.0, 12e3), (2437e6, -62.0, 18e6), (5220e6, -74.0, 18e6),
];

impl SimDevice {
    pub fn new() -> SimDevice {
        let mut d = SimDevice { input: Vec::new(), output: VecDeque::new(), seed: 1, rbw_khz: 0.0, atten: 0.0, touch: None, generating: false, audio: None, script: Vec::new(), tap: Default::default(), log: Vec::new(), boost: 0.0, ultra: true, spur: true };
        d.ultra = std::env::var("TINYSA_DEMO_ULTRA").map_or(true, |v| v != "off");
        d.boost = std::env::var("TINYSA_DEMO_BOOST").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        d.output.extend(b"\r\ntinySA Shell\r\nch> ");
        d
    }

    fn noise(&mut self) -> f64 {
        let mut s = 0.0;
        for _ in 0..4 {
            self.seed = self.seed.wrapping_mul(1103515245).wrapping_add(12345);
            s += ((self.seed >> 8) & 0xffff) as f64 / 65536.0 - 0.5;
        }
        s
    }

    fn level(&mut self, f: f64, rbw: f64) -> f64 {
        let mut p = 10f64.powf((-155.0 + 10.0 * rbw.log10()) / 10.0);
        for &(c, lvl, w) in SIGNALS {
            if c > 800e6 && !self.ultra {
                continue;
            }
            let d = ((f - c).abs() - w / 2.0).max(0.0);
            let a = if d < rbw / 2.0 { 0.0 } else { 60.0 * (d / (rbw / 2.0)).log10() + 6.0 };
            p += 10f64.powf((lvl + self.boost - a) / 10.0);
            if c > 800e6 && !self.spur {
                // without spur removal a mirror of the signal shows beside it
                let d = ((f - c - 2.0 * 21.4e6).abs() - w / 2.0).max(0.0);
                let a = if d < rbw / 2.0 { 0.0 } else { 60.0 * (d / (rbw / 2.0)).log10() + 6.0 };
                p += 10f64.powf((lvl + self.boost - 12.0 - a) / 10.0);
            }
        }
        10.0 * p.log10() + self.noise() * 3.0
    }

    fn reply(&mut self, text: &str) {
        self.output.extend(text.replace('\n', "\r\n").as_bytes());
        if !text.is_empty() {
            self.output.extend(b"\r\n");
        }
    }

    fn run(&mut self, line: &str) {
        self.log.push(line.to_string());
        self.output.extend(line.as_bytes());
        self.output.extend(b"\r\n");
        let a: Vec<&str> = line.split_whitespace().collect();
        match a.first().copied() {
            None => {}
            Some("version") => self.reply("tinySA4_v1.4-demo\nHW Version:V0.4.5.1.1 (simulated)"),
            Some("zero") => self.reply("usage: zero {level}\n174dBm"),
            Some("vbat") => self.reply("4100 mV"),
            Some("rbw") => match a.get(1) {
                Some(&"auto") => self.rbw_khz = 0.0,
                Some(v) => self.rbw_khz = v.parse().unwrap_or(0.0),
                None => self.reply("usage: rbw 0.2..850|auto\n300kHz"),
            },
            Some("attenuate") => match a.get(1) {
                Some(&"auto") => self.atten = 0.0,
                Some(v) => self.atten = v.parse().unwrap_or(0.0),
                None => self.reply("usage: attenuate 0..31|auto\n0.00"),
            },
            Some("info") => self.reply("tinySA ULTRA (simulated)\n2019-2024 Copyright @Erik Kaashoek\nPlatform: STM32F303xC"),
            Some("sweep") if a.len() == 1 => self.reply("144000000 148000000 450"),
            Some("ultra") => match a.get(1) {
                Some(&"on") => self.ultra = true,
                Some(&"off") => self.ultra = false,
                Some(_) => {}
                None => self.reply(if self.ultra { "ultra on" } else { "ultra off" }),
            },
            Some("spur") => self.spur = a.get(1) != Some(&"off"),
            Some("mode") => self.generating = a.contains(&"output"),
            Some("output") | Some("freq") | Some("level") | Some("modulation") | Some("lna") | Some("time") | Some("saveconfig") | Some("sweep") => {}
            Some("audio") if a.len() >= 2 => {
                if self.generating {
                    self.reply("audio needs the spectrum analyzer mode");
                } else {
                    self.output.push_back(b'{');
                    self.audio = Some((Instant::now(), 0));
                    use crate::decode::synth::*;
                    let mhz = a[1].parse::<f64>().unwrap_or(0.0) / 1e6;
                    let parts: Vec<Vec<f32>> = if (433.0..435.0).contains(&mhz) {
                        vec![quiet(1500.0), nexus(77, 214, 55, 1), quiet(2500.0), ev1527(0xA5C3E, 4), quiet(1500.0)]
                    } else if (314.0..316.0).contains(&mhz) {
                        vec![quiet(2500.0), steady(14.0), quiet(500.0)]
                    } else if (152.0..160.0).contains(&mhz) {
                        vec![quiet(1500.0), pocsag(1200.0, 2), quiet(4000.0)]
                    } else if (144.0..146.0).contains(&mhz) {
                        vec![quiet(1500.0), aprs("N0CALL-9", "APRS", "!3015.00N/09745.00W>demo packet"), quiet(2500.0)]
                    } else if a.get(2) == Some(&"3") {
                        vec![morse("CQ CQ DE N0CALL K", 18.0), quiet(1500.0)]
                    } else {
                        Vec::new()
                    };
                    self.script = parts.concat();
                    self.tap = Default::default();
                    return; // no prompt: the stream runs until the next command
                }
            }
            Some("station") if a.get(1) == Some(&"save") => self.reply("saved 2"),
            Some("station") => {}
            Some("band") if a.get(1) == Some(&"save") => self.reply("saved 1"),
            Some("band") => {}
            Some("touch") if a.len() == 3 => self.touch = Some((a[1].parse().unwrap_or(0), a[2].parse().unwrap_or(0))),
            Some("release") => {}
            Some("scanraw") if a.len() >= 3 => {
                let (start, stop): (f64, f64) = (a[1].parse().unwrap_or(0.0), a[2].parse().unwrap_or(0.0));
                let points: usize = a.get(3).and_then(|p| p.parse().ok()).unwrap_or(450);
                assert!(a.len() <= 5, "scanraw takes at most four arguments");
                if start > stop {
                    self.reply("frequency range is invalid");
                } else {
                    let step = (stop - start) / points as f64;
                    let rbw = if self.rbw_khz > 0.0 { self.rbw_khz as f64 * 1000.0 } else { step.clamp(200.0, 850e3) };
                    self.output.push_back(b'{');
                    for i in 0..points {
                        let dbm = self.level(start + step * i as f64, rbw);
                        let raw = ((dbm + 174.0) * 32.0).round() as i16;
                        self.output.push_back(b'x');
                        self.output.extend(raw.to_le_bytes());
                    }
                    self.output.push_back(b'}');
                }
            }
            Some("capture") => {
                let (tx, ty) = self.touch.unwrap_or((9999, 9999));
                for y in 0..320usize {
                    for x in 0..480usize {
                        let near = x.abs_diff(tx) < 12 && y.abs_diff(ty) < 12;
                        let grid = x % 60 == 0 || y % 40 == 0;
                        let v: u16 = if near { 0xffe0 } else if grid { 0x4208 } else if y < 30 { 0x02b3 } else { 0x0841 + ((x / 60) as u16) };
                        self.output.extend(v.to_be_bytes());
                    }
                }
            }
            Some(other) => self.reply(&format!("{other}?")),
        }
        self.output.extend(b"ch> ");
    }
}

impl Write for SimDevice {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &b in buf {
            if b == b'\r' {
                self.audio = None; // any command ends the audio
                let line = String::from_utf8_lossy(&self.input).to_string();
                self.input.clear();
                self.run(&line);
            } else {
                self.input.push(b);
            }
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for SimDevice {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let (Some((since, sent)), true) = (self.audio, self.output.is_empty()) {
            // a station with a 1 kHz tone, 50% AM, at the rate of the real thing
            let due = (since.elapsed().as_secs_f64() * crate::audio::RATE) as u64;
            for n in sent..due {
                if !self.script.is_empty() {
                    // the stronger the signal, the less the noise moves the level
                    let up = self.script[n as usize % self.script.len()];
                    let db = -95.0 + up + self.noise() as f32 * 2.5 / (1.0 + up / 6.0);
                    let v = self.tap.sample(db);
                    self.output.extend(v.to_le_bytes());
                    continue;
                }
                let a = 1.0 + 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / crate::audio::RATE).sin();
                let v = (20.0 * a.log10() * 512.0 + self.noise() * 40.0) as i16;
                self.output.extend(v.to_le_bytes());
            }
            self.audio = Some((since, due.max(sent)));
        }
        // Hand it out in pieces, as a serial port does
        let n = buf.len().min(self.output.len()).min(700);
        for b in buf.iter_mut().take(n) {
            *b = self.output.pop_front().unwrap();
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Device;

    #[test]
    fn talks_like_a_tinysa() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        assert_eq!(d.version, "tinySA4_v1.4-demo");
        assert_eq!((d.width, d.height, d.zero_level), (480, 320, 174.0));
        assert_eq!(d.command("vbat").unwrap(), "4100 mV");
        assert_eq!(d.command("nonsense").unwrap(), "nonsense?");
    }

    #[test]
    fn scan_finds_the_strong_station() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        let v = d.scan(87_500_000, 108_000_000, 410).unwrap();
        assert_eq!(v.len(), 410);
        let (i, top) = v.iter().enumerate().fold((0, -999f32), |m, (i, &x)| if x > m.1 { (i, x) } else { m });
        let f = 87.5e6 + 20.5e6 / 410.0 * i as f64;
        assert!((f - 98.1e6).abs() < 150e3, "peak at {f}");
        assert!((top + 42.0).abs() < 4.0, "peak level {top}");
        // and the link is in step again afterwards
        assert_eq!(d.command("vbat").unwrap(), "4100 mV");
    }

    #[test]
    fn scan_errors_are_reported() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        let e = d.scan(200, 100, 10).unwrap_err();
        assert!(e.to_string().contains("invalid"), "{e}");
        assert_eq!(d.command("vbat").unwrap(), "4100 mV");
    }

    #[test]
    fn audio_streams_until_the_next_command() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        d.audio_start(1_010_000, 10.0).unwrap();
        let mut samples = Vec::new();
        let t = std::time::Instant::now();
        while samples.len() < 1500 {
            assert!(t.elapsed().as_secs() < 3, "audio too slow");
            d.audio_read(&mut samples).unwrap();
        }
        let rate = samples.len() as f64 / t.elapsed().as_secs_f64();
        assert!((7000.0..9500.0).contains(&rate), "rate {rate}");
        let (lo, hi) = samples.iter().fold((0i16, 0i16), |m, &v| (m.0.min(v), m.1.max(v)));
        assert!(hi > 1500 && lo < -2500, "tone swing {lo} .. {hi}"); // +3.5 dB and -6 dB in 1/512 dB
        d.audio_stop().unwrap();
        assert_eq!(d.command("vbat").unwrap(), "4100 mV");
    }

    /// The whole way: the simulated tinySA sends a sensor and a remote on 433.92 MHz, a Morse
    /// call on shortwave; the decoder reads them from the stream as the Decode tab would
    #[test]
    fn decode_tab_signals_are_read_from_the_stream() {
        use crate::decode::{Decoder, Kind};
        for (kind, freq, want) in [
            (Kind::Pulses, 433_920_000, vec!["21.4 C", "code A5C3E, button 4"]),
            (Kind::Morse, 7_030_000, vec!["CQ CQ DE N0CALL K"]),
            (Kind::Aprs, 144_405_000, vec!["N0CALL-9>APRS: !3015.00N/09745.00W>demo packet"]),
            (Kind::Pager, 152_855_000, vec!["1200 baud, 2 batches"]),
        ] {
            let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
            d.audio_start(freq, kind.tuning().0).unwrap();
            let mut dec = Decoder::new(kind, 12.0);
            let mut found = String::new();
            let t = std::time::Instant::now();
            while !want.iter().all(|w| found.contains(w) || dec.text.contains(w)) {
                assert!(t.elapsed().as_secs() < 14, "{kind:?}: only {found:?} and {:?}", dec.text);
                let mut samples = Vec::new();
                d.audio_read(&mut samples).unwrap();
                found += &dec.feed(&samples).join("\n");
            }
            d.audio_stop().unwrap();
        }
    }

    #[test]
    fn audio_is_refused_while_generating() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        d.command("mode low output").unwrap();
        let e = d.audio_start(1_010_000, 10.0).unwrap_err();
        assert!(e.to_string().contains("analyzer mode"), "{e}");
        d.command("mode low input").unwrap();
        d.audio_start(1_010_000, 10.0).unwrap();
        d.audio_stop().unwrap();
    }

    #[test]
    fn capture_shows_the_touch() {
        let mut d = Device::open(Box::new(SimDevice::new())).unwrap();
        d.touch(100, 200).unwrap();
        let rgb = d.capture().unwrap();
        assert_eq!(rgb.len(), 480 * 320 * 3);
        let at = |x: usize, y: usize| &rgb[(y * 480 + x) * 3..(y * 480 + x) * 3 + 3];
        assert_eq!(at(100, 200), &[255, 255, 0]);
        assert_ne!(at(300, 100), &[255, 255, 0]);
        d.release().unwrap();
        assert_eq!(d.command("vbat").unwrap(), "4100 mV");
    }
}
