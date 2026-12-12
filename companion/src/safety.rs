//! Keeping the tinySA from harm. The rules are those of the tinySA wiki's "Safe Operation" page and
//! the Ultra's specification: no more than 5 V DC on the input without a DC blocker, 40 dB of
//! external attenuation for a 1 W source and 10 dB more for every ten times the power, best
//! measurements below -25 dBm, 0 dBm the suggested most, +6 dBm the absolute most with the internal
//! attenuator at 0 dB.
//!
//! Software sees only what has already reached the mixer, so none of this replaces the external
//! attenuator or DC blocker: it tells which one is needed, and reacts when a sweep shows too much.

/// The suggested most at the input, dBm
pub const MOST: f32 = 0.0;
/// Above this the tinySA measures less well, dBm
pub const BEST: f32 = -25.0;

/// External attenuation in dB for a source of this power, by the wiki's table (1 W: 40 dB)
pub fn attenuation_for(watts: f64) -> u32 {
    if watts <= 0.0 {
        return 0;
    }
    let dbm = 10.0 * (watts * 1000.0).log10();
    (dbm + 10.0 - 1e-9).ceil().max(0.0) as u32
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Fine,
    /// Above the best range: still safe, but the tinySA makes false signals of its own
    High,
    /// Above the suggested most: take the signal away or attenuate it
    TooMuch,
}

/// The strongest real signal of a sweep (MHz, dBm). The tinySA shows its own oscillator as a strong
/// signal at 0 Hz, which says nothing about the input: the first points of a sweep from near zero
/// do not count.
pub fn strongest(start_hz: u64, stop_hz: u64, dbm: &[f32]) -> Option<(f64, f32)> {
    if dbm.is_empty() {
        return None;
    }
    let step = (stop_hz - start_hz) as f64 / dbm.len() as f64;
    let skip_below = (4.0 * step).max(250_000.0).min(2_000_000.0);
    dbm.iter()
        .enumerate()
        .map(|(i, &v)| (start_hz as f64 + step * i as f64, v))
        .filter(|&(f, _)| f >= skip_below)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(f, v)| (f / 1e6, v))
}

pub fn verdict(level: f32) -> Verdict {
    if level > MOST {
        Verdict::TooMuch
    } else if level > BEST {
        Verdict::High
    } else {
        Verdict::Fine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuation_follows_the_wiki_table() {
        assert_eq!(attenuation_for(1.0), 40);
        assert_eq!(attenuation_for(10.0), 50);
        assert_eq!(attenuation_for(100.0), 60);
        assert_eq!(attenuation_for(5.0), 47);
        assert_eq!(attenuation_for(0.1), 30);
        assert_eq!(attenuation_for(0.00001), 0); // -20 dBm needs none
        assert_eq!(attenuation_for(0.0), 0);
    }

    #[test]
    fn the_zero_hertz_signal_does_not_count() {
        // 0 to 800 MHz, 450 points: the tinySA's own signal at 0 Hz reads +36 dBm
        let mut v = vec![-90.0f32; 450];
        v[0] = 36.5;
        v[1] = -20.0;
        v[100] = -40.0;
        let (f, level) = strongest(0, 800_000_000, &v).unwrap();
        assert_eq!(level, -40.0);
        assert!((f - 177.78).abs() < 0.1);
        // a sweep that does not start near zero counts whole
        v[0] = 3.0;
        assert_eq!(strongest(100_000_000, 200_000_000, &v).unwrap().1, 3.0);
        assert_eq!(strongest(0, 1, &[]), None);
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict(-60.0), Verdict::Fine);
        assert_eq!(verdict(-25.0), Verdict::Fine);
        assert_eq!(verdict(-10.0), Verdict::High);
        assert_eq!(verdict(0.5), Verdict::TooMuch);
    }
}
