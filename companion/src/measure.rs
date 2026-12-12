//! Measurements worked out from a sweep: power in a channel, occupied bandwidth, harmonics, what a
//! frequency is likely used for, and how often each frequency was busy.

fn mw(dbm: f32) -> f64 {
    10f64.powf(dbm as f64 / 10.0)
}

/// Total power in the points `lo..=hi`, in dBm. Every point is the power in one filter width
/// (`rbw_hz`); points `step_hz` apart overlap or leave gaps, which the ratio makes up for. The
/// filter is taken as a rectangle, so the result is good to a dB or two.
pub fn channel_power(dbm: &[f32], step_hz: f64, rbw_hz: f64, lo: usize, hi: usize) -> Option<f32> {
    if dbm.is_empty() || lo > hi || hi >= dbm.len() || rbw_hz <= 0.0 || step_hz <= 0.0 {
        return None;
    }
    let sum: f64 = dbm[lo..=hi].iter().map(|&v| mw(v)).sum();
    Some((10.0 * (sum * step_hz / rbw_hz).log10()) as f32)
}

/// The points between which `fraction` of the power of `lo..=hi` lies, the rest split evenly
/// over both sides. Needs no filter width: it is a ratio.
pub fn occupied(dbm: &[f32], lo: usize, hi: usize, fraction: f64) -> Option<(usize, usize)> {
    if dbm.is_empty() || lo > hi || hi >= dbm.len() {
        return None;
    }
    let total: f64 = dbm[lo..=hi].iter().map(|&v| mw(v)).sum();
    let edge = total * (1.0 - fraction) / 2.0;
    let (mut a, mut b, mut acc) = (lo, hi, 0.0);
    while a < hi && acc + mw(dbm[a]) <= edge {
        acc += mw(dbm[a]);
        a += 1;
    }
    acc = 0.0;
    while b > a && acc + mw(dbm[b]) <= edge {
        acc += mw(dbm[b]);
        b -= 1;
    }
    Some((a, b))
}

/// The level half the points are below: the noise when signals are few
pub fn floor(dbm: &[f32]) -> f32 {
    let mut v = dbm.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    v.get(v.len() / 2).copied().unwrap_or(-200.0)
}

#[derive(Debug, PartialEq)]
pub struct Harmonic {
    pub n: u32,
    pub hz: f64,
    /// Level under the carrier in dB (negative), None when the sweep does not reach it
    pub dbc: Option<f32>,
    /// Not above the noise: the real harmonic is lower than `dbc`
    pub in_noise: bool,
}

/// What US amateur rules ask of a harmonic (FCC 97.307): 43 dB under the carrier below 30 MHz,
/// 60 dB above. Other services and countries have their own numbers.
pub fn harmonic_limit(carrier_hz: f64) -> f32 {
    if carrier_hz < 30e6 {
        -43.0
    } else {
        -60.0
    }
}

/// The 2nd to 5th harmonic of the carrier at point `carrier` of a sweep from `start` to `stop` Hz
pub fn harmonics(dbm: &[f32], start: f64, stop: f64, carrier: usize) -> Vec<Harmonic> {
    let n = dbm.len();
    if n < 2 || carrier >= n || stop <= start {
        return Vec::new();
    }
    let step = (stop - start) / n as f64;
    let fc = start + step * carrier as f64;
    let noise = floor(dbm);
    (2..=5u32)
        .map(|h| {
            let hz = fc * h as f64;
            let at = ((hz - start) / step).round();
            if at < 0.0 || at as usize >= n {
                return Harmonic { n: h, hz, dbc: None, in_noise: false };
            }
            // the carrier frequency is known to one step only: look a little to both sides
            let (a, b) = ((at as usize).saturating_sub(h as usize + 1), (at as usize + h as usize + 1).min(n - 1));
            let top = dbm[a..=b].iter().copied().fold(f32::MIN, f32::max);
            Harmonic { n: h, hz, dbc: Some(top - dbm[carrier]), in_noise: top < noise + 6.0 }
        })
        .collect()
}

const PLAN: &[(f64, f64, &str)] = &[
    (0.1485, 0.2835, "longwave broadcast"),
    (0.52, 1.71, "AM broadcast"),
    (1.8, 2.0, "160 m amateur"),
    (3.5, 4.0, "80 m amateur"),
    (7.0, 7.3, "40 m amateur"),
    (10.1, 10.15, "30 m amateur"),
    (14.0, 14.35, "20 m amateur"),
    (18.068, 18.168, "17 m amateur"),
    (21.0, 21.45, "15 m amateur"),
    (24.89, 24.99, "12 m amateur"),
    (26.96, 27.41, "CB"),
    (28.0, 29.7, "10 m amateur"),
    (2.3, 26.1, "shortwave"),
    (50.0, 54.0, "6 m amateur"),
    (87.5, 108.0, "FM broadcast"),
    (108.0, 118.0, "air navigation"),
    (118.0, 137.0, "airband voice"),
    (137.0, 138.0, "weather satellites"),
    (144.0, 148.0, "2 m amateur"),
    (156.0, 162.3, "marine VHF"),
    (162.3, 162.6, "weather radio"),
    (174.0, 216.0, "TV / DAB"),
    (222.0, 225.0, "1.25 m amateur"),
    (314.9, 315.1, "remotes 315"),
    (420.0, 450.0, "70 cm amateur"),
    (433.05, 434.79, "ISM 433 remotes"),
    (462.5, 467.75, "FRS/GMRS"),
    (470.0, 608.0, "UHF TV"),
    (863.0, 870.0, "ISM 868 / LoRa"),
    (902.0, 928.0, "ISM 915 / LoRa"),
    (1089.0, 1091.0, "ADS-B aircraft"),
    (1240.0, 1300.0, "23 cm amateur"),
    (1574.0, 1577.0, "GPS L1"),
    (2400.0, 2483.5, "Wi-Fi / Bluetooth 2.4 GHz"),
    (5150.0, 5895.0, "Wi-Fi 5 GHz"),
];

/// What a frequency is commonly used for, going by the band only. The narrowest band that holds
/// it wins. It says nothing about what the signal really is, and allocations differ by country.
pub fn identify(mhz: f64) -> Option<&'static str> {
    PLAN.iter().filter(|b| mhz >= b.0 && mhz <= b.1).min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).map(|b| b.2)
}

/// How often each point of a sweep was above a level
#[derive(Default)]
pub struct Occupancy {
    pub counts: Vec<u32>,
    pub sweeps: u32,
}

impl Occupancy {
    pub fn add(&mut self, dbm: &[f32], level: f32) {
        if self.counts.len() != dbm.len() {
            self.counts = vec![0; dbm.len()];
            self.sweeps = 0;
        }
        self.sweeps += 1;
        for (c, &v) in self.counts.iter_mut().zip(dbm) {
            *c += (v > level) as u32;
        }
    }

    pub fn percent(&self, i: usize) -> f32 {
        if self.sweeps == 0 {
            0.0
        } else {
            100.0 * self.counts[i] as f32 / self.sweeps as f32
        }
    }

    /// The busiest points, each the top of its own run of busy points: (point, percent)
    pub fn busiest(&self, count: usize) -> Vec<(usize, f32)> {
        let n = self.counts.len();
        let mut tops: Vec<(usize, f32)> = (0..n)
            .filter(|&i| self.counts[i] > 0 && (i == 0 || self.counts[i - 1] < self.counts[i]) && (i + 1 == n || self.counts[i + 1] <= self.counts[i]))
            .map(|i| (i, self.percent(i)))
            .collect();
        tops.sort_by(|a, b| b.1.total_cmp(&a.1));
        tops.truncate(count);
        tops
    }

    /// Share of the points that were ever busy, in percent
    pub fn used(&self) -> f32 {
        if self.counts.is_empty() {
            0.0
        } else {
            100.0 * self.counts.iter().filter(|&&c| c > 0).count() as f32 / self.counts.len() as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_of_a_flat_channel() {
        // 100 points of -60 dBm, filter as wide as the step: 20 dB more than one point
        let v = vec![-60.0f32; 100];
        assert!((channel_power(&v, 10e3, 10e3, 0, 99).unwrap() + 40.0).abs() < 0.01);
        // a filter ten times the step counts everything ten times: taken out again
        assert!((channel_power(&v, 10e3, 100e3, 0, 99).unwrap() + 50.0).abs() < 0.01);
        assert_eq!(channel_power(&v, 10e3, 0.0, 0, 99), None);
        assert_eq!(channel_power(&v, 10e3, 10e3, 5, 100), None);
    }

    #[test]
    fn occupied_bandwidth_is_the_signal() {
        let mut v = vec![-110.0f32; 200];
        for x in &mut v[80..120] {
            *x = -50.0;
        }
        let (a, b) = occupied(&v, 0, 199, 0.99).unwrap();
        assert!((80..=81).contains(&a) && (118..=119).contains(&b), "{a} {b}");
    }

    #[test]
    fn harmonics_of_a_carrier() {
        // 0 to 80 MHz in 800 points: carrier 14.2 MHz at -3 dBm, 2nd at -55 dBc, 3rd at -30 dBc
        let mut v = vec![-100.0f32; 800];
        v[142] = -3.0;
        v[284] = -58.0;
        v[426] = -33.0;
        let h = harmonics(&v, 0.0, 80e6, 142);
        assert_eq!(h.len(), 4);
        assert!((h[0].dbc.unwrap() + 55.0).abs() < 0.01 && !h[0].in_noise);
        assert!((h[1].dbc.unwrap() + 30.0).abs() < 0.01);
        assert!(h[2].in_noise && h[2].dbc.unwrap() < -90.0);
        assert!((h[3].hz - 71e6).abs() < 1.0 && h[3].dbc.is_some());
        assert_eq!(harmonics(&v, 0.0, 80e6, 400)[1].dbc, None); // 120 MHz is past the sweep
        assert_eq!(harmonic_limit(14.2e6), -43.0);
        assert_eq!(harmonic_limit(146e6), -60.0);
    }

    #[test]
    fn band_names() {
        assert_eq!(identify(98.1), Some("FM broadcast"));
        assert_eq!(identify(7.1), Some("40 m amateur"));
        assert_eq!(identify(9.5), Some("shortwave"));
        assert_eq!(identify(433.92), Some("ISM 433 remotes"));
        assert_eq!(identify(440.0), Some("70 cm amateur"));
        assert_eq!(identify(2437.0), Some("Wi-Fi / Bluetooth 2.4 GHz"));
        assert_eq!(identify(700.0), None);
    }

    #[test]
    fn occupancy_counts() {
        let mut o = Occupancy::default();
        let quiet = vec![-100.0f32; 10];
        let mut busy = quiet.clone();
        busy[3] = -40.0;
        busy[4] = -50.0;
        o.add(&quiet, -70.0);
        o.add(&busy, -70.0);
        o.add(&busy, -70.0);
        o.add(&{ let mut b = quiet.clone(); b[4] = -40.0; b[8] = -60.0; b }, -70.0);
        assert_eq!(o.sweeps, 4);
        assert_eq!(o.percent(4), 75.0);
        assert_eq!(o.busiest(5), vec![(4, 75.0), (8, 25.0)]);
        assert_eq!(o.used(), 30.0);
        o.add(&vec![-100.0; 5], -70.0); // another sweep size starts again
        assert_eq!(o.sweeps, 1);
    }
}
