//! Sound from the level samples the tinySA sends: the same trick as the firmware's own radio
//! screen, with the PC as the loudspeaker. The tinySA has no real detector: the level of the signal
//! in its filter is the audio. That is AM as it is; FM is heard by tuning to the edge of the filter.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Samples per second from the tinySA
pub const RATE: f64 = 25000.0 / 3.0;

pub type Ring = Arc<Mutex<VecDeque<f32>>>;

/// From level samples (1/512 dB around the slow average) to sound between -1 and 1
pub struct Demod {
    x1: f32,
    y1: f32,
    lp: f32,
    pub volume: f32,
}

/// The pole of the DC blocker: 0.995 at our sample rate lets everything above about 7 Hz through
const DC_POLE: f32 = 0.995;

impl Demod {
    pub fn new() -> Demod {
        Demod { x1: 0.0, y1: 0.0, lp: 0.0, volume: 2.0 }
    }

    pub fn process(&mut self, sample: i16) -> f32 {
        let db = sample as f32 / 512.0;
        let x = 10f32.powf(db / 20.0) - 1.0; // amplitude relative to the carrier
        // DC blocker, y[n] = x[n] - x[n-1] + R y[n-1]: the carrier's level, and its slow fading,
        // are not sound and would only push the loudspeaker to one side
        let y = x - self.x1 + DC_POLE * self.y1;
        self.x1 = x;
        self.y1 = y;
        self.lp += (y - self.lp) * 0.6;
        (self.lp * self.volume).clamp(-1.0, 1.0)
    }
}

/// Makes the sound card's sample rate from ours, by straight lines between samples
pub struct Resampler {
    phase: f64,
    prev: f32,
    cur: f32,
}

impl Resampler {
    pub fn new() -> Resampler {
        Resampler { phase: 0.0, prev: 0.0, cur: 0.0 }
    }

    /// `step` is our rate divided by the sound card's
    pub fn next(&mut self, ring: &mut VecDeque<f32>, step: f64) -> f32 {
        self.phase += step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.prev = self.cur;
            self.cur = ring.pop_front().unwrap_or(self.cur * 0.95); // nothing there: fade out
        }
        self.prev + (self.cur - self.prev) * self.phase as f32
    }
}

/// The tinySA's sample clock is not exactly ours (measured: 8228 a second where 8333 was meant).
/// Play a little slower when little sound is waiting and a little faster when much is, at most 5 %,
/// so the store neither runs dry nor grows. `waiting` is in samples.
pub fn follow(waiting: usize) -> f64 {
    let target = RATE * 0.12;
    (1.0 + 0.3 * (waiting as f64 - target) / target).clamp(0.95, 1.05)
}

/// The open sound output. Sound stops when this is dropped.
pub struct Player {
    _stream: cpal::Stream,
    pub ring: Ring,
}

impl Player {
    pub fn new() -> Result<Player, String> {
        let device = cpal::default_host().default_output_device().ok_or("no sound output found")?;
        let supported = device.default_output_config().map_err(|e| format!("sound output: {e}"))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let channels = config.channels as usize;
        let step = RATE / config.sample_rate.0 as f64;
        let ring: Ring = Arc::new(Mutex::new(VecDeque::new()));
        let source = ring.clone();
        let mut resampler = Resampler::new();
        let mut fill = move |frames: usize, put: &mut dyn FnMut(usize, f32)| {
            let mut ring = source.lock().unwrap();
            let step = step * follow(ring.len());
            for i in 0..frames {
                put(i, resampler.next(&mut ring, step));
            }
        };
        let fail = |e| eprintln!("sound output: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    fill(data.len() / channels, &mut |i, v| data[i * channels..(i + 1) * channels].fill(v))
                },
                fail,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config,
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    fill(data.len() / channels, &mut |i, v| data[i * channels..(i + 1) * channels].fill((v * 32767.0) as i16))
                },
                fail,
                None,
            ),
            other => return Err(format!("sound output format {other:?} is not supported")),
        }
        .map_err(|e| format!("sound output: {e}"))?;
        stream.play().map_err(|e| format!("sound output: {e}"))?;
        Ok(Player { _stream: stream, ring })
    }

    /// Adds sound. When the PC falls behind (its clock is a little slower than the tinySA's), the
    /// oldest sound is dropped rather than letting the delay grow.
    pub fn push(&self, samples: &[f32]) {
        let mut ring = self.ring.lock().unwrap();
        ring.extend(samples);
        let limit = (RATE * 0.6) as usize;
        if ring.len() > limit {
            let keep = (RATE * 0.15) as usize;
            let drop = ring.len() - keep;
            ring.drain(..drop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn am_tone_comes_out_as_a_tone() {
        // 50% AM at 1 kHz: the level swings between 20*log10(0.5) and 20*log10(1.5) dB
        let mut d = Demod::new();
        d.volume = 1.0;
        let out: Vec<f32> = (0..8333)
            .map(|n| {
                let a = 1.0 + 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / RATE).sin();
                d.process((20.0 * a.log10() * 512.0) as i16)
            })
            .collect();
        let tail = &out[4000..];
        let (lo, hi) = tail.iter().fold((1f32, -1f32), |m, &v| (m.0.min(v), m.1.max(v)));
        assert!(hi > 0.35 && hi < 0.55 && lo < -0.35 && lo > -0.55, "swing {lo} .. {hi}");
        let mean: f32 = tail.iter().sum::<f32>() / tail.len() as f32;
        assert!(mean.abs() < 0.02, "mean {mean}");
    }

    #[test]
    fn silence_stays_silent_and_loud_is_clipped() {
        let mut d = Demod::new();
        assert!((0..1000).all(|_| d.process(0) == 0.0));
        d.volume = 10.0;
        assert_eq!(d.process(20000), 1.0);
    }

    #[test]
    fn resampler_makes_the_right_number_of_samples() {
        let mut ring: VecDeque<f32> = (0..8333).map(|i| i as f32).collect();
        let mut r = Resampler::new();
        let step = RATE / 48000.0;
        let mut last = -1.0;
        let mut n = 0;
        while !ring.is_empty() {
            let v = r.next(&mut ring, step);
            assert!(v >= last, "goes up with the ramp");
            last = v;
            n += 1;
        }
        assert!((47900..=48100).contains(&n), "{n} samples for one second");
    }

    #[test]
    fn dc_is_blocked() {
        let mut d = Demod::new();
        d.volume = 1.0;
        // a carrier that sits 3 dB above the average, with no modulation: silence after a moment
        let out: Vec<f32> = (0..8000).map(|_| d.process(3 * 512)).collect();
        assert!(out[0] > 0.1, "the step itself is heard");
        assert!(out[7999].abs() < 1e-4, "{}", out[7999]);
    }

    #[test]
    fn playback_follows_the_source() {
        assert_eq!(follow(0), 0.95);
        assert_eq!(follow((RATE * 0.12) as usize), 1.0);
        assert_eq!(follow(5000), 1.05);
        // a source 1.3 % slow settles with sound still waiting
        let (mut waiting, mut out) = (1000.0f64, 0.0);
        for _ in 0..20000 {
            waiting += 8228.0 / 100.0;
            let used = RATE / 100.0 * follow(waiting as usize);
            waiting -= used;
            out = used * 100.0;
            assert!(waiting > 300.0, "ran dry");
        }
        assert!((out - 8228.0).abs() < 5.0, "{out}");
    }

    #[test]
    fn resampler_fades_when_starved() {
        let mut ring: VecDeque<f32> = VecDeque::from(vec![1.0]);
        let mut r = Resampler::new();
        let v: Vec<f32> = (0..2000).map(|_| r.next(&mut ring, 1.0)).collect();
        assert_eq!(v[1], 1.0); // one sample late: it draws the line between the last two
        assert!(v[1999].abs() < 1e-6);
    }
}
