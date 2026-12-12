//! Wi-Fi channels, and the networks this computer's own Wi-Fi card hears. The tinySA cannot read a
//! network name: it measures power in a narrow filter and never sees the data. The computer can, so
//! its list is laid over the spectrum: `system_profiler` on macOS, `nmcli` on Linux.

use std::process::Command;

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    /// None when the system hides it (macOS without Location permission) or the network hides it
    pub name: Option<String>,
    pub channel: u32,
    pub width_mhz: u32,
    pub six_ghz: bool,
    /// dBm at the computer's antenna, not at the tinySA
    pub signal: Option<i32>,
}

/// Centre of a 20 MHz channel in MHz
pub fn channel_mhz(channel: u32, six_ghz: bool) -> Option<f64> {
    match channel {
        _ if six_ghz && (1..=233).contains(&channel) => Some(5950.0 + 5.0 * channel as f64),
        1..=13 => Some(2407.0 + 5.0 * channel as f64),
        14 => Some(2484.0),
        32..=177 => Some(5000.0 + 5.0 * channel as f64),
        _ => None,
    }
}

impl Network {
    /// The part of the spectrum the network uses: lowest and highest frequency in MHz. A wide 5 GHz
    /// network is named after one of its 20 MHz channels; the block it lies in is fixed by the plan.
    pub fn span_mhz(&self) -> Option<(f64, f64)> {
        let mut centre = channel_mhz(self.channel, self.six_ghz)?;
        let n = self.width_mhz / 20;
        if n > 1 && !self.six_ghz {
            if let Some(base) = [36u32, 100, 149].into_iter().rev().find(|&b| self.channel >= b) {
                let group = (self.channel - base) / 4 / n;
                centre = channel_mhz(base + group * n * 4, false)? + (n - 1) as f64 * 10.0;
            }
        }
        let half = self.width_mhz.max(20) as f64 / 2.0;
        Some((centre - half, centre + half))
    }

    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| "name hidden".into())
    }
}

/// The 20 MHz channels with their centres inside a range, for the marks on the graph
pub fn channels_in(start: f64, stop: f64) -> Vec<(u32, f64)> {
    let two = (1..=13u32).map(|c| (c, 2407.0 + 5.0 * c as f64));
    let five = (36..=64).step_by(4).chain((100..=144).step_by(4)).chain((149..=177).step_by(4)).map(|c| (c, 5000.0 + 5.0 * c as f64));
    two.chain(five).filter(|&(_, f)| f >= start && f <= stop).collect()
}

/// Does a sweep touch a Wi-Fi band?
pub fn in_band(start: f64, stop: f64) -> bool {
    (start < 2495.0 && stop > 2400.0) || (start < 5895.0 && stop > 5150.0)
}

fn value<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    let at = block.find(&format!("\"{key}\""))?;
    let rest = &block[at + key.len() + 2..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(&rest[..rest.find('"')?])
}

/// The networks in the JSON of `system_profiler SPAirPortDataType -json`: flat objects with a name
/// and a channel like "161 (5GHz, 80MHz)".
pub fn parse_macos(json: &str) -> Vec<Network> {
    let mut found = Vec::new();
    for block in json.split('{') {
        let block = block.split('}').next().unwrap_or("");
        let (Some(name), Some(channel)) = (value(block, "_name"), value(block, "spairport_network_channel")) else { continue };
        let Some(number) = channel.split_whitespace().next().and_then(|n| n.parse().ok()) else { continue };
        let width = channel.split([',', ')']).nth(1).and_then(|w| w.trim().trim_end_matches("MHz").parse().ok()).unwrap_or(20);
        let signal = value(block, "spairport_signal_noise").and_then(|s| s.split_whitespace().next()?.parse().ok());
        let name = (!name.is_empty() && !name.contains("redacted")).then(|| name.to_string());
        found.push(Network { name, channel: number, width_mhz: width, six_ghz: channel.contains("6GHz"), signal });
    }
    found
}

/// The lines of `nmcli -t -f SSID,CHAN,SIGNAL,FREQ dev wifi list`: "name:6:70:2437 MHz", the
/// signal in percent, a colon in a name written as "\:".
pub fn parse_nmcli(text: &str) -> Vec<Network> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut parts = line.rsplitn(4, ':');
        let (Some(freq), Some(signal), Some(channel), Some(name)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(channel) = channel.parse() else { continue };
        let freq: f64 = freq.split_whitespace().next().and_then(|f| f.parse().ok()).unwrap_or(0.0);
        let name = name.replace("\\:", ":");
        found.push(Network {
            name: (!name.is_empty()).then_some(name),
            channel,
            width_mhz: 20,
            six_ghz: freq > 5925.0,
            signal: signal.parse::<i32>().ok().map(|p| p / 2 - 100),
        });
    }
    found
}

/// Asks the system for the networks around. Takes a few seconds.
pub fn scan() -> Result<Vec<Network>, String> {
    let run = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
        if !out.status.success() {
            return Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if cfg!(target_os = "macos") {
        run("system_profiler", &["SPAirPortDataType", "-json"]).map(|t| parse_macos(&t))
    } else {
        run("nmcli", &["-t", "-f", "SSID,CHAN,SIGNAL,FREQ", "dev", "wifi", "list", "--rescan", "yes"]).map(|t| parse_nmcli(&t))
    }
}

/// What the demo device "hears": its two Wi-Fi signals
pub fn demo() -> Vec<Network> {
    vec![
        Network { name: Some("Demo network".into()), channel: 6, width_mhz: 20, six_ghz: false, signal: Some(-58) },
        Network { name: None, channel: 44, width_mhz: 80, six_ghz: false, signal: Some(-71) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels() {
        assert_eq!(channel_mhz(1, false), Some(2412.0));
        assert_eq!(channel_mhz(6, false), Some(2437.0));
        assert_eq!(channel_mhz(14, false), Some(2484.0));
        assert_eq!(channel_mhz(36, false), Some(5180.0));
        assert_eq!(channel_mhz(165, false), Some(5825.0));
        assert_eq!(channel_mhz(1, true), Some(5955.0));
        assert_eq!(channel_mhz(20, false), None);
        assert_eq!(channels_in(2400.0, 2500.0).len(), 13);
        assert_eq!(channels_in(5150.0, 5250.0), vec![(36, 5180.0), (40, 5200.0), (44, 5220.0), (48, 5240.0)]);
        assert!(in_band(2400.0, 2500.0) && in_band(0.0, 6000.0) && !in_band(87.5, 108.0) && !in_band(2500.0, 5100.0));
    }

    #[test]
    fn wide_networks_lie_in_their_block() {
        let n = |channel, width_mhz| Network { name: None, channel, width_mhz, six_ghz: false, signal: None };
        assert_eq!(n(6, 20).span_mhz(), Some((2427.0, 2447.0)));
        assert_eq!(n(161, 80).span_mhz(), Some((5735.0, 5815.0)));
        assert_eq!(n(153, 80).span_mhz(), Some((5735.0, 5815.0)));
        assert_eq!(n(44, 40).span_mhz(), Some((5210.0, 5250.0)));
        assert_eq!(n(36, 160).span_mhz(), Some((5170.0, 5330.0)));
        assert_eq!(n(100, 80).span_mhz(), Some((5490.0, 5570.0)));
    }

    #[test]
    fn macos_report() {
        let json = r#"{"SPAirPortDataType":[{"spairport_airport_interfaces":[{"_name":"en0",
          "spairport_airport_other_local_wireless_networks":[
            {"_name":"<redacted>","spairport_network_channel":"161 (5GHz, 80MHz)","spairport_network_phymode":"802.11ax"},
            {"_name":"Home","spairport_network_channel":"1 (2GHz, 20MHz)","spairport_signal_noise":"-57 dBm / -98 dBm"}],
          "spairport_current_network_information":{"spairport_network_channel":"1 (2GHz, 20MHz)"}}]}]}"#;
        let n = parse_macos(json);
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0], Network { name: None, channel: 161, width_mhz: 80, six_ghz: false, signal: None });
        assert_eq!(n[1], Network { name: Some("Home".into()), channel: 1, width_mhz: 20, six_ghz: false, signal: Some(-57) });
    }

    #[test]
    fn nmcli_list() {
        let n = parse_nmcli("Home\\: upstairs:6:70:2437 MHz\n:149:40:5745 MHz\nnot a line\n");
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0], Network { name: Some("Home: upstairs".into()), channel: 6, width_mhz: 20, six_ghz: false, signal: Some(-65) });
        assert_eq!(n[1].name, None);
    }
}
