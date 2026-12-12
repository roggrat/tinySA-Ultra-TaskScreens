//! The tinySA serial protocol: text commands ending in CR, replies ending in the prompt "ch> ".
//! Everything here works on any `Read + Write`, so the same code talks to a serial port and to the
//! simulated device in `sim.rs`.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

pub const PROMPT: &[u8] = b"ch> ";

/// A byte stream to a device. Reads return `Ok(0)` or a timeout error when nothing is waiting.
pub trait Link: Read + Write + Send {}
impl<T: Read + Write + Send> Link for T {}

pub struct Device {
    link: Box<dyn Link>,
    pub version: String,
    pub width: usize,
    pub height: usize,
    /// Added by the firmware to every raw scan value, in dB (174 on the Ultra, 128 on the basic)
    pub zero_level: f32,
    /// An odd byte of the audio stream, waiting for its other half
    audio_carry: Option<u8>,
}

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::Other, msg.into())
}

/// Screen size from the version text: the Ultra ("tinySA4") is 480x320, the basic 320x240.
pub fn screen_size(version: &str) -> (usize, usize) {
    if version.contains("tinySA4") {
        (480, 320)
    } else {
        (320, 240)
    }
}

/// The first number in a reply, as in "174dBm" or "4233 mV" or "usage: ...\n300kHz"
pub fn first_number(text: &str) -> Option<f32> {
    for line in text.lines().rev() {
        let t = line.trim();
        let end = t
            .char_indices()
            .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && (*c == '-' || *c == '+'))))
            .map(|(i, _)| i)
            .unwrap_or(t.len());
        if end > 0 {
            if let Ok(v) = t[..end].parse::<f32>() {
                return Some(v);
            }
        }
    }
    None
}

/// Raw scan body: 'x', low byte, high byte for every point; value / 32 - zero level is dBm
pub fn decode_scanraw(body: &[u8], zero_level: f32) -> Vec<f32> {
    body.chunks_exact(3)
        .map(|c| i16::from_le_bytes([c[1], c[2]]) as f32 / 32.0 - zero_level)
        .collect()
}

/// Screen capture: big endian RGB565, row by row, to 8 bit RGB
pub fn decode_rgb565(raw: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(raw.len() / 2 * 3);
    for p in raw.chunks_exact(2) {
        let v = u16::from_be_bytes([p[0], p[1]]);
        let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
        rgb.push(((r << 3) | (r >> 2)) as u8);
        rgb.push(((g << 2) | (g >> 4)) as u8);
        rgb.push(((b << 3) | (b >> 2)) as u8);
    }
    rgb
}

impl Device {
    /// Takes over a link, asks the device what it is. Fails when nothing answers like a tinySA.
    pub fn open(link: Box<dyn Link>) -> io::Result<Device> {
        let mut d = Device { link, version: String::new(), width: 480, height: 320, zero_level: 174.0, audio_carry: None };
        // An empty line first: gets rid of a half typed command and of anything still being sent
        d.link.write_all(b"\r")?;
        d.read_until(PROMPT, Duration::from_millis(1500)).ok();
        d.drain();
        let v = d.command("version")?;
        d.version = v.lines().next().unwrap_or("").trim().to_string();
        if !d.version.to_lowercase().contains("tinysa") {
            return Err(err(format!("not a tinySA (it answered {:?})", d.version)));
        }
        (d.width, d.height) = screen_size(&d.version);
        d.zero_level = if d.width == 480 { 174.0 } else { 128.0 };
        if let Some(z) = first_number(&d.command("zero")?) {
            if (50.0..=250.0).contains(&z) {
                d.zero_level = z;
            }
        }
        Ok(d)
    }

    fn drain(&mut self) {
        let mut buf = [0u8; 4096];
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(300) {
            match self.link.read(&mut buf) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    fn read_some(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
        let mut buf = [0u8; 8192];
        match self.link.read(&mut buf) {
            Ok(0) => std::thread::sleep(Duration::from_millis(2)),
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    fn read_until(&mut self, end: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let t = Instant::now();
        while !out.ends_with(end) {
            if t.elapsed() > timeout {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the device did not answer in time"));
            }
            self.read_some(&mut out)?;
        }
        Ok(out)
    }

    fn read_exact_timeout(&mut self, have: &mut Vec<u8>, total: usize, timeout: Duration) -> io::Result<()> {
        let mut t = Instant::now();
        while have.len() < total {
            let before = have.len();
            self.read_some(have)?;
            if have.len() > before {
                t = Instant::now(); // the limit is on silence, not on the whole transfer
            } else if t.elapsed() > timeout {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the device stopped sending"));
            }
        }
        Ok(())
    }

    fn send(&mut self, cmd: &str) -> io::Result<()> {
        self.link.write_all(cmd.as_bytes())?;
        self.link.write_all(b"\r")?;
        self.link.flush()
    }

    /// Sends a text command, returns the reply without the echoed command and the prompt.
    pub fn command(&mut self, cmd: &str) -> io::Result<String> {
        self.command_timeout(cmd, Duration::from_secs(5))
    }

    pub fn command_timeout(&mut self, cmd: &str, timeout: Duration) -> io::Result<String> {
        self.send(cmd)?;
        let raw = self.read_until(PROMPT, timeout)?;
        let text = String::from_utf8_lossy(&raw[..raw.len() - PROMPT.len()]).replace('\r', "");
        let text = text.strip_prefix(cmd).unwrap_or(&text);
        Ok(text.trim_matches('\n').to_string())
    }

    /// One sweep with the device's current RBW and attenuation. Returns dBm per point.
    pub fn scan(&mut self, start: u64, stop: u64, points: usize) -> io::Result<Vec<f32>> {
        // Option 1: every point is sent as soon as it is measured, so a slow sweep is seen to be alive.
        // The device echoes the command, then sends '{', three bytes per point and '}'.
        self.send(&format!("scanraw {start} {stop} {points} 1"))?;
        let mut buf = Vec::new();
        let t = Instant::now();
        let open = loop {
            if let Some(i) = buf.iter().position(|&b| b == b'{') {
                break i;
            }
            if buf.ends_with(PROMPT) {
                let text = String::from_utf8_lossy(&buf).replace('\r', "");
                return Err(err(text.lines().nth(1).unwrap_or("the scan was refused").trim().to_string()));
            }
            // The first point comes with the bracket, and with a narrow filter it can take long
            if t.elapsed() > Duration::from_secs(30) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the scan did not start"));
            }
            self.read_some(&mut buf)?;
        };
        let mut body = buf.split_off(open + 1);
        // A narrow filter makes a point slow: up to 30 s without a byte before giving up
        self.read_exact_timeout(&mut body, points * 3 + 1, Duration::from_secs(30))?;
        let tail = body.split_off(points * 3);
        if tail.first() != Some(&b'}') {
            self.drain();
            return Err(err("the scan data was damaged"));
        }
        let mut rest = tail;
        let t = Instant::now();
        while !rest.ends_with(PROMPT) && t.elapsed() < Duration::from_secs(3) {
            self.read_some(&mut rest)?;
        }
        Ok(decode_scanraw(&body, self.zero_level))
    }

    /// The picture on the device's screen as 8 bit RGB, `width * height * 3` bytes.
    pub fn capture(&mut self) -> io::Result<Vec<u8>> {
        self.send("capture")?;
        // The picture follows the echoed command without a gap, usually in the same read
        const ECHO: &[u8] = b"capture\r\n";
        let need = self.width * self.height * 2;
        let mut buf = Vec::with_capacity(need + 64);
        let t = Instant::now();
        let begin = loop {
            if let Some(i) = buf.windows(ECHO.len()).position(|w| w == ECHO) {
                break i + ECHO.len();
            }
            if t.elapsed() > Duration::from_secs(3) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the screen capture did not start"));
            }
            self.read_some(&mut buf)?;
        };
        let mut raw = buf.split_off(begin);
        self.read_exact_timeout(&mut raw, need, Duration::from_secs(3))?;
        let mut rest = raw.split_off(need);
        let t = Instant::now();
        while !rest.ends_with(PROMPT) && t.elapsed() < Duration::from_secs(3) {
            self.read_some(&mut rest)?;
        }
        Ok(decode_rgb565(&raw))
    }

    /// Starts the audio stream of the task-screen firmware: the level at one frequency, 8333.33
    /// samples a second. Other firmware answers "audio?", which comes back as an error.
    pub fn audio_start(&mut self, freq: u64, rbw_khz: f32) -> io::Result<()> {
        self.send(&format!("audio {freq} {rbw_khz}"))?;
        let mut buf = Vec::new();
        let t = Instant::now();
        loop {
            if buf.contains(&b'{') {
                break;
            }
            if buf.ends_with(PROMPT) {
                let text = String::from_utf8_lossy(&buf).replace('\r', "");
                let reply = text.lines().nth(1).unwrap_or("").trim().to_string();
                return Err(err(if reply.ends_with('?') {
                    "this firmware cannot send audio (it needs the task-screen firmware)".to_string()
                } else {
                    reply
                }));
            }
            if t.elapsed() > Duration::from_secs(5) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the audio did not start"));
            }
            self.read_some(&mut buf)?;
        }
        self.audio_carry = None;
        let open = buf.iter().position(|&b| b == b'{').unwrap();
        let rest = buf.split_off(open + 1);
        let mut first = Vec::new();
        self.audio_bytes(&rest, &mut first); // nearly always empty; whatever it holds is not worth keeping
        Ok(())
    }

    fn audio_bytes(&mut self, bytes: &[u8], out: &mut Vec<i16>) {
        let mut it = bytes.iter().copied();
        if let Some(lo) = self.audio_carry.take() {
            match it.next() {
                Some(hi) => out.push(i16::from_le_bytes([lo, hi])),
                None => self.audio_carry = Some(lo),
            }
        }
        while let Some(lo) = it.next() {
            match it.next() {
                Some(hi) => out.push(i16::from_le_bytes([lo, hi])),
                None => self.audio_carry = Some(lo),
            }
        }
    }

    /// Whatever audio has arrived; returns at once when there is none.
    pub fn audio_read(&mut self, out: &mut Vec<i16>) -> io::Result<()> {
        let mut bytes = Vec::new();
        self.read_some(&mut bytes)?;
        self.audio_bytes(&bytes, out);
        Ok(())
    }

    /// Ends the audio stream with a command, and makes sure the two sides are in step again.
    pub fn audio_stop(&mut self) -> io::Result<()> {
        self.send("vbat")?;
        // The stream is binary: wait for it to fall silent rather than look for a prompt in it
        let mut buf = Vec::new();
        let (start, mut last) = (Instant::now(), Instant::now());
        while last.elapsed() < Duration::from_millis(150) {
            // firmware before the fix of the audio command could take 5 s to notice the command
            if start.elapsed() > Duration::from_secs(7) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the audio did not stop"));
            }
            let before = buf.len();
            self.read_some(&mut buf)?;
            if buf.len() > before {
                last = Instant::now();
                let keep = buf.len().saturating_sub(16);
                buf.drain(..keep);
            }
        }
        self.audio_carry = None;
        let v = self.command("version")?;
        if v.to_lowercase().contains("tinysa") {
            Ok(())
        } else {
            Err(err("out of step with the tinySA after the audio"))
        }
    }

    pub fn touch(&mut self, x: usize, y: usize) -> io::Result<()> {
        self.command(&format!("touch {x} {y}")).map(|_| ())
    }

    pub fn release(&mut self) -> io::Result<()> {
        self.command("release").map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_from_replies() {
        assert_eq!(first_number("usage: zero {level}\n174dBm"), Some(174.0));
        assert_eq!(first_number("4233 mV"), Some(4233.0));
        assert_eq!(first_number("usage: rbw 0.2..850|auto\n300kHz"), Some(300.0));
        assert_eq!(first_number("-12.5"), Some(-12.5));
        assert_eq!(first_number("nothing"), None);
    }

    #[test]
    fn scanraw_values() {
        // (-100 dBm + 174) * 32 = 2368 = 0x0940
        assert_eq!(decode_scanraw(&[b'x', 0x40, 0x09], 174.0), vec![-100.0]);
        // values below the zero level are negative numbers
        let v = (-10i16 * 32).to_le_bytes();
        assert_eq!(decode_scanraw(&[b'x', v[0], v[1]], 174.0), vec![-184.0]);
    }

    #[test]
    fn rgb565_colours() {
        assert_eq!(decode_rgb565(&[0xff, 0xff, 0x00, 0x00, 0xf8, 0x00, 0x07, 0xe0, 0x00, 0x1f]),
                   vec![255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn sizes() {
        assert_eq!(screen_size("tinySA4_v1.4-349-g1ae9251"), (480, 320));
        assert_eq!(screen_size("tinySA_v1.4-40"), (320, 240));
    }
}
