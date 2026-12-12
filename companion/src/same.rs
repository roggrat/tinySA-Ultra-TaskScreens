//! Weather radio alerts (SAME), as the task-screen firmware decodes them on the tinySA itself.
//! US weather radio announces an alert with a data burst, sent three times: 520.83 bits a second,
//! a 1 is four cycles of 2083.3 Hz, a 0 three cycles of 1562.5 Hz. Sixteen bytes 0xAB come first,
//! then text: ZCZC-ORG-EEE-PSSCCC+TTTT-JJJHHMM-LLLLLLLL-   and NNNN at the end of the alert.
//! The radio's stream gives 16 samples per bit, and both tones fit a whole number of times in 16
//! samples, so two correlations over the last 16 samples tell which tone is there.

const MAX: usize = 96;

pub struct Same {
    x: [f32; 16],
    n: usize,
    phase: u8,
    last: bool,
    synced: bool,
    nbits: u8,
    reg: u16,
    buf: Vec<u8>,
    dashes: u8,
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    /// The header of an alert, from ZCZC to the dash after the station
    Alert(String),
    /// NNNN: the alert's voice message is over
    End,
}

const EVENTS: &[(&str, &str)] = &[
    ("TOR", "Tornado Warning"), ("TOA", "Tornado Watch"), ("SVR", "Severe Thunderstorm Warning"), ("SVA", "Severe Thunderstorm Watch"),
    ("SVS", "Severe Weather Statement"), ("SPS", "Special Weather Statement"), ("FFW", "Flash Flood Warning"), ("FFA", "Flash Flood Watch"),
    ("FLW", "Flood Warning"), ("FLA", "Flood Watch"), ("WSW", "Winter Storm Warning"), ("WSA", "Winter Storm Watch"),
    ("BZW", "Blizzard Warning"), ("HWW", "High Wind Warning"), ("HUW", "Hurricane Warning"), ("HUA", "Hurricane Watch"),
    ("TRW", "Tropical Storm Warning"), ("TSW", "Tsunami Warning"), ("EWW", "Extreme Wind Warning"), ("SMW", "Special Marine Warning"),
    ("FRW", "Fire Warning"), ("CEM", "Civil Emergency Message"), ("CAE", "Child Abduction Emergency"), ("EVI", "Evacuation Immediate"),
    ("SPW", "Shelter in Place Warning"), ("EAN", "National Emergency"), ("NPT", "National Periodic Test"), ("RMT", "Required Monthly Test"),
    ("RWT", "Required Weekly Test"), ("DMO", "Demonstration"),
];

/// "Tornado Warning, for 0 h 30 min, areas 048453, from KEWX/NWS" out of a header
pub fn describe(header: &str) -> String {
    let p: Vec<&str> = header.split('-').collect();
    let event = p.get(2).copied().unwrap_or("");
    let name = EVENTS.iter().find(|e| e.0 == event).map(|e| e.1.to_string()).unwrap_or_else(|| format!("Alert {event}"));
    let Some(plus) = p.iter().position(|x| x.contains('+')) else { return name };
    let (last_area, time) = p[plus].split_once('+').unwrap_or(("", ""));
    let mut areas: Vec<&str> = p[3.min(plus)..plus].to_vec();
    areas.push(last_area);
    let length = if time.len() == 4 { format!(", for {} h {} min", &time[..2].trim_start_matches('0').parse::<u32>().unwrap_or(0), &time[2..]) } else { String::new() };
    let from = p.get(plus + 2).filter(|s| !s.is_empty()).map(|s| format!(", from {s}")).unwrap_or_default();
    format!("{name}{length}, areas {}{from}", areas.join(" "))
}

impl Same {
    pub fn new() -> Same {
        Same { x: [0.0; 16], n: 0, phase: 0, last: false, synced: false, nbits: 0, reg: 0, buf: Vec::new(), dashes: 0 }
    }

    fn byte(&mut self, c: u8) -> Option<Heard> {
        let done = |s: &mut Same, h| {
            s.synced = false;
            Some(h)
        };
        if self.buf.len() < 4 {
            // ZCZC starts an alert, NNNN ends one
            if c == 0xAB && self.buf.is_empty() {
                return None;
            }
            let ok = matches!(c, b'Z' | b'C' | b'N') && (self.buf.is_empty() || (c == b'N') == (self.buf[0] == b'N'));
            if !ok {
                self.synced = false;
                return None;
            }
            self.buf.push(c);
            if self.buf.len() == 4 {
                if self.buf == b"NNNN" {
                    return done(self, Heard::End);
                }
                if self.buf != b"ZCZC" {
                    self.synced = false;
                }
                self.dashes = 0;
            }
            return None;
        }
        let ok = matches!(c, b'-' | b'+' | b'/' | b' ' | b'0'..=b'9' | b'A'..=b'Z') && self.buf.len() < MAX - 1;
        if !ok {
            self.synced = false;
            return None;
        }
        self.buf.push(c);
        if c == b'+' {
            self.dashes = 1;
        } else if c == b'-' && self.dashes > 0 {
            self.dashes += 1;
            if self.dashes == 4 {
                // the dash after the station name
                let text = String::from_utf8_lossy(&self.buf).into_owned();
                return done(self, Heard::Alert(text));
            }
        }
        None
    }

    /// One sample of the sound
    pub fn sample(&mut self, v: f32) -> Option<Heard> {
        self.x[self.n & 15] = v;
        self.n += 1;
        let (mut mi, mut mq, mut si, mut sq) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for k in 0..16 {
            let a = |cycles: usize, quarter: usize| ((cycles * k + quarter) as f32 * std::f32::consts::TAU / 16.0).sin();
            let v = self.x[k];
            mi += v * a(4, 0);
            mq += v * a(4, 4);
            si += v * a(3, 0);
            sq += v * a(3, 4);
        }
        let bit = mi * mi + mq * mq > si * si + sq * sq;
        if bit != self.last {
            // a change of tone is seen half a bit after it happened
            self.last = bit;
            if (1..8).contains(&self.phase) {
                self.phase -= 1;
            } else if self.phase >= 8 {
                self.phase += 1;
            }
        }
        self.phase = (self.phase + 1) & 15;
        if self.phase != 8 {
            return None; // not the middle of the bit
        }
        self.reg = (self.reg >> 1) | ((bit as u16) << 15);
        if !self.synced {
            if self.reg == 0xABAB {
                self.synced = true;
                self.nbits = 0;
                self.buf.clear();
            }
            return None;
        }
        self.nbits += 1;
        if self.nbits < 8 {
            return None;
        }
        self.nbits = 0;
        self.byte((self.reg >> 8) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burst(text: &[u8]) -> Vec<f32> {
        let mut bytes = vec![0xABu8; 16];
        bytes.extend(text);
        let mut out = vec![0.0; 40];
        let mut phase = 0.0f32;
        for b in bytes {
            for i in 0..8 {
                let cycles = if b >> i & 1 == 1 { 4.0 } else { 3.0 };
                for _ in 0..16 {
                    phase += cycles * std::f32::consts::TAU / 16.0;
                    out.push(0.4 * phase.sin());
                }
            }
        }
        out.extend(vec![0.0; 40]);
        out
    }

    #[test]
    fn decodes_an_alert_and_its_end() {
        let header = "ZCZC-WXR-TOR-048453-048491+0030-1231415-KEWX/NWS-";
        let mut s = Same::new();
        let mut heard = Vec::new();
        for (n, v) in burst(header.as_bytes()).into_iter().chain(burst(b"NNNN")).enumerate() {
            // some hiss on top
            let noise = ((n * 7919) % 100) as f32 / 100.0 - 0.5;
            heard.extend(s.sample(v + noise * 0.1));
        }
        assert_eq!(heard, vec![Heard::Alert(header.to_string()), Heard::End]);
        assert_eq!(describe(header), "Tornado Warning, for 0 h 30 min, areas 048453 048491, from KEWX/NWS");
    }

    #[test]
    fn noise_is_no_alert() {
        let mut s = Same::new();
        let mut seed = 1u32;
        for _ in 0..200_000 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            assert_eq!(s.sample((seed >> 16) as f32 / 32768.0 - 1.0), None);
        }
    }
}
