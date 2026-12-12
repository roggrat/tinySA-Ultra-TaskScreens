//! Reading data out of the level stream: what the tinySA sends for the radio is the level in its
//! filter 8228 times a second, and slow enough data shows in it.
//!  - on/off keyed bursts (remotes, weather sensors): pulse widths, bits, two known formats
//!  - bursts with no pattern (FSK tyre sensors, car keys): noted with their length, not read
//!  - POCSAG pagers: the preamble and sync word are recognised and the speed told; no content
//!  - Morse: text
//!  - APRS / 1200 baud packet (amateur radio): the packets
//! Everything faster than about 3000 changes a second is out of reach.

use std::collections::VecDeque;

/// Samples a second, as measured on a tinySA Ultra (the nominal rate is 8333)
pub const RATE: f32 = 8228.0;
/// Microseconds per sample
const US: f32 = 1e6 / RATE;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Pulses,
    Pager,
    Morse,
    Aprs,
}

impl Kind {
    /// Filter width in kHz and how far beside the signal to tune (FM is read on the filter's edge)
    pub fn tuning(self) -> (f32, u64) {
        match self {
            Kind::Pulses => (600.0, 0),
            Kind::Pager | Kind::Aprs => (30.0, 15_000),
            Kind::Morse => (3.0, 0),
        }
    }
}

/// The tinySA's side of the stream: each sample is the level less a slow average, in 1/512 dB.
/// Used by the simulated tinySA and the tests.
#[derive(Default)]
pub struct Tap {
    avg: i32,
    started: bool,
}

impl Tap {
    pub fn sample(&mut self, db: f32) -> i16 {
        let v = (db * 512.0) as i32;
        if !self.started {
            self.started = true;
            self.avg = v;
        }
        let d = v - self.avg;
        self.avg += d >> 10;
        d.clamp(-32768, 32767) as i16
    }
}

const SYNC: u32 = 0x7CD2_15D8;
const MORSE: &[(&str, char)] = &[
    (".-", 'A'), ("-...", 'B'), ("-.-.", 'C'), ("-..", 'D'), (".", 'E'), ("..-.", 'F'), ("--.", 'G'), ("....", 'H'), ("..", 'I'),
    (".---", 'J'), ("-.-", 'K'), (".-..", 'L'), ("--", 'M'), ("-.", 'N'), ("---", 'O'), (".--.", 'P'), ("--.-", 'Q'), (".-.", 'R'),
    ("...", 'S'), ("-", 'T'), ("..-", 'U'), ("...-", 'V'), (".--", 'W'), ("-..-", 'X'), ("-.--", 'Y'), ("--..", 'Z'),
    ("-----", '0'), (".----", '1'), ("..---", '2'), ("...--", '3'), ("....-", '4'), (".....", '5'), ("-....", '6'), ("--...", '7'),
    ("---..", '8'), ("----.", '9'), (".-.-.-", '.'), ("--..--", ','), ("..--..", '?'), ("-..-.", '/'), ("-...-", '='), (".-.-.", '+'),
];

pub struct Decoder {
    pub kind: Kind,
    /// dB above the noise that counts as a signal
    pub threshold: f32,
    /// Level above the noise, every sample of the last seconds
    pub trace: VecDeque<f32>,
    /// The last burst, with a little before it, and its (mark, gap) times in microseconds
    pub burst: Vec<f32>,
    pub pulses: Vec<(f32, f32)>,
    /// Morse: what was read, and the speed in words a minute
    pub text: String,
    pub wpm: f32,
    avg: i32,
    floor: Option<f32>,
    // bursts
    pre: VecDeque<f32>,
    cur: Vec<f32>,
    in_burst: bool,
    high: bool,
    mark: u32,
    space: u32,
    peak: f32,
    marks: Vec<(f32, f32)>,
    // morse
    smooth: f32,
    key: bool,
    run: u32,
    unit: f32,
    sym: String,
    // packet
    ring: [f32; 7],
    n: usize,
    dc: f32,
    tone_lp: f32,
    tone: bool,
    pll: f32,
    prev: bool,
    raw: u8,
    ones: u8,
    byte: u8,
    nbit: u8,
    frame: Vec<u8>,
    in_frame: bool,
    // pager
    block: Vec<f32>,
    baud: Option<f32>,
    mid: f32,
    reg: u32,
    batches: u32,
    bits: u32,
    since_sync: u32,
}

impl Decoder {
    pub fn new(kind: Kind, threshold: f32) -> Decoder {
        Decoder {
            kind,
            threshold,
            trace: VecDeque::new(),
            burst: Vec::new(),
            pulses: Vec::new(),
            text: String::new(),
            wpm: 0.0,
            avg: 0,
            floor: None,
            pre: VecDeque::new(),
            cur: Vec::new(),
            in_burst: false,
            high: false,
            mark: 0,
            space: 0,
            peak: 0.0,
            marks: Vec::new(),
            smooth: 0.0,
            key: false,
            run: 0,
            unit: 0.060 * RATE,
            sym: String::new(),
            ring: [0.0; 7],
            n: 0,
            dc: 0.0,
            tone_lp: 0.0,
            tone: false,
            pll: 0.0,
            prev: false,
            raw: 0,
            ones: 0,
            byte: 0,
            nbit: 0,
            frame: Vec::new(),
            in_frame: false,
            block: Vec::new(),
            baud: None,
            mid: 0.0,
            reg: 0,
            batches: 0,
            bits: 0,
            since_sync: 0,
        }
    }

    /// Samples as they come from the tinySA. Returns what was found, a line each.
    pub fn feed(&mut self, samples: &[i16]) -> Vec<String> {
        let mut found = Vec::new();
        for &d in samples {
            // undo the tinySA's slow average: the same sum it keeps, so the level comes back whole
            let d = d as i32;
            let level = (d + self.avg) as f32 / 512.0;
            self.avg += d >> 10;
            let floor = *self.floor.get_or_insert(level);
            let x = level - floor;
            let busy = self.in_burst || (self.key && self.run < (3.0 * RATE) as u32);
            if !busy {
                // sits in the lower part of the noise, and follows a lasting change in a second
                self.floor = Some(floor + (level - floor) * if level < floor { 0.002 } else { 0.0005 });
            }
            self.trace.push_back(x);
            if self.trace.len() > (3.0 * RATE) as usize {
                self.trace.pop_front();
            }
            let line = match self.kind {
                Kind::Pulses => self.pulse_sample(x),
                Kind::Morse => {
                    self.morse_sample(x);
                    None
                }
                Kind::Aprs => self.packet_sample(level),
                Kind::Pager => self.pager_sample(level),
            };
            found.extend(line);
        }
        found
    }

    // ---- bursts and pulses ----

    fn pulse_sample(&mut self, x: f32) -> Option<String> {
        if !self.in_burst {
            self.pre.push_back(x);
            if self.pre.len() > 40 {
                self.pre.pop_front();
            }
            if x > self.threshold {
                self.in_burst = true;
                self.high = true;
                self.cur = self.pre.drain(..).collect();
                self.marks.clear();
                (self.mark, self.space, self.peak) = (1, 0, x);
            }
            return None;
        }
        self.cur.push(x);
        self.peak = self.peak.max(x);
        // strong signals are cut well up their flanks, where the receiver's slow fall matters less
        let up = self.threshold.max(self.peak - 12.0);
        if self.high {
            if x < up - 3.0 {
                self.high = false;
                self.space = 1;
            } else {
                self.mark += 1;
            }
        } else if x > up {
            self.marks.push((self.mark as f32 * US, self.space as f32 * US));
            self.high = true;
            self.mark = 1;
        } else {
            self.space += 1;
        }
        let quiet = !self.high && self.space as f32 > 0.025 * RATE;
        if !quiet && (self.cur.len() as f32) < 2.0 * RATE {
            return None;
        }
        self.in_burst = false;
        if self.high {
            self.floor = None; // not a burst but a signal that stays: it is the floor from now on
            return None;
        }
        self.marks.push((self.mark as f32 * US, 0.0));
        let keep = self.cur.len().saturating_sub(self.space as usize) + 40;
        self.cur.truncate(keep);
        let ms = (self.cur.len() as f32 - 80.0) * US / 1000.0;
        let line = describe_burst(&self.marks, ms, self.peak)?;
        self.burst = std::mem::take(&mut self.cur);
        self.pulses = std::mem::take(&mut self.marks);
        Some(line)
    }

    // ---- Morse ----

    fn morse_char(&mut self) {
        if self.sym.is_empty() {
            return;
        }
        let c = MORSE.iter().find(|m| m.0 == self.sym).map_or('_', |m| m.1);
        self.text.push(c);
        self.sym.clear();
        if self.text.len() > 4000 {
            self.text.drain(..2000);
        }
    }

    fn morse_sample(&mut self, x: f32) {
        self.smooth += (x - self.smooth) * 0.1;
        let key = if self.key { self.smooth > self.threshold - 3.0 } else { self.smooth > self.threshold };
        if key == self.key {
            self.run += 1;
            if !key {
                if self.run as f32 > 2.0 * self.unit {
                    self.morse_char();
                }
                if self.run as f32 > 5.0 * self.unit && !self.text.is_empty() && !self.text.ends_with(' ') {
                    self.text.push(' ');
                }
            }
            return;
        }
        let len = self.run as f32;
        self.key = key;
        self.run = 1;
        if key {
            return; // the gap was dealt with while it lasted
        }
        if len < 0.012 * RATE {
            return; // a click
        }
        // the dot length follows the sender
        if len < 0.6 * self.unit {
            self.unit = len;
        } else if len > 5.0 * self.unit {
            self.unit = len / 3.0;
        }
        if len < 2.0 * self.unit {
            self.sym.push('.');
            self.unit = 0.8 * self.unit + 0.2 * len;
        } else {
            self.sym.push('-');
            self.unit = 0.8 * self.unit + 0.2 * len / 3.0;
        }
        if self.sym.len() > 7 {
            self.sym.clear();
        }
        self.wpm = 1200.0 / (self.unit * US / 1000.0);
    }

    // ---- 1200 baud packet (Bell 202 tones, AX.25) ----

    fn packet_sample(&mut self, level: f32) -> Option<String> {
        self.dc += (level - self.dc) * 0.01;
        self.ring[self.n % 7] = level - self.dc;
        self.n += 1;
        let (mut a, mut b, mut c, mut d) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for k in 0..7 {
            let v = self.ring[(self.n + k) % 7];
            let w = std::f32::consts::TAU * k as f32 / RATE;
            a += v * (1200.0 * w).cos();
            b += v * (1200.0 * w).sin();
            c += v * (2200.0 * w).cos();
            d += v * (2200.0 * w).sin();
        }
        self.tone_lp += ((a * a + b * b) - (c * c + d * d) - self.tone_lp) * 0.5;
        let tone = self.tone_lp > 0.0;
        if tone != self.tone {
            self.tone = tone;
            self.pll += (0.5 - self.pll) * 0.4; // tones change in the middle between two readings
        }
        self.pll += 1200.0 / RATE;
        if self.pll < 1.0 {
            return None;
        }
        self.pll -= 1.0;
        let bit = tone == self.prev; // no change of tone is a 1
        self.prev = tone;
        self.raw = (self.raw >> 1) | ((bit as u8) << 7);
        if self.raw == 0x7E {
            let whole = self.in_frame && self.nbit == 7 && self.frame.len() >= 17 && crc_x25(&self.frame) == 0xF0B8;
            let line = whole.then(|| ax25_text(&self.frame));
            self.frame.clear();
            (self.byte, self.nbit, self.ones, self.in_frame) = (0, 0, 0, true);
            return line;
        }
        if !self.in_frame {
            return None;
        }
        if bit {
            self.ones += 1;
            if self.ones >= 7 {
                self.in_frame = false;
                return None;
            }
        } else {
            let stuffed = self.ones == 5;
            self.ones = 0;
            if stuffed {
                return None;
            }
        }
        self.byte |= (bit as u8) << self.nbit;
        self.nbit += 1;
        if self.nbit == 8 {
            self.frame.push(self.byte);
            (self.byte, self.nbit) = (0, 0);
            if self.frame.len() > 400 {
                self.in_frame = false;
            }
        }
        None
    }

    // ---- POCSAG ----

    fn pager_sample(&mut self, level: f32) -> Option<String> {
        let Some(baud) = self.baud else {
            // the preamble is 576 bits of 1010...: a square wave at half the speed
            self.block.push(level);
            if self.block.len() < 1024 {
                return None;
            }
            let n = self.block.len() as f32;
            let mean = self.block.iter().sum::<f32>() / n;
            let total: f32 = self.block.iter().map(|v| (v - mean) * (v - mean)).sum();
            let mut best = (0.0f32, 0.0f32);
            for f in [256.0f32, 600.0, 1200.0] {
                let (mut i, mut q) = (0.0f32, 0.0f32);
                for (k, v) in self.block.iter().enumerate() {
                    let w = std::f32::consts::TAU * f * k as f32 / RATE;
                    i += (v - mean) * w.cos();
                    q += (v - mean) * w.sin();
                }
                let share = 2.0 * (i * i + q * q) / n / total.max(1e-6);
                if share > best.0 {
                    best = (share, f);
                }
            }
            self.block.clear();
            if best.0 > 0.5 && total / n > 0.25 {
                self.baud = Some(best.1 * 2.0);
                (self.mid, self.batches, self.bits, self.since_sync, self.pll, self.reg) = (mean, 0, 0, 0, 0.0, 0);
            }
            return None;
        };
        self.mid += (level - self.mid) * 0.001;
        let bit = level > self.mid;
        if bit != self.prev {
            self.prev = bit;
            self.pll += (0.5 - self.pll) * 0.3;
        }
        self.pll += baud / RATE;
        if self.pll < 1.0 {
            return None;
        }
        self.pll -= 1.0;
        self.reg = (self.reg << 1) | bit as u32;
        self.bits += 1;
        self.since_sync += 1;
        // which way round the two frequencies come out depends on the side of the filter
        if (self.reg ^ SYNC).count_ones() <= 2 || (self.reg ^ !SYNC).count_ones() <= 2 {
            self.batches += 1;
            self.since_sync = 0;
        }
        if self.since_sync < 544 + 700 {
            return None;
        }
        self.baud = None;
        let secs = self.bits as f32 / baud;
        Some(if self.batches == 0 {
            format!("A steady pattern like a pager preamble ({baud:.0} baud), but no POCSAG sync word followed")
        } else {
            format!(
                "POCSAG pager transmission: {baud:.0} baud, {} batch{}, about {:.1} s. The messages are not read.",
                self.batches,
                if self.batches == 1 { "" } else { "es" },
                secs - 1244.0 / baud
            )
        })
    }
}

fn crc_x25(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in bytes {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0x8408 } else { crc >> 1 };
        }
    }
    crc
}

/// "W1AW-9>APRS,WIDE1-1: text" from a whole AX.25 frame
fn ax25_text(frame: &[u8]) -> String {
    let call = |a: &[u8]| {
        let name: String = a[..6].iter().map(|b| (b >> 1) as char).filter(|c| c.is_ascii_alphanumeric()).collect();
        let ssid = (a[6] >> 1) & 15;
        if ssid > 0 { format!("{name}-{ssid}") } else { name }
    };
    let mut calls = Vec::new();
    let mut at = 0;
    while at + 7 <= frame.len() - 2 && calls.len() < 10 {
        calls.push(call(&frame[at..at + 7]));
        at += 7;
        if frame[at - 1] & 1 == 1 {
            break;
        }
    }
    let info = frame.get(at + 2..frame.len() - 2).unwrap_or(&[]);
    let info: String = String::from_utf8_lossy(info).chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let dest = calls.first().cloned().unwrap_or_default();
    let src = calls.get(1).cloned().unwrap_or_default();
    let via = if calls.len() > 2 { format!(",{}", calls[2..].join(",")) } else { String::new() };
    format!("{src}>{dest}{via}: {info}")
}

fn hex(bits: &[bool]) -> String {
    bits.chunks(4).map(|c| format!("{:X}", c.iter().fold(0u8, |v, &b| v << 1 | b as u8) << (4 - c.len()))).collect()
}

fn number(bits: &[bool]) -> u32 {
    bits.iter().fold(0, |v, &b| v << 1 | b as u32)
}

fn range(v: impl Iterator<Item = f32>) -> (f32, f32) {
    v.fold((f32::MAX, 0.0), |m, x| (m.0.min(x), m.1.max(x)))
}

/// What a finished burst is, from its (mark, gap) times in microseconds. None for a click.
pub fn describe_burst(pulses: &[(f32, f32)], ms: f32, peak: f32) -> Option<String> {
    let strength = format!("{peak:.0} dB above the noise");
    if pulses.len() <= 2 {
        if ms < 1.0 {
            return None;
        }
        return Some(format!(
            "Steady burst, {ms:.0} ms, {strength}: no on/off pattern. FSK or other fast data (tyre sensor, car key, newer weather sensor); it cannot be read at this speed."
        ));
    }
    let mut marks: Vec<f32> = pulses.iter().map(|p| p.0).collect();
    marks.sort_by(|a, b| a.total_cmp(b));
    if marks[marks.len() / 2] < 250.0 {
        return Some(format!("Burst of {ms:.0} ms, {strength}, switching on and off faster than every 0.25 ms: too fast to read."));
    }
    // packets end at a gap much longer than the gaps inside them
    let mut gaps: Vec<f32> = pulses.iter().map(|p| p.1).filter(|&g| g > 0.0).collect();
    gaps.sort_by(|a, b| a.total_cmp(b));
    let sync = gaps[(gaps.len() * 9 / 10).min(gaps.len() - 1)] * 1.6;
    let mut packets: Vec<Vec<bool>> = Vec::new();
    let mut ways = (0, 0);
    for p in pulses.split_inclusive(|p| p.1 == 0.0 || p.1 > sync) {
        if p.len() < 9 {
            continue;
        }
        let (m, g) = (range(p.iter().map(|x| x.0)), range(p[..p.len() - 1].iter().map(|x| x.1)));
        let bits: Vec<bool> = if m.1 / m.0 >= 1.6 {
            // the width of the pulse is the bit; the pulse before the long gap only marks the end
            ways.0 += 1;
            let n = if p.len() % 4 == 1 { p.len() - 1 } else { p.len() };
            p[..n].iter().map(|x| x.0 > (m.0 + m.1) / 2.0).collect()
        } else if g.1 / g.0 >= 1.6 {
            ways.1 += 1;
            p[..p.len() - 1].iter().map(|x| x.1 > (g.0 + g.1) / 2.0).collect()
        } else {
            continue;
        };
        packets.push(bits);
    }
    let (m, g) = (range(marks.iter().copied()), range(gaps.iter().copied().filter(|&x| x <= sync)));
    let times = format!("pulses {:.0} to {:.0} us, gaps {:.0} to {:.0} us", m.0, m.1, g.0, g.1);
    // the packet sent most often is the one to believe
    let Some(best) = packets.iter().max_by_key(|p| packets.iter().filter(|q| q == p).count()) else {
        return Some(format!("On/off burst, {} pulses in {ms:.0} ms, {strength}; {times}. No format I know.", pulses.len()));
    };
    let count = packets.iter().filter(|q| *q == best).count();
    let sent = format!("Sent {count} time{}, {strength}.", if count == 1 { "" } else { "s" });
    let by_gap = ways.1 > ways.0;
    if by_gap && best.len() == 36 && best[24..28].iter().all(|&b| b) && number(&best[28..36]) <= 100 {
        let t = number(&best[12..24]) as i32;
        let t = if t >= 2048 { t - 4096 } else { t } as f32 / 10.0;
        return Some(format!(
            "Temperature and humidity sensor (Nexus type): {t:.1} C ({:.1} F), {} %, channel {}, id {}, battery {}. {sent}",
            t * 1.8 + 32.0,
            number(&best[28..36]),
            number(&best[10..12]) + 1,
            number(&best[0..8]),
            if best[8] { "good" } else { "low" }
        ));
    }
    if !by_gap && best.len() == 24 {
        return Some(format!(
            "Fixed-code remote or sensor (EV1527 / PT2262 type): code {}, button {}. {sent}",
            hex(&best[..20]),
            hex(&best[20..])
        ));
    }
    Some(format!(
        "On/off data, bits in the {}: {} bits, {} (hex). {sent} {times}.",
        if by_gap { "gaps" } else { "pulse widths" },
        best.len(),
        hex(best)
    ))
}

/// Test signals, as dB above the noise sample by sample. For the simulated tinySA and the tests.
pub mod synth {
    use super::*;

    /// (on, microseconds) pieces to samples
    fn raster(pieces: &[(bool, f32)], db: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut end = 0.0;
        for &(on, us) in pieces {
            end += us;
            while (out.len() as f32) * US < end {
                out.push(if on { db } else { 0.0 });
            }
        }
        out
    }

    pub fn quiet(ms: f32) -> Vec<f32> {
        raster(&[(false, ms * 1000.0)], 0.0)
    }

    /// A burst that is simply there: what FSK looks like to a level meter
    pub fn steady(ms: f32) -> Vec<f32> {
        raster(&[(true, ms * 1000.0)], 30.0)
    }

    pub fn nexus(id: u8, tenths: i16, humidity: u8, channel: u8) -> Vec<f32> {
        let mut bits = Vec::new();
        let mut put = |v: u32, n: u32| (0..n).rev().for_each(|i| bits.push(v >> i & 1 == 1));
        put(id as u32, 8);
        put(0b10, 2);
        put(channel as u32 - 1, 2);
        put(tenths as u32 & 0xFFF, 12);
        put(0xF, 4);
        put(humidity as u32, 8);
        let mut p = Vec::new();
        for _ in 0..6 {
            for &b in &bits {
                p.extend([(true, 500.0), (false, if b { 2000.0 } else { 1000.0 })]);
            }
            p.extend([(true, 500.0), (false, 4000.0)]);
        }
        raster(&p, 35.0)
    }

    pub fn ev1527(code: u32, button: u8) -> Vec<f32> {
        const T: f32 = 350.0;
        let word = code << 4 | button as u32;
        let mut p = Vec::new();
        for _ in 0..8 {
            for i in (0..24).rev() {
                p.extend(if word >> i & 1 == 1 { [(true, 3.0 * T), (false, T)] } else { [(true, T), (false, 3.0 * T)] });
            }
            p.extend([(true, T), (false, 31.0 * T)]);
        }
        raster(&p, 40.0)
    }

    pub fn morse(text: &str, wpm: f32) -> Vec<f32> {
        let dot = 1.2e6 / wpm;
        let mut p = vec![(false, 7.0 * dot)];
        for c in text.chars() {
            match MORSE.iter().find(|m| m.1 == c) {
                Some(m) => {
                    for s in m.0.chars() {
                        p.extend([(true, if s == '.' { dot } else { 3.0 * dot }), (false, dot)]);
                    }
                    p.push((false, 2.0 * dot));
                }
                None => p.push((false, 4.0 * dot)),
            }
        }
        p.push((false, 7.0 * dot));
        raster(&p, 25.0)
    }

    /// Preamble, then batches of the sync word and 16 idle words: an empty pager transmission
    pub fn pocsag(baud: f32, batches: usize) -> Vec<f32> {
        let mut bits: Vec<bool> = (0..576).map(|i| i % 2 == 0).collect();
        for _ in 0..batches {
            for word in std::iter::once(SYNC).chain(std::iter::repeat(0x7A89_C197).take(16)) {
                bits.extend((0..32).rev().map(|i| word >> i & 1 == 1));
            }
        }
        let n = (bits.len() as f32 * RATE / baud) as usize;
        (0..n).map(|k| if bits[(k as f32 * baud / RATE) as usize] { 23.0 } else { 17.0 }).collect()
    }

    /// One APRS packet as the tones come out of a receiver tuned to the filter's edge
    pub fn aprs(source: &str, dest: &str, info: &str) -> Vec<f32> {
        let mut frame = Vec::new();
        for (call, last) in [(dest, false), (source, true)] {
            let (name, ssid) = call.split_once('-').unwrap_or((call, "0"));
            frame.extend(format!("{name:<6}").bytes().take(6).map(|b| b << 1));
            frame.push(0x60 | ssid.parse::<u8>().unwrap_or(0) << 1 | last as u8);
        }
        frame.extend([0x03, 0xF0]);
        frame.extend(info.bytes());
        let fcs = !crc_x25(&frame);
        frame.extend(fcs.to_le_bytes());
        let mut bits = Vec::new();
        let flag = |bits: &mut Vec<bool>, n| (0..n).for_each(|_| bits.extend((0..8).map(|i| 0x7Eu8 >> i & 1 == 1)));
        flag(&mut bits, 30);
        let mut ones = 0;
        for b in frame {
            for i in 0..8 {
                let bit = b >> i & 1 == 1;
                bits.push(bit);
                ones = if bit { ones + 1 } else { 0 };
                if ones == 5 {
                    bits.push(false);
                    ones = 0;
                }
            }
        }
        flag(&mut bits, 3);
        let n = (bits.len() as f32 * RATE / 1200.0) as usize;
        let (mut tone, mut phase, mut at) = (true, 0.0f32, usize::MAX);
        (0..n)
            .map(|k| {
                let i = (k as f32 * 1200.0 / RATE) as usize;
                if i != at {
                    at = i;
                    if !bits[i] {
                        tone = !tone; // a 0 changes the tone
                    }
                }
                phase += std::f32::consts::TAU * if tone { 1200.0 } else { 2200.0 } / RATE;
                25.0 + 2.5 * phase.sin()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through the tinySA's slow average and back, with noise on top
    fn run(kind: Kind, signal: Vec<f32>, noise: f32) -> (Decoder, Vec<String>) {
        let mut tap = Tap::default();
        let mut seed = 7u32;
        let mut d = Decoder::new(kind, 12.0);
        let mut lines = Vec::new();
        let all: Vec<i16> = synth::quiet(600.0)
            .into_iter()
            .chain(signal)
            .chain(synth::quiet(900.0))
            .map(|v| {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                tap.sample(-90.0 + v + noise * ((seed >> 16) as f32 / 32768.0 - 1.0))
            })
            .collect();
        for chunk in all.chunks(64) {
            lines.extend(d.feed(chunk));
        }
        (d, lines)
    }

    #[test]
    fn reads_a_weather_sensor() {
        let (d, lines) = run(Kind::Pulses, synth::nexus(77, -53, 61, 2), 3.0);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("-5.3 C") && lines[0].contains("61 %") && lines[0].contains("channel 2") && lines[0].contains("id 77"), "{lines:?}");
        assert!(lines[0].contains("Sent 6 times"), "{lines:?}");
        assert!(d.pulses.len() > 200 && d.burst.len() > 1000);
    }

    #[test]
    fn reads_a_fixed_code_remote() {
        let (_, lines) = run(Kind::Pulses, synth::ev1527(0xA5C3E, 0x4), 3.0);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("code A5C3E, button 4"), "{lines:?}");
    }

    #[test]
    fn a_steady_burst_is_told_apart_and_noise_is_nothing() {
        let (_, lines) = run(Kind::Pulses, synth::steady(14.0), 3.0);
        assert!(lines.len() == 1 && lines[0].starts_with("Steady burst, 1"), "{lines:?}");
        let (_, lines) = run(Kind::Pulses, synth::quiet(3000.0), 4.0);
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn reads_morse_at_two_speeds() {
        for wpm in [13.0, 28.0] {
            let (d, _) = run(Kind::Morse, synth::morse("CQ CQ DE W1AW K", wpm), 3.0);
            assert_eq!(d.text.trim(), "CQ CQ DE W1AW K", "{wpm} wpm");
            assert!((d.wpm - wpm).abs() < 3.0, "{} for {wpm}", d.wpm);
        }
    }

    #[test]
    fn reads_an_aprs_packet() {
        let (_, lines) = run(Kind::Aprs, synth::aprs("N0CALL-9", "APRS", "!3015.00N/09745.00W>test"), 1.0);
        assert_eq!(lines, vec!["N0CALL-9>APRS: !3015.00N/09745.00W>test"]);
    }

    #[test]
    fn recognises_pocsag_at_every_speed() {
        for baud in [512.0, 1200.0, 2400.0] {
            let (_, lines) = run(Kind::Pager, synth::pocsag(baud, 2).into_iter().chain(synth::quiet(3500.0)).collect(), 1.0);
            assert_eq!(lines.len(), 1, "{baud}: {lines:?}");
            assert!(lines[0].contains(&format!("{baud:.0} baud, 2 batches")), "{lines:?}");
        }
    }
}
