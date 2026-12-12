//! Suggestions for filters and attenuators to put on the tinySA for what is being done. They follow
//! the tinySA Ultra's specification and its wiki pages on Ultra mode and limitations: the input has
//! its own low-pass filter up to about 800 MHz and none above; the generator is a sine with
//! harmonics below -40 dBc up to 800 MHz and a square wave or a signal with spurs above.

fn mhz(v: f64) -> String {
    if v >= 1000.0 {
        format!("{:.2} GHz", v / 1000.0)
    } else if v >= 10.0 {
        format!("{v:.0} MHz")
    } else {
        format!("{v:.2} MHz")
    }
}

/// Above this the input low-pass filter is bypassed: Ultra mode
pub const ULTRA_START: f64 = 800.0;
/// Levels are corrected up to here
pub const CALIBRATED: f64 = 6000.0;
/// The most Ultra mode reaches with the default harmonic setting
pub const ULTRA_MAX: f64 = 12000.0;

/// What to know about a sweep that reaches into Ultra mode, from the wiki's Ultra mode and
/// Limitations pages. `clean`: mirror and spur removal is not switched off.
pub fn ultra(start: f64, stop: f64, clean: bool) -> Vec<String> {
    let mut t = Vec::new();
    if stop <= ULTRA_START {
        return t;
    }
    if clean {
        t.push("Slower: above 800 MHz every point is measured several times to remove mirrors and spurs. \
                0 to 6 GHz takes about 14 seconds."
            .to_string());
        t.push("Short bursts, sweeping signals and signals wider than about 600 kHz (Wi-Fi, LTE, digital TV) can be \
                missed or shown at wrong frequencies. A signal that moves or vanishes when you change the span is not real."
            .to_string());
    } else {
        t.push("Spur removal is off: fast, and it catches short transmissions (use Max hold), but mirrors and false \
                signals show unless a band-pass filter or an antenna made for the band is on the input."
            .to_string());
    }
    if start < ULTRA_START {
        t.push("This sweep crosses 800 MHz: below it the input filter is in, above it is not. Speed and noise floor change there."
            .to_string());
    }
    if stop > 2500.0 {
        t.push(format!(
            "Less sensitive up here: about 10 dB above 2.5 GHz{}. Weak signals drown sooner.",
            if stop > 5300.0 { " and 25 dB above 5.3 GHz" } else { "" }));
    }
    if stop > CALIBRATED {
        t.push("Above 6 GHz levels are not calibrated and sensitivity falls quickly: trust frequencies, not levels.".to_string());
    }
    t.push("The tinySA's own oscillator leaks out of the connector in Ultra mode, up to -10 dBm. An antenna radiates it, \
            and a sensitive circuit on the input gets it."
        .to_string());
    t
}

pub fn spectrum(start: f64, stop: f64, lna: bool) -> Vec<String> {
    let mut t = Vec::new();
    if stop > 800.0 {
        t.push(format!(
            "Above 800 MHz the tinySA works without its input low-pass filter (Ultra mode), so mirrors and \
             false signals can show. A band-pass filter for {} to {}, or an antenna made for that band, removes them.",
            mhz(start.max(800.0)), mhz(stop)));
    }
    if stop <= 60.0 {
        t.push(format!(
            "Measuring below {} with an antenna: FM broadcast and other strong VHF signals still reach the mixer \
             and can overload it. A low-pass filter with its cutoff just above {} keeps them out \
             (a 30 MHz low-pass filter for HF).",
            mhz(stop), mhz(stop)));
    }
    if lna {
        t.push("With the LNA on the input attenuator is off, so strong signals overload the tinySA easily. \
                A low-pass or band-pass filter for the band you measure keeps strong signals outside it away."
            .to_string());
    }
    if start >= 1.0 && stop >= start * 2.0 && stop <= 800.0 {
        t.push("Looking for a transmitter's harmonics: never connect it directly. Use an attenuator or a coupler \
                so the tinySA gets less than 0 dBm, best below -25 dBm. No low-pass filter here: it would remove what \
                you want to see. A harmonic that drops more than 10 dB when you add 10 dB of attenuation is made \
                inside the tinySA."
            .to_string());
    }
    t
}

/// `cleanest`: the output path straight from the synthesizer, a square wave above 800 MHz
pub fn generator(freq: f64, cleanest: bool) -> Vec<String> {
    if freq <= 800.0 {
        vec![format!(
            "Up to 800 MHz the output is a sine with harmonics below -40 dBc. If what you test needs it cleaner \
             (a receiver's image rejection, a filter's stop band), add a low-pass filter with its cutoff between {} and {}.",
            mhz(freq * 1.1), mhz(freq * 1.8))]
    } else if cleanest {
        vec![format!(
            "Above 800 MHz the Cleanest path gives a square wave: strong harmonics at 3 and 5 times the frequency. \
             A low-pass filter with its cutoff between {} and {} removes them.",
            mhz(freq * 1.2), mhz(freq * 2.5))]
    } else {
        vec![format!(
            "Above 800 MHz the Accurate path can have strong spurs beside the signal. A band-pass filter around {} \
             removes them; a low-pass filter only helps against the ones above it.",
            mhz(freq))]
    }
}

pub fn radio(freq: f64) -> Vec<String> {
    if freq < 30.0 {
        vec!["AM and shortwave with a wire antenna: strong FM broadcast stations can overload the input and show up \
              as noise or false stations. A 30 MHz low-pass filter (or an AM broadcast band-pass filter) between \
              antenna and tinySA helps."
            .to_string()]
    } else if (108.0..=175.0).contains(&freq) {
        vec!["Airband and weather radio sit just above the FM broadcast band. Near strong FM transmitters an FM \
              band-stop filter (88 to 108 MHz) helps; a low-pass filter does not, the FM band is below these."
            .to_string()]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_tips_follow_the_range() {
        assert!(spectrum(87.5, 108.0, false).is_empty());
        assert!(spectrum(0.0, 30.0, false)[0].contains("30 MHz low-pass"));
        assert!(spectrum(2400.0, 2500.0, false)[0].contains("2.40 GHz to 2.50 GHz"));
        assert!(spectrum(87.5, 108.0, true)[0].contains("LNA"));
        let h = spectrum(7.0, 75.0, false);
        assert!(h.len() == 1 && h[0].contains("attenuator"), "{h:?}");
    }

    #[test]
    fn ultra_tips_follow_the_range() {
        assert!(ultra(87.5, 108.0, true).is_empty());
        let wifi = ultra(2400.0, 2500.0, true);
        assert!(wifi[0].contains("Slower") && wifi.iter().any(|t| t.contains("-10 dBm")), "{wifi:?}");
        assert!(!wifi.iter().any(|t| t.contains("crosses") || t.contains("2.5 GHz")));
        assert!(ultra(2400.0, 2500.0, false)[0].contains("Spur removal is off"));
        let all = ultra(0.0, 12000.0, true);
        assert!(all.iter().any(|t| t.contains("crosses")) && all.iter().any(|t| t.contains("25 dB above 5.3 GHz")));
        assert!(all.iter().any(|t| t.contains("not calibrated")));
    }

    #[test]
    fn generator_tips_follow_frequency_and_path() {
        assert!(generator(100.0, false)[0].contains("between 110 MHz and 180 MHz"));
        assert!(generator(1000.0, true)[0].contains("square wave"));
        assert!(generator(1000.0, false)[0].contains("band-pass"));
    }

    #[test]
    fn radio_tips() {
        assert!(radio(1.01)[0].contains("30 MHz low-pass"));
        assert!(radio(98.1).is_empty());
        assert!(radio(162.55)[0].contains("band-stop"));
    }
}
