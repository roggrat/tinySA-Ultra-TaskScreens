//! What the program remembers between runs: a text file of `key = value` lines.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub struct Settings {
    path: PathBuf,
    values: BTreeMap<String, String>,
}

/// `~/.config/tinysa-companion` (or `$XDG_CONFIG_HOME/tinysa-companion`)
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tinysa-companion")
}

impl Settings {
    pub fn load(path: PathBuf) -> Settings {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        Settings { path, values: Self::parse(&text) }
    }

    fn parse(text: &str) -> BTreeMap<String, String> {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.trim().to_string(), v.trim().replace("\\n", "\n")))
            .collect()
    }

    fn text(&self) -> String {
        self.values.iter().map(|(k, v)| format!("{k} = {}\n", v.replace('\n', "\\n"))).collect()
    }

    pub fn get<T: std::str::FromStr>(&self, key: &str, default: T) -> T {
        self.values.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    pub fn string(&self, key: &str, default: &str) -> String {
        self.values.get(key).cloned().unwrap_or_else(|| default.to_string())
    }

    pub fn set(&mut self, key: &str, value: impl ToString) {
        self.values.insert(key.to_string(), value.to_string());
    }

    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.path, self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings { path: PathBuf::new(), values: BTreeMap::new() };
        s.set("start_mhz", 87.5);
        s.set("macro1", "rbw auto\nattenuate auto");
        s.set("name", "my sweep = test");
        let back = Settings { path: PathBuf::new(), values: Settings::parse(&s.text()) };
        assert_eq!(back.get("start_mhz", 0.0), 87.5);
        assert_eq!(back.string("macro1", ""), "rbw auto\nattenuate auto");
        assert_eq!(back.string("name", ""), "my sweep = test");
        assert_eq!(back.get("missing", 7), 7);
        assert_eq!(back.get("name", 7), 7); // not a number: the default
    }
}
