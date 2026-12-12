//! The window: spectrum, signal generator, radio, the device's own screen, console and device page.

use crate::settings::{config_dir, Settings};
use crate::safety::{self, Verdict};
use crate::decode::{self, Decoder, Kind};
use crate::measure;
use crate::tips;
use crate::wifi;
use crate::worker::{Spur, self, Activity, Event, RadioMode, RadioSettings, Request, ScanSettings};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, Plot, PlotBounds, PlotImage, PlotPoint, PlotPoints, Points, Text, VLine};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const RBW_KHZ: &[f32] = &[0.2, 1.0, 3.0, 10.0, 30.0, 100.0, 300.0, 600.0, 850.0];
const POINTS: &[usize] = &[51, 101, 145, 290, 450, 900, 1800, 3600, 10000, 30000];
const AVERAGES: &[usize] = &[1, 2, 4, 8, 16, 32, 64];
const PRESETS: &[(&str, f64, f64)] = &[
    ("0 - 800 MHz", 0.0, 800.0),
    ("HF 0 - 30 MHz", 0.0, 30.0),
    ("FM radio 87.5 - 108", 87.5, 108.0),
    ("Airband 118 - 137", 118.0, 137.0),
    ("2 m 144 - 148", 144.0, 148.0),
    ("70 cm 420 - 450", 420.0, 450.0),
    ("ISM 433", 433.0, 435.0),
    ("ISM 902 - 928 (Ultra)", 902.0, 928.0),
    ("ADS-B 1090 (Ultra)", 1080.0, 1100.0),
    ("23 cm 1240 - 1300 (Ultra)", 1240.0, 1300.0),
    ("GPS L1 1575 (Ultra)", 1565.0, 1586.0),
    ("2.4 GHz (Ultra)", 2400.0, 2500.0),
    ("5 GHz Wi-Fi (Ultra)", 5150.0, 5850.0),
    ("Survey 0 - 6 GHz (Ultra, 14 s)", 0.0, 6000.0),
];

/// What enabling Ultra mode means, to be read before it is switched on
const ULTRA_TERMS: &[&str] = &[
    "Above 800 MHz the input filter is bypassed. Sweeps there are slower, because every point is measured several times to remove mirrors and spurs.",
    "Very short signals and sweeping signals are missed.",
    "Wide or complex signals (wider than about 600 kHz) can show false signals, or show at wrong frequencies.",
    "The tinySA's oscillator leaks out of the RF connector, up to -10 dBm. An antenna radiates it.",
    "Levels are calibrated up to 6 GHz. Sensitivity is about 10 dB lower above 2.5 GHz and 25 dB lower above 5.3 GHz.",
    "The safe input level does not change: best below -25 dBm, never more than 0 dBm, +6 dBm can damage it.",
];

const RF_CHECKS: &[&str] = &[
    "The output is on the same connector as the analyzer input. Nothing may send power back into it: no transmitter, no amplifier output, no line with more than 5 V DC.",
    "An antenna on the connector radiates the signal. Transmit only where and on what frequency you are allowed to.",
    "Into a receiver or amplifier: start low (-60 dBm or less) and check what its input can take.",
    "Above 800 MHz the output is not a clean sine: harmonics or spurs come with it, and the level is less exact.",
];

const SAFE_USE: &[&str] = &[
    "Input level: best below -25 dBm, never more than 0 dBm. +6 dBm can damage the tinySA.",
    "Never connect a transmitter directly. 1 W needs 40 dB of external attenuation, 10 W 50 dB, 100 W 60 dB, rated for the power.",
    "More than 5 V DC on the line: a DC blocker first, then at least 3 dB of attenuation.",
    "Static kills the input: no telescopic or long wire antenna straight on it, and none in a thunderstorm.",
    "With the LNA on, the internal attenuator is off: strong signals overload it at once.",
    "The program sees a signal only after it reached the tinySA. It can warn, it cannot protect.",
];
const WATERFALL_ROWS: usize = 160;
const MAX_MARKERS: usize = 8;
const MAX_STATIONS: usize = 16;
const MARKER_COLOURS: [Color32; 4] =
    [Color32::from_rgb(255, 200, 0), Color32::from_rgb(0, 220, 255), Color32::from_rgb(255, 110, 200), Color32::from_rgb(140, 255, 120)];
const MEMORY_COLOURS: [Color32; 3] = [Color32::from_rgb(200, 160, 255), Color32::from_rgb(255, 170, 90), Color32::from_rgb(170, 170, 170)];
const TIP: Color32 = Color32::from_rgb(235, 200, 110);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Spectrum,
    Generator,
    Radio,
    Decode,
    Screen,
    Console,
    Device,
}

#[derive(PartialEq, Clone, Copy)]
enum Modulation {
    Off,
    Am,
    Fm,
}

struct Connection {
    name: String,
    version: String,
    width: usize,
    height: usize,
}

impl Connection {
    fn ultra(&self) -> bool {
        self.width == 480
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Lower {
    Markers,
    Measure,
    Monitor,
}

#[derive(Clone)]
struct Trace {
    start: u64,
    stop: u64,
    dbm: Vec<f32>,
}

impl Trace {
    fn mhz(&self, i: usize) -> f64 {
        (self.start as f64 + (self.stop - self.start) as f64 / self.dbm.len() as f64 * i as f64) / 1e6
    }
    fn index(&self, mhz: f64) -> usize {
        let span = (self.stop - self.start) as f64 / 1e6;
        if span <= 0.0 || self.dbm.is_empty() {
            return 0;
        }
        let i = ((mhz - self.start as f64 / 1e6) / span * self.dbm.len() as f64).round();
        (i.max(0.0) as usize).min(self.dbm.len() - 1)
    }
    fn csv(&self, name: &str) -> String {
        let mut text = String::new();
        if !name.is_empty() {
            text += &format!("# {name}\n");
        }
        text += "frequency_hz,dbm\n";
        for i in 0..self.dbm.len() {
            text += &format!("{},{:.2}\n", (self.mhz(i) * 1e6).round() as u64, self.dbm[i]);
        }
        text
    }
    /// Reads what `csv` writes, and any other file with frequency in Hz and level in the first two columns
    fn from_csv(text: &str) -> Option<Trace> {
        let rows: Vec<(f64, f32)> = text
            .lines()
            .filter_map(|l| {
                let mut c = l.split(|ch| ch == ',' || ch == ';' || ch == '\t');
                Some((c.next()?.trim().parse().ok()?, c.next()?.trim().parse().ok()?))
            })
            .collect();
        if rows.len() < 2 {
            return None;
        }
        let step = (rows[rows.len() - 1].0 - rows[0].0) / (rows.len() - 1) as f64;
        Some(Trace { start: rows[0].0 as u64, stop: (rows[rows.len() - 1].0 + step) as u64, dbm: rows.iter().map(|r| r.1).collect() })
    }
}

#[derive(Clone, Copy)]
struct Marker {
    mhz: f64,
    delta: bool,
}

#[derive(Clone, PartialEq)]
struct Station {
    mhz: f64,
    mode: RadioMode,
    name: String,
}

fn mode_name(m: RadioMode) -> &'static str {
    match m {
        RadioMode::Am => "AM",
        RadioMode::Fm => "FM",
        RadioMode::Nfm => "NFM",
    }
}

fn mode_from(s: &str) -> RadioMode {
    match s {
        "FM" => RadioMode::Fm,
        "NFM" => RadioMode::Nfm,
        _ => RadioMode::Am,
    }
}

/// Bands where a signal is most likely something to listen to: (from, to, mode, channel step, name), MHz
const AUDIBLE: &[(f64, f64, RadioMode, f64, &str)] = &[
    (0.52, 1.71, RadioMode::Am, 0.01, "AM broadcast"),
    (2.3, 26.1, RadioMode::Am, 0.005, "shortwave"),
    (26.96, 27.41, RadioMode::Am, 0.005, "CB"),
    (87.5, 108.0, RadioMode::Fm, 0.1, "FM broadcast"),
    (118.0, 137.0, RadioMode::Am, 0.025, "airband"),
    (144.0, 148.0, RadioMode::Nfm, 0.005, "2 m amateur"),
    (156.0, 162.3, RadioMode::Nfm, 0.025, "marine VHF"),
    (162.3, 162.6, RadioMode::Nfm, 0.025, "weather radio"),
    (420.0, 450.0, RadioMode::Nfm, 0.0125, "70 cm amateur"),
    (462.5, 467.75, RadioMode::Nfm, 0.0125, "FRS/GMRS"),
];

/// If this frequency is in a band that carries sound: the channel it falls on, how to listen, and the band's name
fn audible(mhz: f64) -> Option<(f64, RadioMode, &'static str)> {
    let &(_, _, mode, step, name) = AUDIBLE.iter().find(|b| mhz >= b.0 && mhz <= b.1)?;
    Some(((mhz / step).round() * step, mode, name))
}

/// A name the tinySA's command line and screen can take: plain characters, 14 at most
fn station_name(name: &str) -> String {
    name.trim().chars().filter(|c| c.is_ascii_alphanumeric() || " .-+/".contains(*c)).take(14).collect()
}

/// The commands that replace the presets in the tinySA and save them on its SD card
/// The commands that put the user's own bands into the tinySA: names of 11 plain characters
fn band_commands(bands: &[(f64, f64, String)]) -> Vec<String> {
    let mut c = vec!["band clear".to_string()];
    for (a, b, name) in bands.iter().take(4) {
        let name: String = station_name(name).chars().take(11).collect::<String>().trim().replace(' ', "_");
        c.push(format!("band add {:.0} {:.0} {}", a * 1e6, b * 1e6, if name.is_empty() { "band".into() } else { name }));
    }
    c.push("band save".to_string());
    c
}

fn station_commands(stations: &[Station]) -> Vec<String> {
    let mut c = vec!["station clear".to_string()];
    for s in stations.iter().take(MAX_STATIONS) {
        let name = station_name(&s.name).replace(' ', "_");
        let name = if name.is_empty() { "-".to_string() } else { name };
        c.push(format!("station add {} {} {}", (s.mhz * 1e6).round() as u64, mode_name(s.mode).to_lowercase(), name));
    }
    c.push("station save".to_string());
    c
}

// ---------------------------------------------------------------------- looks

const ACCENT: Color32 = Color32::from_rgb(38, 176, 164);
const ACCENT_DARK: Color32 = Color32::from_rgb(24, 122, 116);
const BG: Color32 = Color32::from_rgb(14, 18, 25);
const PANEL: Color32 = Color32::from_rgb(20, 25, 34);
const CARD: Color32 = Color32::from_rgb(27, 34, 46);
const EDGE: Color32 = Color32::from_rgb(46, 57, 74);
const TEXT: Color32 = Color32::from_rgb(222, 228, 238);
const DIM: Color32 = Color32::from_rgb(134, 147, 166);
const RED: Color32 = Color32::from_rgb(214, 69, 58);
const GREEN: Color32 = Color32::from_rgb(40, 150, 90);

fn theme(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, Rounding, Stroke, TextStyle};
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    style.spacing.interact_size.y = 26.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0_f32, EDGE);
    v.extreme_bg_color = Color32::from_rgb(10, 13, 18);
    v.faint_bg_color = Color32::from_rgb(33, 41, 55);
    v.selection.bg_fill = ACCENT_DARK;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    let round = Rounding::same(6.0);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    v.widgets.noninteractive.rounding = round;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.inactive.bg_fill = Color32::from_rgb(42, 52, 68);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 52, 68);
    v.widgets.inactive.rounding = round;
    v.widgets.hovered.bg_fill = Color32::from_rgb(56, 69, 90);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 69, 90);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.hovered.rounding = round;
    v.widgets.active.bg_fill = ACCENT_DARK;
    v.widgets.active.weak_bg_fill = ACCENT_DARK;
    v.widgets.active.rounding = round;
    v.widgets.open.rounding = round;
    ctx.set_style(style);
}

/// A titled box that fills the width it is given: the building block of every page
fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(CARD)
        .stroke(egui::Stroke::new(1.0_f32, EDGE))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(RichText::new(title.to_uppercase()).size(11.0).strong().color(ACCENT));
            }
            add(ui)
        })
        .inner
}

/// A small coloured label, for the status bar and the header
fn chip(ui: &mut egui::Ui, text: &str, colour: Color32) {
    egui::Frame::none().fill(colour.gamma_multiply(0.16)).rounding(10.0).inner_margin(egui::Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
        ui.label(RichText::new(text).small().color(colour));
    });
}

/// A filled button of a given size
fn big_button(text: &str, size: f32, fill: Color32, min: egui::Vec2) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).size(size).strong().color(Color32::WHITE)).fill(fill).rounding(8.0).min_size(min)
}

fn section(text: &str) -> RichText {
    RichText::new(text.to_uppercase()).size(11.0).strong().color(ACCENT)
}

fn note(text: &str) -> RichText {
    RichText::new(text).small().color(DIM)
}

pub struct App {
    requests: Sender<Request>,
    events: Receiver<Event>,
    settings: Settings,
    ports: Vec<String>,
    port: Option<String>,
    connection: Option<Connection>,
    connecting: bool,
    status: String,
    tab: Tab,
    activity: Activity,

    start_mhz: f64,
    stop_mhz: f64,
    points: usize,
    rbw: Option<f32>,
    atten: Option<u8>,
    lna: bool,
    /// Ultra mode enabled on the tinySA; None: not known (stock firmware does not say)
    ultra: Option<bool>,
    spur: Spur,
    /// Ultra mode is asked for: the terms are shown, with the range to go to after a yes
    ultra_ask: Option<Option<(f64, f64)>>,
    rf_ask: bool,
    rf_confirmed: bool,
    safety_seen: bool,
    /// The station list is being stepped through: station shown and since when
    decoder: Decoder,
    decode_mhz: f64,
    decode_want: bool,
    decode_sound: bool,
    decode_log: Vec<(String, String)>,
    scan: Option<(usize, Instant)>,
    scan_dwell: f64,
    wav_on: bool,
    weather: Vec<(String, String, String)>,
    /// The user's own bands for the tinySA's Band Scan screen: start, stop in MHz, name
    own_bands: Vec<(f64, f64, String)>,
    own_band_name: Option<String>,
    lower: Lower,
    limit_on: bool,
    limit_dbm: f64,
    alert_on: bool,
    alert_lo: f64,
    alert_hi: f64,
    alert_dbm: f64,
    alert_active: bool,
    alert_log: Vec<String>,
    occupancy: measure::Occupancy,
    occupancy_on: bool,
    /// A recording being looked at again: its sweeps and the one shown
    replay: Option<(Vec<Trace>, usize)>,
    replay_path: Option<String>,
    last_recording: Option<PathBuf>,
    wifi_marks: bool,
    wifi_networks: Vec<wifi::Network>,
    wifi_scan: Option<Receiver<Result<Vec<wifi::Network>, String>>>,
    wifi_note: String,
    sent: Option<ScanSettings>,
    running: bool,

    sweep: Option<Trace>,
    history: VecDeque<Vec<f32>>,
    max_hold: Vec<f32>,
    min_hold: Vec<f32>,
    average: Vec<f32>,
    avg_n: usize,
    show_live: bool,
    show_max: bool,
    show_min: bool,
    show_waterfall: bool,
    memories: [Option<Trace>; 3],
    show_memory: [bool; 3],
    normalize: Option<Vec<f32>>,
    top_dbm: f64,
    bottom_dbm: f64,
    markers: Vec<Marker>,
    selected: Option<usize>,
    track_peak: bool,
    sweep_took: Duration,
    sweep_count: u64,
    waterfall: VecDeque<Vec<f32>>,
    waterfall_texture: Option<egui::TextureHandle>,
    waterfall_dirty: bool,
    sweep_name: String,
    recording: Option<(PathBuf, u32)>,
    load_memory: Option<(usize, String)>,

    generating: bool,
    gen_mhz: f64,
    gen_level: f64,
    gen_rf: bool,
    gen_cleanest: bool,
    gen_mod: Modulation,
    gen_rate: f64,
    gen_depth: f64,
    gen_deviation: f64,
    gen_sent: Vec<String>,
    /// A value is being dragged: wait with sending until it is let go
    gen_hold: bool,

    radio_mhz: f64,
    radio_mode: RadioMode,
    radio_volume: f32,
    radio_want: bool,
    radio_playing: bool,
    radio_note: String,
    radio_sent: Option<(RadioSettings, f32)>,
    audio_level: f32,
    stations: Vec<Station>,
    station_edit: String,

    screen_texture: Option<egui::TextureHandle>,
    screen_rgb: Option<(usize, usize, Vec<u8>)>,
    mirror_live: bool,
    invert: bool,
    pressed: Option<(usize, usize, Instant)>,

    console_input: String,
    console: Vec<(String, String)>,
    console_history: Vec<String>,
    history_at: usize,
    macros: [(String, String); 4],
    macro_edit: Option<usize>,

    battery: Option<f32>,
    battery_log: Vec<[f64; 2]>,
    started: Instant,
    info: String,
    save_dir: PathBuf,
    screenshot_wanted: bool,
    /// What the last sweep said about the level at the input: strongest signal and the verdict on it
    input_level: Option<(f64, f32, Verdict)>,
    /// What the program did by itself when the input was too strong, until the level is fine again
    guard_note: String,
    source_watts: f64,
}

pub fn run(connect: Option<Option<String>>, tab: &str) -> eframe::Result {
    let tab = match tab {
        "generator" => Tab::Generator,
        "radio" => Tab::Radio,
        "decode" => Tab::Decode,
        "screen" => Tab::Screen,
        "console" => Tab::Console,
        "device" => Tab::Device,
        _ => Tab::Spectrum,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 940.0]).with_min_inner_size([1180.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native("tinySA companion", options, Box::new(move |cc| Ok(Box::new(App::new(cc, connect, tab)))))
}

/// Seconds since 1970 to (year, month, day, hour, minute, second)
fn civil(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Howard Hinnant's civil_from_days
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64
}

/// "2026-12-12_183015", UTC
fn timestamp() -> String {
    let (y, m, d, h, mi, s) = civil(now_secs());
    format!("{y:04}-{m:02}-{d:02}_{h:02}{mi:02}{s:02}")
}

/// The tinySA's command to set its clock to this PC's local time
fn clock_command() -> String {
    let t = now_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    clock_command_for(tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64, tm.tm_hour as i64, tm.tm_min as i64, tm.tm_sec as i64)
}

/// The numbers go as they read: 2026-12-12 18:30:15 is "time b 0x261212 0x183015"
fn clock_command_for(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> String {
    format!("time b 0x{:02}{m:02}{d:02} 0x{h:02}{mi:02}{s:02}", y % 100)
}

fn heat(v: f32) -> [u8; 3] {
    const STOPS: [[f32; 3]; 5] = [[5.0, 5.0, 40.0], [20.0, 40.0, 200.0], [0.0, 200.0, 220.0], [250.0, 230.0, 40.0], [255.0, 40.0, 30.0]];
    let x = v.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    let t = x - i as f32;
    let mut c = [0u8; 3];
    for k in 0..3 {
        c[k] = (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * t) as u8;
    }
    c
}

/// Local maxima that stand at least 10 dB above the median, strongest first
fn find_peaks(dbm: &[f32], count: usize) -> Vec<usize> {
    if dbm.len() < 5 {
        return Vec::new();
    }
    let mut sorted = dbm.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let floor = sorted[sorted.len() / 2];
    let mut peaks: Vec<usize> = (0..dbm.len())
        .filter(|&i| {
            let reach = (dbm.len() / 60).max(3); // one signal, one peak, also with a flat top
            let lo = i.saturating_sub(reach);
            let hi = (i + reach).min(dbm.len() - 1);
            dbm[i] > floor + 10.0 && (lo..=hi).all(|j| dbm[j] < dbm[i] || j == i || (dbm[j] == dbm[i] && j > i))
        })
        .collect();
    peaks.sort_by(|&a, &b| dbm[b].total_cmp(&dbm[a]));
    peaks.truncate(count);
    peaks
}

/// The strongest point, with its position and level refined by a parabola through its neighbours.
/// Returns (index with fraction, level).
fn interpolated_peak(dbm: &[f32]) -> Option<(f64, f32)> {
    let i = (0..dbm.len()).max_by(|&a, &b| dbm[a].total_cmp(&dbm[b]))?;
    if i == 0 || i + 1 >= dbm.len() {
        return Some((i as f64, dbm[i]));
    }
    let (a, b, c) = (dbm[i - 1], dbm[i], dbm[i + 1]);
    let bend = a - 2.0 * b + c;
    if bend >= 0.0 {
        return Some((i as f64, b));
    }
    let shift = 0.5 * (a - c) / bend;
    Some((i as f64 + shift as f64, b - 0.25 * (a - c) * shift))
}

/// Average of the last sweeps as power, in dBm
fn power_average(history: &VecDeque<Vec<f32>>, n: usize) -> Vec<f32> {
    let rows: Vec<&Vec<f32>> = history.iter().take(n.max(1)).collect();
    let Some(first) = rows.first() else { return Vec::new() };
    (0..first.len())
        .map(|i| {
            let mw: f64 = rows.iter().map(|r| 10f64.powf(r[i] as f64 / 10.0)).sum::<f64>() / rows.len() as f64;
            (10.0 * mw.log10()) as f32
        })
        .collect()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, connect: Option<Option<String>>, tab: Tab) -> App {
        let (requests, worker_requests) = channel();
        let (worker_events, events) = channel();
        theme(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || worker::run(worker_requests, worker_events, Box::new(move || ctx.request_repaint())));
        let ports = worker::list_ports();
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let s = Settings::load(config_dir().join("settings.ini"));
        let rbw = s.get("rbw_khz", 0.0f32);
        let atten = s.get("atten_db", -1i32);
        let stations = s
            .string("stations", "")
            .split(';')
            .filter_map(|e| {
                let mut p = e.splitn(3, '|');
                Some(Station { mhz: p.next()?.parse().ok()?, mode: mode_from(p.next()?), name: p.next()?.to_string() })
            })
            .collect();
        let markers = s
            .string("markers", "")
            .split(';')
            .filter_map(|e| {
                let (f, d) = e.split_once('|')?;
                Some(Marker { mhz: f.parse().ok()?, delta: d == "d" })
            })
            .collect();
        let macros = std::array::from_fn(|i| {
            let defaults = [("Auto", "rbw auto\nattenuate auto"), ("Info", "version\ninfo"), ("Macro 3", ""), ("Macro 4", "")];
            (s.string(&format!("macro{}_name", i + 1), defaults[i].0), s.string(&format!("macro{}", i + 1), defaults[i].1))
        });
        let memories: [Option<Trace>; 3] = std::array::from_fn(|i| {
            std::fs::read_to_string(config_dir().join(format!("M{}.csv", i + 1))).ok().and_then(|t| Trace::from_csv(&t))
        });
        let mut app = App {
            requests,
            events,
            port: ports.first().cloned(),
            ports,
            connection: None,
            connecting: false,
            status: "Not connected".into(),
            tab,
            activity: Activity::Idle,
            start_mhz: s.get("start_mhz", 87.5),
            stop_mhz: s.get("stop_mhz", 108.0),
            points: s.get("points", 450),
            rbw: (rbw > 0.0).then_some(rbw),
            atten: (atten >= 0).then_some(atten as u8),
            lna: s.get("lna", false),
            sent: None,
            running: true,
            ultra: None,
            spur: match s.string("spur", "auto").as_str() {
                "off" => Spur::Off,
                "on" => Spur::On,
                _ => Spur::Auto,
            },
            ultra_ask: None,
            rf_ask: false,
            rf_confirmed: false,
            safety_seen: s.get("safety_seen", false),
            decoder: Decoder::new(
                match s.string("decode_kind", "").as_str() {
                    "pager" => Kind::Pager,
                    "morse" => Kind::Morse,
                    "aprs" => Kind::Aprs,
                    _ => Kind::Pulses,
                },
                s.get("decode_threshold", 12.0),
            ),
            decode_mhz: s.get("decode_mhz", 433.92),
            decode_want: std::env::var("TINYSA_DEMO_ASK").is_ok_and(|v| v == "decode"),
            decode_sound: false,
            decode_log: Vec::new(),
            scan: None,
            scan_dwell: s.get("scan_dwell", 5.0),
            wav_on: false,
            weather: Vec::new(),
            own_bands: s
                .string("own_bands", "")
                .split(';')
                .filter_map(|b| {
                    let p: Vec<&str> = b.split('|').collect();
                    Some((p.first()?.parse().ok()?, p.get(1)?.parse().ok()?, p.get(2)?.to_string()))
                })
                .take(4)
                .collect(),
            own_band_name: None,
            lower: Lower::Markers,
            limit_on: s.get("limit_on", false),
            limit_dbm: s.get("limit_dbm", -40.0),
            alert_on: false,
            alert_lo: s.get("alert_lo", 433.0),
            alert_hi: s.get("alert_hi", 435.0),
            alert_dbm: s.get("alert_dbm", -70.0),
            alert_active: false,
            alert_log: Vec::new(),
            occupancy: measure::Occupancy::default(),
            occupancy_on: false,
            replay: None,
            replay_path: None,
            last_recording: None,
            wifi_marks: s.get("wifi_marks", true),
            wifi_networks: Vec::new(),
            wifi_scan: None,
            wifi_note: String::new(),
            sweep: None,
            history: VecDeque::new(),
            max_hold: Vec::new(),
            min_hold: Vec::new(),
            average: Vec::new(),
            avg_n: s.get("avg_n", 1),
            show_live: true,
            show_max: s.get("show_max", false),
            show_min: s.get("show_min", false),
            show_waterfall: s.get("show_waterfall", true),
            show_memory: [memories[0].is_some(), memories[1].is_some(), memories[2].is_some()],
            memories,
            normalize: None,
            top_dbm: s.get("top_dbm", -20.0),
            bottom_dbm: s.get("bottom_dbm", -120.0),
            markers,
            selected: None,
            track_peak: s.get("track_peak", false),
            sweep_took: Duration::ZERO,
            sweep_count: 0,
            waterfall: VecDeque::new(),
            waterfall_texture: None,
            waterfall_dirty: false,
            sweep_name: s.string("sweep_name", ""),
            recording: None,
            load_memory: None,
            generating: false,
            gen_mhz: s.get("gen_mhz", 10.0),
            gen_level: s.get("gen_level", -60.0),
            gen_rf: false,
            gen_cleanest: false,
            gen_mod: Modulation::Off,
            gen_rate: s.get("gen_rate", 1000.0),
            gen_depth: s.get("gen_depth", 50.0),
            gen_deviation: s.get("gen_deviation", 3000.0),
            gen_sent: Vec::new(),
            gen_hold: false,
            radio_mhz: s.get("radio_mhz", 98.1),
            radio_mode: mode_from(&s.string("radio_mode", "FM")),
            radio_volume: s.get("radio_volume", 2.0),
            radio_want: false,
            radio_playing: false,
            radio_note: String::new(),
            radio_sent: None,
            audio_level: 0.0,
            stations,
            station_edit: String::new(),
            screen_texture: None,
            screen_rgb: None,
            mirror_live: true,
            invert: false,
            pressed: None,
            console_input: String::new(),
            console: Vec::new(),
            console_history: Vec::new(),
            history_at: 0,
            macros,
            macro_edit: None,
            battery: None,
            battery_log: Vec::new(),
            started: Instant::now(),
            info: String::new(),
            save_dir: PathBuf::from(s.string("save_dir", &home.join("tinySA-captures").to_string_lossy())),
            screenshot_wanted: false,
            input_level: None,
            guard_note: String::new(),
            source_watts: 5.0,
            settings: s,
        };
        if let Some(target) = connect {
            app.connect(target);
        }
        app
    }

    fn store_settings(&mut self) {
        let s = &mut self.settings;
        s.set("start_mhz", self.start_mhz);
        s.set("stop_mhz", self.stop_mhz);
        s.set("points", self.points);
        s.set("rbw_khz", self.rbw.unwrap_or(0.0));
        s.set("atten_db", self.atten.map(|v| v as i32).unwrap_or(-1));
        s.set("lna", self.lna);
        s.set("spur", self.spur.arg());
        s.set("safety_seen", self.safety_seen);
        s.set("wifi_marks", self.wifi_marks);
        s.set("scan_dwell", self.scan_dwell);
        s.set("decode_mhz", self.decode_mhz);
        s.set("decode_threshold", self.decoder.threshold);
        s.set("decode_kind", match self.decoder.kind {
            Kind::Pulses => "pulses",
            Kind::Pager => "pager",
            Kind::Morse => "morse",
            Kind::Aprs => "aprs",
        });
        s.set("own_bands", self.own_bands.iter().map(|(a, b, n)| format!("{a}|{b}|{n}")).collect::<Vec<_>>().join(";"));
        s.set("limit_on", self.limit_on);
        s.set("limit_dbm", self.limit_dbm);
        s.set("alert_lo", self.alert_lo);
        s.set("alert_hi", self.alert_hi);
        s.set("alert_dbm", self.alert_dbm);
        s.set("avg_n", self.avg_n);
        s.set("show_max", self.show_max);
        s.set("show_min", self.show_min);
        s.set("show_waterfall", self.show_waterfall);
        s.set("top_dbm", self.top_dbm);
        s.set("bottom_dbm", self.bottom_dbm);
        s.set("track_peak", self.track_peak);
        s.set("sweep_name", &self.sweep_name);
        s.set("gen_mhz", self.gen_mhz);
        s.set("gen_level", self.gen_level);
        s.set("gen_rate", self.gen_rate);
        s.set("gen_depth", self.gen_depth);
        s.set("gen_deviation", self.gen_deviation);
        s.set("radio_mhz", self.radio_mhz);
        s.set("radio_mode", mode_name(self.radio_mode));
        s.set("radio_volume", self.radio_volume);
        s.set("save_dir", self.save_dir.to_string_lossy());
        s.set("stations", self.stations.iter().map(|x| format!("{}|{}|{}", x.mhz, mode_name(x.mode), x.name.replace([';', '|'], " "))).collect::<Vec<_>>().join(";"));
        s.set("markers", self.markers.iter().map(|m| format!("{}|{}", m.mhz, if m.delta { "d" } else { "n" })).collect::<Vec<_>>().join(";"));
        for (i, (name, text)) in self.macros.iter().enumerate() {
            s.set(&format!("macro{}_name", i + 1), name);
            s.set(&format!("macro{}", i + 1), text);
        }
        if let Err(e) = s.save() {
            eprintln!("could not save the settings: {e}");
        }
    }

    fn send(&self, r: Request) {
        let _ = self.requests.send(r);
    }

    fn connected(&self) -> bool {
        self.connection.is_some()
    }

    fn max_mhz(&self) -> f64 {
        match &self.connection {
            Some(c) if !c.ultra() => 960.0,
            Some(_) if self.ultra == Some(false) => tips::ULTRA_START,
            _ => tips::ULTRA_MAX,
        }
    }

    fn connect(&mut self, target: Option<String>) {
        self.status = format!("Connecting to {} ...", target.as_deref().unwrap_or("the demo device"));
        self.connecting = true;
        self.sent = None;
        self.radio_sent = None;
        self.activity = Activity::Idle;
        self.send(Request::Connect(target));
    }

    fn reset_traces(&mut self) {
        self.max_hold.clear();
        self.min_hold.clear();
        self.average.clear();
        self.history.clear();
    }

    fn take_events(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::Connected { name, version, width, height } => {
                    self.status = format!("Connected to {name}");
                    self.connection = Some(Connection { name, version, width, height });
                    self.connecting = false;
                    self.sweep = None;
                    self.waterfall.clear();
                    self.reset_traces();
                    self.generating = false;
                    self.gen_rf = false;
                    self.radio_want = false;
                    self.radio_playing = false;
                    self.send(Request::ReadInfo);
                    self.ultra = None;
                    self.rf_confirmed = false;
                    if self.connection.as_ref().is_some_and(|c| c.ultra()) {
                        self.send(Request::ReadUltra);
                    }
                    if self.connection.as_ref().is_some_and(|c| c.name == "demo device") && std::env::var_os("TINYSA_DEMO_GENERATE").is_some() {
                        self.generating = true; // to look at the generator page without clicking
                    }
                    match std::env::var("TINYSA_DEMO_ASK").as_deref() {
                        Ok("ultra") => self.ultra_ask = Some(None), // the same for the questions
                        Ok("rf") => self.rf_ask = true,
                        Ok("wifi") => self.wifi_networks = wifi::demo(),
                        Ok("measure") => self.lower = Lower::Measure,
                        Ok("monitor") => {
                            self.lower = Lower::Monitor;
                            (self.alert_on, self.occupancy_on) = (true, true);
                        }
                        _ => {}
                    }
                }
                Event::Disconnected(why) => {
                    self.connection = None;
                    self.connecting = false;
                    self.activity = Activity::Idle;
                    self.sent = None;
                    self.radio_playing = false;
                    self.radio_want = false;
                    self.generating = false;
                    self.battery = None;
                    self.status = why.unwrap_or("Not connected".into());
                    self.ports = worker::list_ports();
                }
                Event::Sweep { start, stop, dbm, took } => self.take_sweep(start, stop, dbm, took),
                Event::Screen { width, height, rgb } => {
                    self.screen_rgb = Some((width, height, rgb));
                    self.show_screen(ctx);
                }
                Event::Reply { command, text } => {
                    self.console.push((command, text));
                    if self.console.len() > 300 {
                        self.console.remove(0);
                    }
                }
                Event::Error(text) => {
                    self.running = false;
                    self.status = format!("The tinySA refused the sweep: {text}");
                }
                Event::Notice(text) => self.status = text,
                Event::Battery(v) => {
                    self.battery = Some(v);
                    self.battery_log.push([self.started.elapsed().as_secs_f64() / 60.0, v as f64]);
                }
                Event::DeviceRange(a, b) => {
                    self.start_mhz = a as f64 / 1e6;
                    self.stop_mhz = b as f64 / 1e6;
                    self.status = "Took the sweep range from the tinySA".into();
                }
                Event::Info(text) => self.info = text,
                Event::Samples(samples) => {
                    if self.tab == Tab::Decode {
                        for line in self.decoder.feed(&samples) {
                            self.status = line.clone();
                            self.decode_log.push((timestamp(), line));
                        }
                    }
                }
                Event::WeatherAlert(text, header) => {
                    self.status = format!("WEATHER RADIO: {text}");
                    self.weather.push((timestamp(), text, header));
                }
                Event::Ultra(state) => {
                    if self.ultra.is_some() && state != self.ultra {
                        self.status = match state {
                            Some(true) => "Ultra mode is enabled and saved on the tinySA".into(),
                            Some(false) => "Ultra mode is disabled and saved on the tinySA: sweeps stop at 800 MHz".into(),
                            None => self.status.clone(),
                        };
                    }
                    self.ultra = state;
                }
                Event::Radio(on, why) => {
                    self.radio_playing = on;
                    if on {
                        // the tinySA's slow average starts afresh with every stream
                        self.decoder = Decoder::new(self.decoder.kind, self.decoder.threshold);
                    }
                    if !on {
                        self.decode_want = false;
                        self.scan = None;
                        if self.wav_on {
                            self.wav_on = false;
                            self.send(Request::RecordAudio(None));
                        }
                        self.radio_want = false;
                        self.activity = Activity::Idle;
                        self.audio_level = 0.0;
                    }
                    self.radio_note = why;
                }
                Event::AudioLevel(v) => self.audio_level = v,
            }
        }
    }

    fn take_sweep(&mut self, start: u64, stop: u64, dbm: Vec<f32>, took: Duration) {
        self.sweep_took = took;
        self.sweep_count += 1;
        self.replay = None; // live again
        let same = self.sweep.as_ref().is_some_and(|s| s.start == start && s.stop == stop && s.dbm.len() == dbm.len());
        if !same {
            self.reset_traces();
            self.waterfall.clear();
            self.normalize = None;
        }
        if self.max_hold.len() != dbm.len() {
            self.max_hold = dbm.clone();
            self.min_hold = dbm.clone();
        } else {
            for i in 0..dbm.len() {
                self.max_hold[i] = self.max_hold[i].max(dbm[i]);
                self.min_hold[i] = self.min_hold[i].min(dbm[i]);
            }
        }
        self.guard(start, stop, &dbm);
        self.watch(start, stop, &dbm);
        self.history.push_front(dbm.clone());
        self.history.truncate(64);
        self.average = power_average(&self.history, self.avg_n);
        self.waterfall.push_front(dbm.clone());
        self.waterfall.truncate(WATERFALL_ROWS);
        self.waterfall_dirty = true;
        let trace = Trace { start, stop, dbm };
        if let Some((dir, n)) = &mut self.recording {
            *n += 1;
            let path = dir.join(format!("sweep_{n:05}.csv"));
            if let Err(e) = std::fs::write(&path, trace.csv(&self.sweep_name)) {
                self.status = format!("Recording stopped: {e}");
                self.recording = None;
            }
        }
        self.sweep = Some(trace);
    }

    /// The watch on a range: tells when something rises above the level, once for every time it
    /// does, and counts how often each frequency is busy.
    fn watch(&mut self, start: u64, stop: u64, dbm: &[f32]) {
        if self.occupancy_on {
            self.occupancy.add(dbm, self.alert_dbm as f32);
        }
        if !self.alert_on || dbm.is_empty() {
            self.alert_active = false;
            return;
        }
        let mhz = |i: usize| (start as f64 + (stop - start) as f64 / dbm.len() as f64 * i as f64) / 1e6;
        let top = (0..dbm.len()).filter(|&i| mhz(i) >= self.alert_lo && mhz(i) <= self.alert_hi).max_by(|&a, &b| dbm[a].total_cmp(&dbm[b]));
        let Some(i) = top.filter(|&i| dbm[i] as f64 > self.alert_dbm) else {
            self.alert_active = false;
            return;
        };
        if !self.alert_active {
            self.alert_active = true;
            let line = format!("{},{:.4},{:.1}", timestamp(), mhz(i), dbm[i]);
            self.status = format!("ALERT: {:.4} MHz at {:.1} dBm", mhz(i), dbm[i]);
            let path = self.save_dir.join("alerts.csv");
            let new = !path.exists();
            let written = std::fs::create_dir_all(&self.save_dir).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(&path)).and_then(|mut f| {
                use std::io::Write;
                if new {
                    writeln!(f, "time_utc,mhz,dbm")?;
                }
                writeln!(f, "{line}")
            });
            if let Err(e) = written {
                self.status = format!("{} (not written to alerts.csv: {e})", self.status);
            }
            self.alert_log.push(line);
            if self.alert_log.len() > 200 {
                self.alert_log.remove(0);
            }
            eprint!("\x07"); // the terminal's bell, where there is one
        }
    }

    /// Shows sweep `i` of the recording being replayed, with the ones before it in the waterfall
    fn replay_show(&mut self, i: usize) {
        let Some((traces, at)) = &mut self.replay else { return };
        let i = i.min(traces.len().saturating_sub(1));
        *at = i;
        let t = traces[i].clone();
        self.waterfall = traces[i.saturating_sub(WATERFALL_ROWS - 1)..=i].iter().rev().filter(|x| x.dbm.len() == t.dbm.len()).map(|x| x.dbm.clone()).collect();
        self.waterfall_dirty = true;
        self.max_hold.clear();
        self.min_hold.clear();
        self.history.clear();
        self.average.clear();
        (self.start_mhz, self.stop_mhz) = (t.start as f64 / 1e6, t.stop as f64 / 1e6);
        self.sweep = Some(t);
    }

    fn replay_load(&mut self, dir: &str) {
        let mut files: Vec<PathBuf> = match std::fs::read_dir(dir.trim()) {
            Ok(d) => d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "csv")).collect(),
            Err(e) => {
                self.status = format!("Could not open {dir}: {e}");
                return;
            }
        };
        files.sort();
        let traces: Vec<Trace> = files.iter().filter_map(|p| std::fs::read_to_string(p).ok().and_then(|t| Trace::from_csv(&t))).collect();
        if traces.is_empty() {
            self.status = format!("No sweeps in {dir}");
            return;
        }
        self.status = format!("Replaying {} sweeps from {}", traces.len(), dir.trim());
        self.running = false;
        self.replay = Some((traces, 0));
        self.replay_show(0);
    }

    /// Looks at the level a sweep found. Too much: whatever makes the tinySA more sensitive is
    /// taken back at once (LNA off, internal attenuator to its most). That eases the load on the
    /// mixer; it does not protect the input itself, so the warning stays until the level is down.
    fn guard(&mut self, start: u64, stop: u64, dbm: &[f32]) {
        let Some((mhz, level)) = safety::strongest(start, stop, dbm) else { return };
        let verdict = safety::verdict(level);
        self.input_level = Some((mhz, level, verdict));
        match verdict {
            Verdict::TooMuch => {
                let mut did = Vec::new();
                if self.lna {
                    self.lna = false;
                    did.push("switched the LNA off");
                }
                if self.atten != Some(31) {
                    self.atten = Some(31);
                    did.push("set the internal attenuator to 31 dB");
                }
                if !did.is_empty() {
                    self.guard_note = format!("The program {}.", did.join(" and "));
                }
            }
            Verdict::High => {}
            Verdict::Fine => self.guard_note.clear(),
        }
    }


    /// The warning over the spectrum when the input is strong. It floats on the graph, so nothing
    /// moves when it comes and goes.
    fn level_warning(&self, ctx: &egui::Context, graph: egui::Rect) {
        let Some((mhz, level, verdict)) = self.input_level else { return };
        let (colour, text) = match verdict {
            Verdict::Fine => return,
            Verdict::High => (
                TIP,
                format!(
                    "{level:.0} dBm at {mhz:.3} MHz is above the tinySA's best range (below {:.0} dBm). No harm, but it can show \
                     signals of its own making. Add external attenuation{}.",
                    safety::BEST,
                    if self.lna { " and switch the LNA off" } else { "" }
                ),
            ),
            Verdict::TooMuch => (
                Color32::from_rgb(255, 100, 80),
                format!(
                    "TOO MUCH SIGNAL: {level:.0} dBm at {mhz:.3} MHz. The tinySA should get no more than {:.0} dBm, and +6 dBm can \
                     damage it. Disconnect the source or add at least {:.0} dB of external attenuation now. {}",
                    safety::MOST,
                    (level - safety::BEST).ceil(),
                    self.guard_note
                ),
            ),
        };
        egui::Area::new(egui::Id::new("level warning")).order(egui::Order::Foreground).fixed_pos(graph.left_top() + egui::vec2(58.0, 10.0)).show(ctx, |ui| {
            ui.set_max_width((graph.width() - 200.0).max(240.0));
            egui::Frame::none().fill(Color32::from_rgb(30, 18, 18)).stroke(egui::Stroke::new(1.5_f32, colour)).inner_margin(8.0).rounding(6.0).show(ui, |ui| {
                ui.label(RichText::new(text).color(colour).strong());
            });
        });
    }

    /// The rules of the tinySA wiki's Safe Operation page, with the attenuation worked out for a source
    fn safe_operation(&mut self, ui: &mut egui::Ui) {
        card(ui, "Safe operation", |ui| {
            ui.horizontal(|ui| {
                ui.label("A source of");
                ui.add_sized([70.0, 24.0], egui::DragValue::new(&mut self.source_watts).speed(0.1).range(0.001..=2000.0).suffix(" W").max_decimals(3));
                ui.label("needs");
            });
            let db = safety::attenuation_for(self.source_watts);
            ui.label(RichText::new(format!("{db} dB of external attenuation")).strong().color(TIP));
            ui.label(note(
                "The attenuator must stand the power. Never connect a transmitter directly.\n\
                 More than 5 V DC on the line: a DC blocker, then at least 3 dB of attenuation.\n\
                 Static: no telescopic or long wire antenna straight on the input.\n\
                 The program cannot see or stop any of this before it reaches the tinySA.",
            ));
        });
    }

    fn show_screen(&mut self, ctx: &egui::Context) {
        let Some((width, height, rgb)) = &self.screen_rgb else { return };
        let shown: Vec<u8> = if self.invert { rgb.iter().map(|v| 255 - v).collect() } else { rgb.clone() };
        let image = egui::ColorImage::from_rgb([*width, *height], &shown);
        match &mut self.screen_texture {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            None => self.screen_texture = Some(ctx.load_texture("screen", image, egui::TextureOptions::NEAREST)),
        }
    }

    /// Tells the worker what the window needs now: new settings, and whether to sweep, mirror or play.
    fn sync(&mut self) {
        let Some(c) = &self.connection else { return };
        let settings = ScanSettings {
            start: (self.start_mhz * 1e6).round() as u64,
            stop: (self.stop_mhz * 1e6).round() as u64,
            points: self.points,
            rbw_khz: self.rbw,
            atten_db: self.atten,
            lna: c.ultra().then_some(self.lna),
            spur: c.ultra().then_some(self.spur),
        };
        if self.sent.as_ref() != Some(&settings) {
            self.send(Request::Settings(settings.clone()));
            self.sent = Some(settings);
        }
        if let Some((i, since)) = self.scan {
            if self.tab != Tab::Radio || self.stations.len() < 2 {
                self.scan = None;
            } else if i == usize::MAX || since.elapsed().as_secs_f64() >= self.scan_dwell {
                let next = if i == usize::MAX { 0 } else { (i + 1) % self.stations.len() };
                let st = &self.stations[next];
                (self.radio_mhz, self.radio_mode) = (st.mhz, st.mode);
                self.radio_note = format!("Scan: {} ({} of {})", st.name, next + 1, self.stations.len());
                self.radio_want = true;
                self.scan = Some((next, Instant::now()));
            }
        }
        let decoding = self.tab == Tab::Decode;
        let radio = if decoding {
            RadioSettings { freq: (self.decode_mhz * 1e6).round() as u64, mode: RadioMode::Nfm, tune: Some(self.decoder.kind.tuning()) }
        } else {
            RadioSettings { freq: (self.radio_mhz * 1e6).round() as u64, mode: self.radio_mode, tune: None }
        };
        let volume = if decoding && !self.decode_sound { 0.0 } else { self.radio_volume };
        if self.radio_sent.map(|r| r.1) != Some(volume) {
            self.send(Request::Volume(volume));
        }
        if self.radio_sent.map(|r| r.0) != Some(radio) {
            self.send(Request::Radio(radio));
        }
        self.radio_sent = Some((radio, volume));
        if self.tab != Tab::Radio {
            self.radio_want = false;
        }
        if !decoding {
            self.decode_want = false;
        }
        let want = match self.tab {
            _ if self.generating => Activity::Idle,
            Tab::Spectrum if self.running => Activity::Sweep,
            Tab::Screen if self.mirror_live => Activity::Mirror,
            Tab::Radio if self.radio_want => Activity::Radio,
            Tab::Decode if self.decode_want => Activity::Radio,
            _ => Activity::Idle,
        };
        if want != self.activity {
            self.send(Request::Activity(want));
            self.activity = want;
        }
        self.generator_sync();
    }

    fn save(&mut self, name: &str, write: impl FnOnce(&Path) -> Result<(), String>) {
        let path = self.save_dir.join(name);
        let result = std::fs::create_dir_all(&self.save_dir).map_err(|e| e.to_string()).and_then(|_| write(&path));
        self.status = match result {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save {}: {e}", path.display()),
        };
    }

    fn save_csv(&mut self) {
        let Some(s) = &self.sweep else { return };
        let mut text = String::new();
        if !self.sweep_name.is_empty() {
            text += &format!("# {}\n", self.sweep_name);
        }
        text += "frequency_hz,dbm,max_hold_dbm,min_hold_dbm,average_dbm\n";
        for i in 0..s.dbm.len() {
            let f = (s.mhz(i) * 1e6).round() as u64;
            text += &format!("{f},{:.2},{:.2},{:.2},{:.2}\n", s.dbm[i], self.max_hold[i], self.min_hold[i], self.average[i]);
        }
        self.save(&format!("sweep_{}.csv", timestamp()), |p| std::fs::write(p, text).map_err(|e| e.to_string()));
    }

    fn save_screen(&mut self) {
        let Some((w, h, rgb)) = self.screen_rgb.clone() else { return };
        let rgb: Vec<u8> = if self.invert { rgb.iter().map(|v| 255 - v).collect() } else { rgb };
        self.save(&format!("screen_{}.png", timestamp()), |p| {
            image::save_buffer(p, &rgb, w as u32, h as u32, image::ColorType::Rgb8).map_err(|e| e.to_string())
        });
    }

    fn store_memory(&mut self, i: usize, trace: Option<Trace>) {
        let path = config_dir().join(format!("M{}.csv", i + 1));
        let result = match &trace {
            Some(t) => std::fs::create_dir_all(config_dir()).and_then(|_| std::fs::write(&path, t.csv(""))),
            None => std::fs::remove_file(&path).or(Ok(())),
        };
        if let Err(e) = result {
            self.status = format!("Could not keep M{}: {e}", i + 1);
        }
        self.show_memory[i] = trace.is_some();
        self.memories[i] = trace;
    }


    fn tips(ui: &mut egui::Ui, tips: &[String]) {
        if tips.is_empty() {
            return;
        }
        card(ui, "Filter advice", |ui| {
            for (i, t) in tips.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.label(RichText::new(t).small().color(TIP));
            }
        });
    }


    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("tinySA").size(19.0).strong().color(ACCENT));
            ui.label(RichText::new("companion").size(19.0).color(DIM));
            ui.add_space(16.0);
            for (tab, name) in [
                (Tab::Spectrum, "Spectrum"),
                (Tab::Generator, "Generator"),
                (Tab::Radio, "Radio"),
                (Tab::Decode, "Decode"),
                (Tab::Screen, "Remote screen"),
                (Tab::Console, "Console"),
                (Tab::Device, "Device"),
            ] {
                let on = self.tab == tab;
                let text = RichText::new(name).size(14.0).color(if on { Color32::WHITE } else { TEXT });
                let button = egui::Button::new(text).fill(if on { ACCENT_DARK } else { Color32::TRANSPARENT }).rounding(14.0).min_size(egui::vec2(0.0, 28.0));
                if ui.add(button).clicked() {
                    self.tab = tab;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some((version, name)) = self.connection.as_ref().map(|c| (c.version.clone(), c.name.clone())) {
                    if ui.button("Disconnect").clicked() {
                        if self.generating {
                            self.generator_leave();
                        }
                        self.send(Request::Disconnect);
                    }
                    chip(ui, &version, ACCENT);
                    ui.label(note(&name));
                } else {
                    ui.add_enabled_ui(!self.connecting, |ui| {
                        if ui.button("Demo device").on_hover_text("A simulated tinySA, to try the program without one").clicked() {
                            self.connect(None);
                        }
                        let connect = egui::Button::new(RichText::new("Connect").strong().color(Color32::WHITE)).fill(ACCENT_DARK);
                        if ui.add_enabled(self.port.is_some(), connect).clicked() {
                            self.connect(self.port.clone());
                        }
                    });
                    if ui.button("Refresh").clicked() {
                        self.ports = worker::list_ports();
                        if self.port.as_ref().is_none_or(|p| !self.ports.contains(p)) {
                            self.port = self.ports.first().cloned();
                        }
                    }
                    egui::ComboBox::from_id_salt("port")
                        .width(250.0)
                        .selected_text(self.port.clone().unwrap_or("no serial port found".into()))
                        .show_ui(ui, |ui| {
                            for p in self.ports.clone() {
                                ui.selectable_value(&mut self.port, Some(p.clone()), p);
                            }
                        });
                }
            });
        });
    }


    /// The left panel of the Spectrum page. Nothing in it grows or shrinks while measuring, so
    /// the controls stay where they are.
    fn controls(&mut self, ui: &mut egui::Ui) {
        let max_mhz = self.max_mhz();
        card(ui, "Sweep", |ui| {
            let (mut centre, mut span) = ((self.start_mhz + self.stop_mhz) / 2.0, self.stop_mhz - self.start_mhz);
            let speed = (span / 200.0).max(0.001);
            let field = |ui: &mut egui::Ui, v: &mut f64, low: f64| {
                ui.add_sized([82.0, 24.0], egui::DragValue::new(v).speed(speed).range(low..=max_mhz).max_decimals(4))
            };
            egui::Grid::new("freq").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label("Start");
                field(ui, &mut self.start_mhz, 0.0);
                ui.label("Stop");
                field(ui, &mut self.stop_mhz, 0.0);
                ui.end_row();
                ui.label("Centre");
                let c = field(ui, &mut centre, 0.0);
                ui.label("Span");
                let d = field(ui, &mut span, 0.001);
                ui.end_row();
                if c.changed() || d.changed() {
                    self.start_mhz = centre - span / 2.0;
                    self.stop_mhz = centre + span / 2.0;
                }
            });
            ui.label(note("In MHz. Scroll over the graph to zoom, drag it to move."));
            ui.horizontal(|ui| {
                ui.label("Points");
                egui::ComboBox::from_id_salt("points").width(64.0).selected_text(self.points.to_string()).show_ui(ui, |ui| {
                    for &p in POINTS {
                        ui.selectable_value(&mut self.points, p, p.to_string());
                    }
                });
                ui.menu_button("Bands", |ui| {
                    for &(name, a, b) in PRESETS {
                        if b > max_mhz && self.ultra != Some(false) {
                            continue; // not for this tinySA
                        }
                        if ui.button(name).clicked() {
                            if b > max_mhz {
                                self.ultra_ask = Some(Some((a, b)));
                            } else {
                                (self.start_mhz, self.stop_mhz) = (a, b);
                            }
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    ui.label(note("Your own (also for the tinySA's Band Scan)"));
                    let mut remove = None;
                    for (i, (a, b, name)) in self.own_bands.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button(format!("{name}  {a} - {b}")).clicked() {
                                (self.start_mhz, self.stop_mhz) = (*a, *b);
                                ui.close_menu();
                            }
                            if ui.small_button("x").on_hover_text("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        self.own_bands.remove(i);
                    }
                    ui.separator();
                    if ui.add_enabled(self.own_bands.len() < 4, egui::Button::new("Keep this range as a band ...")).clicked() {
                        self.own_band_name = Some(String::new());
                        ui.close_menu();
                    }
                    if ui.add_enabled(self.connected(), egui::Button::new("Send them to the tinySA"))
                        .on_hover_text("Up to 4 bands of your own for the Band Scan screen of the task-screen firmware, kept on its SD card")
                        .clicked()
                    {
                        self.send(Request::PushStations(band_commands(&self.own_bands)));
                        ui.close_menu();
                    }
                });
                if ui.add_enabled(self.connected(), egui::Button::new("From tinySA")).on_hover_text("Use the sweep range set on the tinySA itself").clicked() {
                    self.send(Request::ReadRange);
                }
            });
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                let (text, fill) = if self.running { ("Stop", ACCENT_DARK) } else { ("Run", GREEN) };
                if ui.add_sized([w, 30.0], big_button(text, 14.0, fill, egui::Vec2::ZERO)).clicked() {
                    self.running = !self.running;
                }
                let once = egui::Button::new("Once").min_size(egui::vec2(w, 30.0));
                if ui.add_enabled(!self.running && self.connected() && !self.generating, once).clicked() {
                    self.sync();
                    self.send(Request::SingleSweep);
                }
            });
        });
        self.clamp_range(max_mhz);

        card(ui, "Receiver", |ui| {
            egui::Grid::new("receiver").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("RBW");
                let text = self.rbw.map(|v| format!("{v} kHz")).unwrap_or("auto".into());
                egui::ComboBox::from_id_salt("rbw").width(150.0).selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.rbw, None, "auto");
                    for &v in RBW_KHZ {
                        ui.selectable_value(&mut self.rbw, Some(v), format!("{v} kHz"));
                    }
                });
                ui.end_row();
                ui.label("Attenuation");
                let text = self.atten.map(|v| format!("{v} dB")).unwrap_or("auto".into());
                egui::ComboBox::from_id_salt("att").width(150.0).selected_text(text).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.atten, None, "auto");
                    for v in [0u8, 5, 10, 15, 20, 25, 31] {
                        ui.selectable_value(&mut self.atten, Some(v), format!("{v} dB"));
                    }
                });
                ui.end_row();
            });
            if self.connection.as_ref().is_none_or(|c| c.ultra()) {
                ui.checkbox(&mut self.lna, "LNA (low noise amplifier)")
                    .on_hover_text("For weak signals only: the internal attenuator is off while it is on. The program switches it off when a sweep finds more than 0 dBm.");
            }
        });

        if self.connection.as_ref().is_none_or(|c| c.ultra()) {
            self.ultra_card(ui);
        }

        if wifi::in_band(self.start_mhz, self.stop_mhz) {
            self.wifi_card(ui);
        }

        card(ui, "Trace", |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.show_live, "Live");
                ui.checkbox(&mut self.show_max, "Max hold");
                ui.checkbox(&mut self.show_min, "Min hold");
            });
            ui.horizontal(|ui| {
                ui.label("Average");
                egui::ComboBox::from_id_salt("avg").width(56.0).selected_text(if self.avg_n == 1 { "off".to_string() } else { self.avg_n.to_string() }).show_ui(ui, |ui| {
                    for &n in AVERAGES {
                        ui.selectable_value(&mut self.avg_n, n, if n == 1 { "off".to_string() } else { n.to_string() });
                    }
                });
                if ui.button("Restart").on_hover_text("Start the average and the max and min hold again").clicked() {
                    self.reset_traces();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Memory");
                for i in 0..3 {
                    let label = format!("M{}", i + 1);
                    let has = self.memories[i].is_some();
                    let on = has && self.show_memory[i];
                    let colour = if has { MEMORY_COLOURS[i] } else { DIM };
                    ui.menu_button(RichText::new(if on { format!("{label} on") } else { label }).color(colour), |ui| {
                        if ui.add_enabled(has, egui::Button::new(if on { "Hide" } else { "Show" })).clicked() {
                            self.show_memory[i] = !self.show_memory[i];
                            ui.close_menu();
                        }
                        if ui.add_enabled(self.sweep.is_some(), egui::Button::new("Store live trace")).clicked() {
                            self.store_memory(i, self.sweep.clone());
                            ui.close_menu();
                        }
                        if ui.button("Load CSV ...").clicked() {
                            self.load_memory = Some((i, self.save_dir.to_string_lossy().to_string() + "/"));
                            ui.close_menu();
                        }
                        if ui.add_enabled(has, egui::Button::new("Save CSV")).clicked() {
                            if let Some(t) = self.memories[i].clone() {
                                let text = t.csv(&self.sweep_name);
                                self.save(&format!("M{}_{}.csv", i + 1, timestamp()), |p| std::fs::write(p, text).map_err(|e| e.to_string()));
                            }
                            ui.close_menu();
                        }
                        if ui.add_enabled(has, egui::Button::new("Clear")).clicked() {
                            self.store_memory(i, None);
                            ui.close_menu();
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                let mut normalized = self.normalize.is_some();
                if ui.checkbox(&mut normalized, "Normalize").on_hover_text("Show levels relative to the trace as it is now, in dB").changed() {
                    if normalized {
                        self.normalize = self.sweep.as_ref().map(|s| s.dbm.clone());
                        (self.top_dbm, self.bottom_dbm) = (20.0, -80.0);
                    } else {
                        self.normalize = None;
                        (self.top_dbm, self.bottom_dbm) = (-20.0, -120.0);
                    }
                    self.waterfall_dirty = true;
                }
                ui.checkbox(&mut self.show_waterfall, "Waterfall");
            });
            ui.horizontal(|ui| {
                ui.label("Scale");
                ui.add_sized([58.0, 24.0], egui::DragValue::new(&mut self.top_dbm).speed(1.0).range(-150.0..=40.0)).on_hover_text("Top of the graph, dBm");
                ui.label("to");
                ui.add_sized([58.0, 24.0], egui::DragValue::new(&mut self.bottom_dbm).speed(1.0).range(-180.0..=20.0)).on_hover_text("Bottom of the graph, dBm");
                if ui.button("Auto").clicked() {
                    if let Some(s) = &self.sweep {
                        let shown: Vec<f32> = match &self.normalize {
                            Some(r) if r.len() == s.dbm.len() => s.dbm.iter().zip(r).map(|(a, b)| a - b).collect(),
                            _ => s.dbm.clone(),
                        };
                        let hi = shown.iter().cloned().fold(f32::MIN, f32::max) as f64;
                        let lo = shown.iter().cloned().fold(f32::MAX, f32::min) as f64;
                        self.top_dbm = ((hi + 10.0) / 10.0).ceil() * 10.0;
                        self.bottom_dbm = ((lo - 5.0) / 10.0).floor() * 10.0;
                        self.waterfall_dirty = true;
                    }
                }
            });
            if self.bottom_dbm > self.top_dbm - 10.0 {
                self.bottom_dbm = self.top_dbm - 10.0;
            }
        });

        card(ui, "Save", |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.sweep_name).desired_width(f32::INFINITY).hint_text("written into the files"));
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(self.sweep.is_some(), egui::Button::new("Sweep as CSV")).clicked() {
                    self.save_csv();
                }
                if ui.button("Picture").on_hover_text("Save the window as a PNG picture").clicked() {
                    self.screenshot_wanted = true;
                }
                let recording = self.recording.is_some();
                let record = egui::Button::new(RichText::new(if recording { "Recording" } else { "Record" }).color(Color32::WHITE)).fill(if recording { RED } else { Color32::from_rgb(42, 52, 68) });
                if ui.add(record).on_hover_text("Save every sweep as a CSV file in a new folder").clicked() {
                    if recording {
                        let (dir, n) = self.recording.take().unwrap();
                        self.last_recording = Some(dir.clone());
                        self.status = format!("Recorded {n} sweeps in {}", dir.display());
                    } else {
                        let dir = self.save_dir.join(format!("record_{}", timestamp()));
                        match std::fs::create_dir_all(&dir) {
                            Ok(()) => self.recording = Some((dir, 0)),
                            Err(e) => self.status = format!("Could not record: {e}"),
                        }
                    }
                }
            });
        });

        self.safe_operation(ui);
        Self::tips(ui, &tips::spectrum(self.start_mhz, self.stop_mhz, self.lna));
    }

    /// Wi-Fi channels on the graph and the networks the computer's own Wi-Fi card hears
    fn wifi_card(&mut self, ui: &mut egui::Ui) {
        if let Some(result) = self.wifi_scan.as_ref().and_then(|r| r.try_recv().ok()) {
            self.wifi_scan = None;
            match result {
                Ok(n) => {
                    let hidden = n.iter().filter(|x| x.name.is_none()).count();
                    self.wifi_note = match (n.len(), hidden) {
                        (0, _) => "No network found. Is this computer's Wi-Fi on?".into(),
                        (_, 0) => String::new(),
                        _ if cfg!(target_os = "macos") => format!("{hidden} without a name: macOS gives names only to programs with Location permission, which this one cannot ask for."),
                        _ => format!("{hidden} hide their name."),
                    };
                    self.wifi_networks = n;
                }
                Err(e) => self.wifi_note = format!("Could not ask this computer for networks: {e}"),
            }
        }
        card(ui, "Wi-Fi", |ui| {
            ui.checkbox(&mut self.wifi_marks, "Channel marks on the graph");
            ui.horizontal(|ui| {
                let busy = self.wifi_scan.is_some();
                if ui.add_enabled(!busy, egui::Button::new(if busy { "Looking ..." } else { "Find networks" })).on_hover_text("Asks this computer's own Wi-Fi card. Takes a few seconds.").clicked() {
                    if self.connection.as_ref().is_some_and(|c| c.name == "demo device") {
                        self.wifi_networks = wifi::demo();
                    } else {
                        let (tx, rx) = channel();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(wifi::scan());
                            ctx.request_repaint();
                        });
                        self.wifi_scan = Some(rx);
                    }
                }
                if !self.wifi_networks.is_empty() && ui.button("Clear").clicked() {
                    self.wifi_networks.clear();
                    self.wifi_note.clear();
                }
            });
            let mut shown = 0;
            for n in &self.wifi_networks {
                let Some((a, b)) = n.span_mhz() else { continue };
                if b < self.start_mhz || a > self.stop_mhz {
                    continue;
                }
                shown += 1;
                let signal = n.signal.map(|s| format!(", {s} dBm at the computer")).unwrap_or_default();
                ui.label(RichText::new(format!("ch {}  {}  {} MHz wide{signal}", n.channel, n.label(), n.width_mhz)).small().color(if n.name.is_some() { TEXT } else { DIM }));
            }
            if shown < self.wifi_networks.len() {
                ui.label(note(&format!("{} more outside this sweep.", self.wifi_networks.len() - shown)));
            }
            if !self.wifi_note.is_empty() {
                ui.label(RichText::new(&self.wifi_note).small().color(TIP));
            }
            ui.label(note(
                "The tinySA cannot read network names: it measures power, not data. Names and channels come from this computer's \
                 Wi-Fi card, the levels on the graph from the tinySA.",
            ));
            ui.label(RichText::new("- Wi-Fi comes in short bursts 20 MHz wide or more: use Max hold, and spur removal off with a Wi-Fi antenna on the input, or an idle network shows nothing.").small().color(TIP));
        });
    }

    /// Ultra mode: the tinySA Ultra above 800 MHz, with what that costs
    fn ultra_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "Ultra mode (above 800 MHz)", |ui| {
            ui.horizontal(|ui| {
                match self.ultra {
                    Some(true) => chip(ui, "Enabled", GREEN),
                    Some(false) => chip(ui, "Disabled", RED),
                    None => chip(ui, "State unknown", TIP),
                }
                if self.ultra != Some(true) && ui.add_enabled(self.connected(), egui::Button::new("Enable ...")).clicked() {
                    self.ultra_ask = Some(None);
                }
                if self.ultra != Some(false)
                    && ui.add_enabled(self.connected(), egui::Button::new("Disable")).on_hover_text("Sweeps then stop at 800 MHz. Nothing below 800 MHz gets better by it.").clicked()
                {
                    self.send(Request::SetUltra(false));
                }
            });
            match self.ultra {
                Some(false) => {
                    ui.label(note("Sweeps stop at 800 MHz until Ultra mode is enabled. Enabling shows what it costs first."));
                    return;
                }
                None if self.connected() => {
                    ui.label(note("This firmware does not say whether Ultra mode is enabled. If sweeps above 800 MHz show noise only, enable it."));
                }
                _ => {}
            }
            ui.horizontal(|ui| {
                ui.label("Spur removal");
                egui::ComboBox::from_id_salt("spur").width(120.0).selected_text(self.spur.arg()).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.spur, Spur::Auto, "auto").on_hover_text("On above 800 MHz, off below: the normal choice");
                    ui.selectable_value(&mut self.spur, Spur::Off, "off").on_hover_text("Fast and catches bursts. Only with a band-pass filter or a band antenna on the input");
                    ui.selectable_value(&mut self.spur, Spur::On, "on").on_hover_text("Also below 800 MHz: slower, removes the tinySA's own spurs there");
                });
            });
            let tips = tips::ultra(self.start_mhz, self.stop_mhz, self.spur != Spur::Off);
            if tips.is_empty() {
                ui.label(note("This sweep stays below 800 MHz: the input filter is in and Ultra mode changes nothing."));
                if self.spur == Spur::On {
                    ui.label(RichText::new("Spur removal is on: sweeps take about twice as long.").small().color(TIP));
                }
            }
            for t in tips {
                ui.label(RichText::new(format!("- {t}")).small().color(TIP));
            }
        });
    }

    /// The panel under the graph: the marker table and the strongest signals. Its height is fixed.
    fn markers_panel(&mut self, ui: &mut egui::Ui) {
        let peak = self.sweep.as_ref().and_then(|s| find_peaks(&s.dbm, 1).first().map(|&i| s.mhz(i)));
        let lower = self.lower;
        ui.horizontal(|ui| {
            for (l, name) in [(Lower::Markers, "Markers"), (Lower::Measure, "Measure"), (Lower::Monitor, "Monitor")] {
                ui.selectable_value(&mut self.lower, l, RichText::new(name).strong());
            }
            ui.add_space(10.0);
            if lower != Lower::Markers {
                return;
            }
            if ui.add_enabled(peak.is_some(), egui::Button::new("Add")).on_hover_text("A marker on the strongest signal").clicked() {
                self.add_marker(peak.unwrap());
            }
            let sel = self.selected.filter(|&i| i < self.markers.len());
            if ui.add_enabled(peak.is_some() && sel.is_some(), egui::Button::new("To peak")).clicked() {
                self.markers[sel.unwrap()].mhz = peak.unwrap();
            }
            if ui.add_enabled(sel.is_some_and(|i| i > 0), egui::Button::new("Delta")).on_hover_text("Show the selected marker relative to marker 1").clicked() {
                let m = &mut self.markers[sel.unwrap()];
                m.delta = !m.delta;
            }
            if ui.add_enabled(sel.is_some(), egui::Button::new("Delete")).clicked() {
                self.markers.remove(sel.unwrap());
                self.selected = None;
            }
            if ui.add_enabled(!self.markers.is_empty(), egui::Button::new("Clear all")).clicked() {
                self.markers.clear();
                self.selected = None;
            }
            ui.add_space(6.0);
            ui.checkbox(&mut self.track_peak, "Follow the strongest signal");
        });
        ui.separator();
        match lower {
            Lower::Markers => {}
            Lower::Measure => return self.measure_panel(ui),
            Lower::Monitor => return self.monitor_panel(ui),
        }
        let Some(s) = &self.sweep else {
            ui.label(note("No sweep yet."));
            return;
        };
        let mut listen = None;
        let mut select = None;
        let height = ui.available_height();
        let side = 400.0;
        let table = (ui.available_width() - side - 24.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(table, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("marker table").auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("marker table").num_columns(6).striped(true).min_col_width(52.0).spacing([14.0, 3.0]).show(ui, |ui| {
                        for h in ["", "Frequency", "Level", "From marker 1", "", ""] {
                            ui.label(note(h));
                        }
                        ui.end_row();
                        let first = self.markers.first().map(|m| (m.mhz, s.dbm[s.index(m.mhz)]));
                        for (n, m) in self.markers.iter().enumerate() {
                            let v = s.dbm[s.index(m.mhz)];
                            let colour = MARKER_COLOURS[n % 4];
                            if ui.selectable_label(self.selected == Some(n), RichText::new(format!("M{}", n + 1)).strong().color(colour)).clicked() {
                                select = Some(n);
                            }
                            ui.label(RichText::new(format!("{:.4} MHz", m.mhz)).monospace());
                            ui.label(RichText::new(format!("{v:.1} dBm")).monospace());
                            match (m.delta && n > 0, first) {
                                (true, Some((f1, v1))) => {
                                    ui.label(RichText::new(format!("{:+.4} MHz", m.mhz - f1)).monospace().color(colour));
                                    ui.label(RichText::new(format!("{:+.1} dB", v - v1)).monospace().color(colour));
                                }
                                _ => {
                                    ui.label("");
                                    ui.label("");
                                }
                            }
                            match Self::listen_button(ui, m.mhz) {
                                Some(l) => listen = Some(l),
                                None => {}
                            }
                            ui.end_row();
                        }
                        if self.track_peak {
                            if let Some((i, v)) = interpolated_peak(&s.dbm) {
                                let f = (s.start as f64 + (s.stop - s.start) as f64 / s.dbm.len() as f64 * i) / 1e6;
                                ui.label(RichText::new("Peak").strong());
                                ui.label(RichText::new(format!("{f:.5} MHz")).monospace());
                                ui.label(RichText::new(format!("{v:.1} dBm")).monospace());
                                ui.end_row();
                            }
                        }
                    });
                    if self.markers.is_empty() && !self.track_peak {
                        ui.label(note("No markers. Click the graph to add one, click one to select it. Arrow keys move it, Del deletes it."));
                    }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(side, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Strongest signals"));
                // Not the tinySA's own signal at 0 Hz, which is no input (as in safety::strongest)
                let step = (s.stop - s.start) as f64 / s.dbm.len().max(1) as f64 / 1e6;
                let own = (4.0 * step).max(0.25).min(2.0);
                let peaks: Vec<usize> = find_peaks(&s.dbm, 6).into_iter().filter(|&i| s.mhz(i) >= own).take(5).collect();
                if peaks.is_empty() {
                    ui.label(note("Nothing 10 dB above the noise."));
                }
                egui::Grid::new("strongest").num_columns(4).spacing([14.0, 2.0]).show(ui, |ui| {
                    for i in peaks {
                        ui.label(RichText::new(format!("{:.4} MHz", s.mhz(i))).monospace());
                        ui.label(RichText::new(format!("{:.1} dBm", s.dbm[i])).monospace());
                        match Self::listen_button(ui, s.mhz(i)) {
                            Some(l) => listen = Some(l),
                            None => {}
                        }
                        ui.label(note(measure::identify(s.mhz(i)).unwrap_or(""))).on_hover_text("What this frequency is commonly used for, going by the band only");
                        ui.end_row();
                    }
                });
            });
        });
        if let Some(n) = select {
            self.selected = Some(n);
        }
        if let Some((mhz, mode)) = listen {
            // over to the radio, playing
            self.radio_mhz = mhz;
            self.radio_mode = mode;
            self.radio_note.clear();
            self.radio_want = true;
            self.tab = Tab::Radio;
        }
    }

    /// Channel power, occupied bandwidth, harmonics and the limit line
    fn measure_panel(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.sweep else {
            ui.label(note("No sweep yet."));
            return;
        };
        let n = s.dbm.len();
        let step = (s.stop - s.start) as f64 / n.max(1) as f64;
        let width = (ui.available_width() - 64.0) / 3.0;
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Channel power"));
                let (lo, hi, what) = match (self.markers.first(), self.markers.get(1)) {
                    (Some(a), Some(b)) => (s.index(a.mhz.min(b.mhz)), s.index(a.mhz.max(b.mhz)), "between markers 1 and 2"),
                    _ => (0, n.saturating_sub(1), "whole sweep (two markers narrow it down)"),
                };
                ui.label(note(&format!("{:.4} to {:.4} MHz, {what}", s.mhz(lo), s.mhz(hi))));
                match self.rbw.and_then(|r| measure::channel_power(&s.dbm, step, r as f64 * 1000.0, lo, hi)) {
                    Some(p) => {
                        ui.label(RichText::new(format!("{p:.1} dBm")).size(22.0).strong().color(ACCENT));
                        ui.label(note("All power in the range added up. Good to a dB or two."));
                    }
                    None => {
                        ui.label(RichText::new("Pick a fixed RBW (Receiver box): with RBW on auto the program does not know the filter width.").small().color(TIP));
                    }
                }
                if let Some((a, b)) = measure::occupied(&s.dbm, lo, hi, 0.99) {
                    let w = (b - a + 1) as f64 * step;
                    let text = if w >= 1e6 { format!("{:.3} MHz", w / 1e6) } else { format!("{:.1} kHz", w / 1e3) };
                    ui.label(format!("99% of it lies in {text}"));
                    ui.label(note(&format!("{:.4} to {:.4} MHz. Noise counts too: put the markers close around the signal.", s.mhz(a), s.mhz(b))));
                }
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Harmonics"));
                let own = ((4.0 * step / 1e6).max(0.25)).min(2.0);
                let carrier = self.markers.first().map(|m| s.index(m.mhz)).or_else(|| find_peaks(&s.dbm, 6).into_iter().find(|&i| s.mhz(i) >= own));
                let Some(c) = carrier else {
                    ui.label(note("No carrier: nothing stands 10 dB above the noise."));
                    return;
                };
                let limit = measure::harmonic_limit(s.mhz(c) * 1e6);
                ui.label(note(&format!("Carrier {:.4} MHz, {:.1} dBm ({}). Limit {limit:.0} dBc (FCC 97.307).", s.mhz(c), s.dbm[c], if self.markers.is_empty() { "strongest signal" } else { "marker 1" })))
                    .on_hover_text("Sweep from half the carrier to past 5 times it. A harmonic that falls more than 10 dB when you add 10 dB of attenuation is made in the tinySA.");
                egui::Grid::new("harmonics").num_columns(4).spacing([14.0, 2.0]).show(ui, |ui| {
                    for h in measure::harmonics(&s.dbm, s.start as f64, s.stop as f64, c) {
                        ui.label(format!("{}x", h.n));
                        ui.label(RichText::new(format!("{:.3} MHz", h.hz / 1e6)).monospace());
                        match h.dbc {
                            None => {
                                ui.label(note("past the sweep"));
                                ui.label("");
                            }
                            Some(d) => {
                                ui.label(RichText::new(format!("{}{d:.1} dBc", if h.in_noise { "< " } else { "" })).monospace());
                                let (text, colour) = if d <= limit { ("pass", GREEN) } else if h.in_noise { ("in the noise", DIM) } else { ("FAIL", RED) };
                                ui.label(RichText::new(text).strong().color(colour));
                            }
                        }
                        ui.end_row();
                    }
                });
                
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Limit line"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.limit_on, "Show at");
                    ui.add_sized([70.0, 24.0], egui::DragValue::new(&mut self.limit_dbm).speed(0.5).range(-150.0..=20.0).suffix(" dBm"));
                });
                if self.limit_on {
                    let over = s.dbm.iter().filter(|&&v| v as f64 > self.limit_dbm).count();
                    if over == 0 {
                        ui.label(RichText::new("Everything is under the line").color(GREEN));
                    } else {
                        let top = (0..n).max_by(|&a, &b| s.dbm[a].total_cmp(&s.dbm[b])).unwrap_or(0);
                        ui.label(RichText::new(format!("OVER THE LINE at {over} of {n} points")).strong().color(RED));
                        ui.label(note(&format!("Highest: {:.1} dBm at {:.4} MHz", s.dbm[top], s.mhz(top))));
                    }
                }
                ui.label(note("A level nothing should cross, drawn on the graph. The status bar says when something does."));
            });
        });
    }

    /// Alerts, how busy the range is, and replay of a recording
    fn monitor_panel(&mut self, ui: &mut egui::Ui) {
        let width = (ui.available_width() - 64.0) / 3.0;
        let height = ui.available_height();
        let mut show = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Alert"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.alert_on, "Tell me when above");
                    ui.add_sized([70.0, 24.0], egui::DragValue::new(&mut self.alert_dbm).speed(0.5).range(-150.0..=20.0).suffix(" dBm"));
                });
                ui.horizontal(|ui| {
                    ui.label("from");
                    ui.add_sized([78.0, 24.0], egui::DragValue::new(&mut self.alert_lo).speed(0.01).range(0.0..=12000.0).max_decimals(4));
                    ui.label("to");
                    ui.add_sized([78.0, 24.0], egui::DragValue::new(&mut self.alert_hi).speed(0.01).range(0.0..=12000.0).max_decimals(4));
                    ui.label("MHz");
                    if ui.button("This sweep").clicked() {
                        (self.alert_lo, self.alert_hi) = (self.start_mhz, self.stop_mhz);
                    }
                });
                ui.label(note("Each time a signal comes up it is noted once, here and in alerts.csv. Only what a sweep happens to catch: a short signal between two sweeps is missed."));
                egui::ScrollArea::vertical().id_salt("alerts").stick_to_bottom(true).show(ui, |ui| {
                    for l in &self.alert_log {
                        let p: Vec<&str> = l.split(',').collect();
                        ui.label(RichText::new(format!("{}  {} MHz  {} dBm", p[0], p[1], p[2])).monospace().small());
                    }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("How busy"));
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.occupancy_on, "Count").on_hover_text("Counts, for every frequency, in how many sweeps it was above the alert level").changed() && self.occupancy_on {
                        self.occupancy = measure::Occupancy::default();
                    }
                    if ui.button("Start again").clicked() {
                        self.occupancy = measure::Occupancy::default();
                    }
                    ui.label(note(&format!("above {:.0} dBm, {} sweeps", self.alert_dbm, self.occupancy.sweeps)));
                });
                if let (Some(s), true) = (&self.sweep, self.occupancy.sweeps > 0 && self.occupancy.counts.len() == self.sweep.as_ref().map_or(0, |s| s.dbm.len())) {
                    ui.label(format!("{:.1}% of the range was used at some time", self.occupancy.used()));
                    egui::Grid::new("busy").num_columns(3).spacing([14.0, 2.0]).show(ui, |ui| {
                        for (i, pct) in self.occupancy.busiest(4) {
                            ui.label(RichText::new(format!("{:.4} MHz", s.mhz(i))).monospace());
                            ui.label(RichText::new(format!("{pct:.0}% of the time")).monospace());
                            ui.label(note(measure::identify(s.mhz(i)).unwrap_or("")));
                            ui.end_row();
                        }
                    });
                } else {
                    ui.label(note("Tick Count and let it sweep. \"Of the time\" means of the sweeps: what happens between sweeps is not seen."));
                }
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(section("Replay a recording"));
                match &self.replay {
                    None => {
                        if ui.button("Open a recording ...").clicked() {
                            let dir = self.last_recording.clone().unwrap_or_else(|| self.save_dir.clone());
                            self.replay_path = Some(dir.to_string_lossy().into_owned());
                        }
                        ui.label(note("A folder made with Record (Save box). Sweeping stops while you look at it."));
                    }
                    Some((traces, at)) => {
                        let (n, mut i) = (traces.len(), *at);
                        ui.label(format!("Sweep {} of {n}", i + 1));
                        ui.horizontal(|ui| {
                            if ui.button("<").clicked() && i > 0 {
                                show = Some(i - 1);
                            }
                            ui.spacing_mut().slider_width = (width - 150.0).max(80.0);
                            if ui.add(egui::Slider::new(&mut i, 0..=n - 1).show_value(false)).changed() {
                                show = Some(i);
                            }
                            if ui.button(">").clicked() && i + 1 < n {
                                show = Some(i + 1);
                            }
                        });
                        if ui.button("Back to live").clicked() {
                            show = Some(usize::MAX);
                        }
                    }
                }
            });
        });
        match show {
            Some(usize::MAX) => {
                self.replay = None;
                self.sweep = None;
                self.waterfall.clear();
                self.reset_traces();
                self.sent = None;
                self.running = true;
            }
            Some(i) => self.replay_show(i),
            None => {}
        }
    }

    /// A small Listen button when the frequency is in a band that carries sound; what to tune to when clicked
    fn listen_button(ui: &mut egui::Ui, mhz: f64) -> Option<(f64, RadioMode)> {
        let (channel, mode, name) = audible(mhz)?;
        let button = egui::Button::new(RichText::new("Listen").small().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70)).small();
        let hint = format!("{name}: play {channel:.4} MHz {} through this computer", mode_name(mode));
        ui.add(button).on_hover_text(hint).clicked().then_some((channel, mode))
    }

    fn clamp_range(&mut self, max_mhz: f64) {
        self.start_mhz = self.start_mhz.clamp(0.0, max_mhz - 0.001);
        self.stop_mhz = self.stop_mhz.clamp(self.start_mhz + 0.001, max_mhz);
    }

    fn add_marker(&mut self, mhz: f64) {
        if self.markers.len() >= MAX_MARKERS {
            self.markers.remove(0);
        }
        self.markers.push(Marker { mhz, delta: false });
        self.selected = Some(self.markers.len() - 1);
    }

    fn update_waterfall(&mut self, ctx: &egui::Context) {
        if !self.waterfall_dirty {
            return;
        }
        self.waterfall_dirty = false;
        let width = self.waterfall.front().map(|r| r.len()).unwrap_or(1).min(4096);
        let mut pixels = vec![0u8; width * WATERFALL_ROWS * 3];
        let (top, bottom) = (self.top_dbm as f32, self.bottom_dbm as f32);
        for (y, row) in self.waterfall.iter().enumerate() {
            for x in 0..width {
                let i = x * row.len() / width;
                let v = row[i] - self.normalize.as_ref().filter(|r| r.len() == row.len()).map(|r| r[i]).unwrap_or(0.0);
                pixels[(y * width + x) * 3..(y * width + x) * 3 + 3].copy_from_slice(&heat((v - bottom) / (top - bottom)));
            }
        }
        let image = egui::ColorImage::from_rgb([width, WATERFALL_ROWS], &pixels);
        match &mut self.waterfall_texture {
            Some(t) => t.set(image, egui::TextureOptions::LINEAR),
            None => self.waterfall_texture = Some(ctx.load_texture("waterfall", image, egui::TextureOptions::LINEAR)),
        }
    }

    fn spectrum_keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (left, right, del, esc, up, down) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::PageDown),
            )
        });
        if esc {
            self.running = false;
        }
        if up || down {
            let (c, span) = ((self.start_mhz + self.stop_mhz) / 2.0, (self.stop_mhz - self.start_mhz) * if up { 0.5 } else { 2.0 });
            self.start_mhz = c - span / 2.0;
            self.stop_mhz = c + span / 2.0;
            self.clamp_range(self.max_mhz());
        }
        let Some(sel) = self.selected.filter(|&i| i < self.markers.len()) else { return };
        if del {
            self.markers.remove(sel);
            self.selected = None;
        } else if let (true, Some(s)) = (left || right, &self.sweep) {
            let step = (s.stop - s.start) as f64 / 1e6 / s.dbm.len() as f64;
            let m = &mut self.markers[sel];
            m.mhz = (m.mhz + if right { step } else { -step }).clamp(s.start as f64 / 1e6, s.stop as f64 / 1e6);
        }
    }

    fn spectrum(&mut self, ui: &mut egui::Ui) {
        if self.generating {
            ui.centered_and_justified(|ui| ui.label("The tinySA is a signal generator now. Go to the Generator tab and press \"Back to analyzer\" to measure again."));
            return;
        }
        let Some(s) = &self.sweep else {
            ui.centered_and_justified(|ui| {
                ui.label(if self.connected() { "Waiting for the first sweep ..." } else { "Connect to a tinySA, or try the demo device" });
            });
            return;
        };
        let (x0, x1) = (s.start as f64 / 1e6, s.stop as f64 / 1e6);
        let (x0, x1) = if x1 > x0 { (x0, x1) } else { (x0 - 0.001, x0 + 0.001) };
        let (top, bottom) = (self.top_dbm, self.bottom_dbm);
        let reference = self.normalize.as_ref().filter(|r| r.len() == s.dbm.len());
        let line = |t: &Trace, v: &[f32]| {
            PlotPoints::from(
                v.iter()
                    .enumerate()
                    .map(|(i, &y)| [t.mhz(i), (y - reference.filter(|r| r.len() == v.len()).map(|r| r[i]).unwrap_or(0.0)) as f64])
                    .collect::<Vec<_>>(),
            )
        };
        let level = |i: usize| (s.dbm[i] - reference.map(|r| r[i]).unwrap_or(0.0)) as f64;
        let waterfall_height = if self.show_waterfall { (ui.available_height() * 0.33).clamp(80.0, 260.0) } else { 0.0 };
        let plot_height = ui.available_height() - waterfall_height - if self.show_waterfall { 6.0 } else { 0.0 };

        let mut clicked: Option<f64> = None;
        let mut pan = 0.0f64;
        let mut zoom: Option<(f64, f64)> = None;
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        let unit = if reference.is_some() { "dB" } else { "dBm" };
        let graph = Plot::new("spectrum")
            .height(plot_height)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .y_axis_min_width(44.0)
            .x_axis_label("MHz")
            .legend(egui_plot::Legend::default())
            .label_formatter(move |_, p| format!("{:.4} MHz\n{:.1} {unit}", p.x, p.y))
            .show(ui, |p| {
                p.set_plot_bounds(PlotBounds::from_min_max([x0, bottom], [x1, top]));
                for i in 0..3 {
                    if let (true, Some(m)) = (self.show_memory[i], &self.memories[i]) {
                        p.line(Line::new(line(m, &m.dbm)).color(MEMORY_COLOURS[i]).name(format!("M{}", i + 1)));
                    }
                }
                for (at, text) in [(tips::ULTRA_START, "  Ultra mode from here: slower, mirrors possible"), (tips::CALIBRATED, "  levels not calibrated from here")] {
                    if at > x0 && at < x1 {
                        p.vline(VLine::new(at).color(TIP.gamma_multiply(0.6)).style(egui_plot::LineStyle::dashed_dense()));
                        p.text(Text::new(PlotPoint::new(at, bottom + (top - bottom) * 0.04), text).anchor(egui::Align2::LEFT_BOTTOM).color(TIP));
                    }
                }
                if self.limit_on {
                    p.hline(egui_plot::HLine::new(self.limit_dbm).color(RED).style(egui_plot::LineStyle::dashed_loose()).name("limit"));
                }
                if self.alert_on {
                    let (a, b) = (self.alert_lo.max(x0), self.alert_hi.min(x1));
                    if b > a {
                        p.line(Line::new(vec![[a, self.alert_dbm], [b, self.alert_dbm]]).color(TIP).width(2.0_f32).name("alert level"));
                    }
                }
                if self.wifi_marks && wifi::in_band(x0, x1) {
                    let grey = Color32::from_rgb(120, 132, 150);
                    let channels = wifi::channels_in(x0, x1);
                    let tight = channels.len() > 26; // a wide view: ticks without numbers
                    for &(c, f) in &channels {
                        p.line(Line::new(vec![[f, top - (top - bottom) * 0.035], [f, top]]).color(grey).allow_hover(false));
                        if !tight {
                            p.text(Text::new(PlotPoint::new(f, top - (top - bottom) * 0.04), c.to_string()).anchor(egui::Align2::CENTER_TOP).color(grey));
                        }
                    }
                    let mut row = 0;
                    for n in &self.wifi_networks {
                        let Some((a, b)) = n.span_mhz() else { continue };
                        if b < x0 || a > x1 {
                            continue;
                        }
                        // the room a network takes, one line each under the channel numbers
                        let y = top - (top - bottom) * (0.11 + 0.045 * (row % 4) as f64);
                        row += 1;
                        let colour = if n.name.is_some() { ACCENT } else { grey };
                        p.line(Line::new(vec![[a.max(x0), y], [b.min(x1), y]]).color(colour).width(3.0_f32).allow_hover(false));
                        if !tight || n.name.is_some() {
                            p.text(Text::new(PlotPoint::new(((a + b) / 2.0).clamp(x0, x1), y), n.label()).anchor(egui::Align2::CENTER_BOTTOM).color(colour));
                        }
                    }
                }
                if self.show_max && self.max_hold.len() == s.dbm.len() {
                    p.line(Line::new(line(s, &self.max_hold)).color(Color32::from_rgb(230, 90, 70)).name("max hold"));
                }
                if self.show_min && self.min_hold.len() == s.dbm.len() {
                    p.line(Line::new(line(s, &self.min_hold)).color(Color32::from_rgb(90, 120, 230)).name("min hold"));
                }
                if self.avg_n > 1 && self.average.len() == s.dbm.len() {
                    p.line(Line::new(line(s, &self.average)).color(Color32::from_rgb(120, 220, 120)).name("average"));
                }
                if self.show_live {
                    p.line(Line::new(line(s, &s.dbm)).color(Color32::from_rgb(80, 200, 255)).width(1.5_f32).fill(bottom as f32).name("live"));
                }
                for (n, m) in self.markers.iter().enumerate() {
                    if m.mhz < x0 || m.mhz > x1 {
                        continue;
                    }
                    let i = s.index(m.mhz);
                    let (x, y) = (s.mhz(i), level(i));
                    let colour = MARKER_COLOURS[n % 4];
                    let selected = self.selected == Some(n);
                    p.vline(VLine::new(x).color(colour.gamma_multiply(if selected { 0.8 } else { 0.35 })));
                    p.points(Points::new(vec![[x, y]]).radius(if selected { 6.0_f32 } else { 4.0_f32 }).color(colour));
                    p.text(Text::new(PlotPoint::new(x, y), format!("  M{}  {:.1}", n + 1, y)).anchor(egui::Align2::LEFT_BOTTOM).color(colour));
                }
                if self.track_peak {
                    if let Some((i, v)) = interpolated_peak(&s.dbm) {
                        let x = (s.start as f64 + (s.stop - s.start) as f64 / s.dbm.len() as f64 * i) / 1e6;
                        let y = v as f64 - reference.map(|r| r[i.round() as usize]).unwrap_or(0.0) as f64;
                        p.points(Points::new(vec![[x, y]]).radius(5.0_f32).shape(egui_plot::MarkerShape::Diamond).color(Color32::WHITE));
                        p.text(Text::new(PlotPoint::new(x, y), format!("  {x:.4} MHz  {y:.1}")).anchor(egui::Align2::LEFT_BOTTOM).color(Color32::WHITE));
                    }
                }
                let r = p.response();
                if r.clicked() {
                    clicked = p.pointer_coordinate().map(|c| c.x);
                }
                if r.dragged() {
                    pan = -(p.pointer_coordinate_drag_delta().x as f64);
                }
                if r.hovered() && scroll != 0.0 {
                    if let Some(c) = p.pointer_coordinate() {
                        zoom = Some((c.x, (-scroll as f64 / 300.0).exp()));
                    }
                }
            });
        self.level_warning(ui.ctx(), graph.response.rect);
        if self.show_waterfall {
            self.update_waterfall(ui.ctx());
            let texture = self.waterfall_texture.as_ref().map(|t| t.id());
            Plot::new("waterfall")
                .height(waterfall_height)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .allow_double_click_reset(false)
                .show_grid(false)
                .y_axis_min_width(44.0)
                .show_axes([false, true])
                .y_axis_formatter(|_, _| String::new())
                .show_x(false)
                .show_y(false)
                .show(ui, |p| {
                    p.set_plot_bounds(PlotBounds::from_min_max([x0, 0.0], [x1, 1.0]));
                    if let Some(id) = texture {
                        p.image(PlotImage::new(id, PlotPoint::new((x0 + x1) / 2.0, 0.5), [(x1 - x0) as f32, 1.0]));
                    }
                });
        }
        if let Some(f) = clicked {
            // near a marker: select it; elsewhere: a new one
            let near = (x1 - x0) * 0.012;
            match self.markers.iter().position(|m| (m.mhz - f).abs() < near) {
                Some(i) => self.selected = Some(i),
                None => self.add_marker(f),
            }
        }
        let max_mhz = self.max_mhz();
        if pan != 0.0 {
            let span = self.stop_mhz - self.start_mhz;
            self.start_mhz = (self.start_mhz + pan).clamp(0.0, max_mhz - span);
            self.stop_mhz = self.start_mhz + span;
        }
        if let Some((at, factor)) = zoom {
            self.start_mhz = at - (at - self.start_mhz) * factor;
            self.stop_mhz = at + (self.stop_mhz - at) * factor;
            self.clamp_range(max_mhz);
        }
    }

    // ------------------------------------------------------------------ generator

    fn generator_commands(&self) -> Vec<String> {
        let mut c = vec![
            format!("output {}", if self.gen_cleanest { "normal" } else { "mixer" }),
            format!("freq {}", (self.gen_mhz * 1e6).round() as u64),
            format!("level {}", self.gen_level),
        ];
        match self.gen_mod {
            Modulation::Off => c.push("modulation off".into()),
            Modulation::Am => {
                c.push("modulation am".into());
                c.push(format!("modulation freq {}", self.gen_rate.round()));
                c.push(format!("modulation depth {}", self.gen_depth.round()));
            }
            Modulation::Fm => {
                c.push("modulation fm".into());
                c.push(format!("modulation freq {}", self.gen_rate.round()));
                c.push(format!("modulation deviation {}", self.gen_deviation.round()));
            }
        }
        c.push(format!("output {}", if self.gen_rf { "on" } else { "off" }));
        c
    }

    /// Sends what changed on the generator page, once the mouse is let go
    fn generator_sync(&mut self) {
        if !self.generating || !self.connected() || self.gen_hold {
            return;
        }
        let want = self.generator_commands();
        if want != self.gen_sent {
            let changed: Vec<String> = want.iter().filter(|c| !self.gen_sent.contains(c)).cloned().collect();
            self.send(Request::Run(changed));
            self.gen_sent = want;
        }
    }

    fn generator_leave(&mut self) {
        self.gen_rf = false;
        self.generating = false;
        self.gen_sent.clear();
        self.sent = None;
        self.send(Request::Run(vec!["output off".into(), "modulation off".into(), "mode low input".into()]));
    }


    fn generator(&mut self, ui: &mut egui::Ui) {
        if !self.connected() {
            ui.centered_and_justified(|ui| ui.label("Connect to a tinySA to use it as a signal generator"));
            return;
        }
        if !self.generating {
            ui.scope(|ui| {
                ui.set_max_width(700.0);
                card(ui, "Signal generator", |ui| {
                    ui.label("The tinySA can make a signal instead of measuring one. The RF output is on the same connector as the analyzer input.");
                    ui.label(RichText::new("Take off an antenna first unless you mean to transmit. The output starts switched off.").color(TIP));
                    ui.label(RichText::new("The connector stays an input for anything coming back: never connect it to a transmitter's output, to a line with more than 5 V DC on it, or to an amplifier's output.").color(TIP));
                    ui.add_space(6.0);
                    if ui.add_sized([340.0, 40.0], big_button("Switch the tinySA to signal generator", 16.0, ACCENT_DARK, egui::Vec2::ZERO)).clicked() {
                        self.generating = true;
                        self.gen_rf = false;
                        self.gen_sent.clear();
                        self.send(Request::Activity(Activity::Idle));
                        self.activity = Activity::Idle;
                        self.send(Request::Run(vec!["mode low output".into(), "output off".into()]));
                    }
                });
            });
            return;
        }
        self.gen_hold = ui.input(|i| i.pointer.any_down());
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.gen_rf = false;
        }
        let max = self.max_mhz().min(if self.gen_cleanest { 4400.0 } else { 5400.0 });
        ui.set_max_width(980.0);
        let side = 260.0;
        let wide = ui.available_width() - side - 10.0;
        let left = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
            ui.allocate_ui_with_layout(egui::vec2(wide, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| add(ui));
        };
        let right = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
            ui.allocate_ui_with_layout(egui::vec2(side, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| add(ui));
        };

        ui.horizontal_top(|ui| {
            left(ui, &mut |ui| {
                card(ui, "Frequency", |ui| {
                    ui.set_min_height(104.0);
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(48.0));
                            ui.spacing_mut().interact_size.y = 62.0;
                            ui.add(egui::DragValue::new(&mut self.gen_mhz).speed(0.01).range(0.1..=max).custom_formatter(|v, _| format!("{v:.6}")));
                        });
                        ui.label(RichText::new("MHz").size(22.0).color(DIM));
                    });
                    ui.label(note(&format!("Drag the number, or click it and type. Up to {max:.0} MHz on this path.")));
                });
            });
            right(ui, &mut |ui| {
                let (text, fill) = if self.gen_rf { ("RF ON", RED) } else { ("RF OFF", Color32::from_rgb(58, 66, 80)) };
                if ui.add_sized([side, 148.0], big_button(text, 28.0, fill, egui::Vec2::ZERO)).on_hover_text("Esc switches the output off").clicked() {
                    if self.gen_rf || self.rf_confirmed {
                        self.gen_rf = !self.gen_rf;
                    } else {
                        self.rf_ask = true;
                    }
                }
            });
        });

        ui.horizontal_top(|ui| {
            left(ui, &mut |ui| {
                card(ui, "Level", |ui| {
                    ui.set_min_height(96.0);
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(34.0));
                            ui.spacing_mut().interact_size.y = 44.0;
                            ui.add(egui::DragValue::new(&mut self.gen_level).speed(0.5).range(-115.0..=-19.0).max_decimals(1).min_decimals(1));
                        });
                        ui.label(RichText::new("dBm").size(18.0).color(DIM));
                    });
                    ui.horizontal(|ui| {
                        for step in [-10.0, -1.0] {
                            if ui.button(format!("{step:+}")).clicked() {
                                self.gen_level = (self.gen_level + step).clamp(-115.0, -19.0);
                            }
                        }
                        ui.spacing_mut().slider_width = (ui.available_width() - 110.0).max(100.0);
                        ui.add(egui::Slider::new(&mut self.gen_level, -115.0..=-19.0).show_value(false));
                        for step in [1.0, 10.0] {
                            if ui.button(format!("{step:+}")).clicked() {
                                self.gen_level = (self.gen_level + step).clamp(-115.0, -19.0);
                            }
                        }
                    });
                });
            });
            right(ui, &mut |ui| {
                card(ui, "Output", |ui| {
                    ui.set_min_height(96.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.gen_cleanest, false, "Accurate").on_hover_text("Through the mixer: best level accuracy, to 5.4 GHz");
                        ui.selectable_value(&mut self.gen_cleanest, true, "Cleanest").on_hover_text("Straight from the synthesizer: a square wave above 800 MHz, to 4.4 GHz");
                    });
                    ui.label(note("Level accuracy is +/-2 dB up to 800 MHz between -72 and -19 dBm, less below."));
                    if ui.button("Back to analyzer").clicked() {
                        self.generator_leave();
                    }
                });
            });
        });
        if !self.generating {
            return;
        }

        card(ui, "Signal", |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.gen_mod, Modulation::Off, "CW");
                ui.selectable_value(&mut self.gen_mod, Modulation::Am, "AM");
                ui.selectable_value(&mut self.gen_mod, Modulation::Fm, "FM");
                ui.add_space(20.0);
                // always there, so nothing moves when the modulation changes
                let top = if self.gen_mod == Modulation::Fm { 1000.0 } else { 5000.0 };
                self.gen_rate = self.gen_rate.min(top);
                ui.add_enabled_ui(self.gen_mod != Modulation::Off, |ui| {
                    ui.label("Rate");
                    ui.add_sized([86.0, 24.0], egui::DragValue::new(&mut self.gen_rate).speed(10.0).range(50.0..=top).suffix(" Hz"));
                });
                ui.add_enabled_ui(self.gen_mod == Modulation::Am, |ui| {
                    ui.label("Depth");
                    ui.add_sized([70.0, 24.0], egui::DragValue::new(&mut self.gen_depth).speed(1.0).range(10.0..=100.0).suffix(" %"));
                });
                ui.add_enabled_ui(self.gen_mod == Modulation::Fm, |ui| {
                    ui.label("Deviation");
                    ui.add_sized([96.0, 24.0], egui::DragValue::new(&mut self.gen_deviation).speed(100.0).range(1000.0..=300000.0).suffix(" Hz"));
                });
            });
        });
        self.gen_mhz = self.gen_mhz.min(max);
        self.gen_level = (self.gen_level * 2.0).round() / 2.0;
        Self::tips(ui, &tips::generator(self.gen_mhz, self.gen_cleanest));
        if self.gen_hold {
            ui.ctx().request_repaint(); // to notice the mouse being let go
        }
    }

    // ------------------------------------------------------------------ radio


    fn decode(&mut self, ui: &mut egui::Ui) {
        if !self.connected() {
            ui.centered_and_justified(|ui| ui.label("Connect to a tinySA to look for data signals"));
            return;
        }
        if self.generating {
            ui.centered_and_justified(|ui| ui.label("The tinySA is a signal generator now. Press \"Back to analyzer\" on the Generator tab first."));
            return;
        }
        // kind, name, what it finds, frequencies to try (MHz)
        const KINDS: [(Kind, &str, &str, &[(&str, f64)]); 4] = [
            (
                Kind::Pulses,
                "Bursts and pulses",
                "Remotes, doorbells, weather and rain sensors that switch a carrier on and off. Tyre sensors and car keys show as steady bursts.",
                &[("433.92", 433.92), ("315 (US)", 315.0), ("390 (US garage)", 390.0), ("868.3 (EU)", 868.3), ("915 (US)", 915.0)],
            ),
            (Kind::Pager, "Pagers (POCSAG)", "Recognises a pager transmission and its speed. The messages are not read.", &[("152.84", 152.84), ("157.45", 157.45), ("929.6", 929.6)]),
            (Kind::Morse, "Morse (CW)", "Amateur radio Morse code as text.", &[("3.53", 3.53), ("7.03", 7.03), ("10.11", 10.11), ("14.03", 14.03), ("21.03", 21.03)]),
            (Kind::Aprs, "APRS / packet", "Amateur radio position and message packets, 1200 baud.", &[("144.39 (N. America)", 144.39), ("144.80 (Europe)", 144.8), ("145.825 (ISS)", 145.825)]),
        ];
        let top = self.max_mhz();
        let left = 470.0;
        let right = (ui.available_width() - left - 10.0).max(520.0);
        let now = KINDS.iter().find(|k| k.0 == self.decoder.kind).unwrap();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, "Look for", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for k in KINDS {
                            if ui.selectable_label(self.decoder.kind == k.0, k.1).clicked() && self.decoder.kind != k.0 {
                                self.decoder = Decoder::new(k.0, self.decoder.threshold);
                                self.decode_mhz = k.3[0].1.min(top);
                            }
                        }
                    });
                    ui.label(note(now.2));
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(30.0));
                            ui.spacing_mut().interact_size.y = 42.0;
                            ui.add(egui::DragValue::new(&mut self.decode_mhz).speed(0.005).range(0.1..=top).max_decimals(4).min_decimals(3));
                        });
                        ui.label(RichText::new("MHz").size(18.0).color(DIM));
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (name, mhz) in now.3 {
                            if ui.add_enabled(*mhz <= top, egui::Button::new(*name)).clicked() {
                                self.decode_mhz = *mhz;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let (text, fill) = if self.decode_want { ("Stop", RED) } else { ("Watch", GREEN) };
                    if ui.add_sized([ui.available_width(), 40.0], big_button(text, 18.0, fill, egui::Vec2::ZERO)).clicked() {
                        self.decode_want = !self.decode_want;
                    }
                    egui::Grid::new("decode set").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Signal is");
                        ui.add(egui::Slider::new(&mut self.decoder.threshold, 6.0..=40.0).suffix(" dB above the noise").fixed_decimals(0));
                        ui.end_row();
                        ui.label("Sound");
                        ui.checkbox(&mut self.decode_sound, "Play it through the speakers");
                        ui.end_row();
                    });
                    let (rbw, offset) = self.decoder.kind.tuning();
                    let line = if !self.radio_note.is_empty() && !self.decode_want {
                        RichText::new(&self.radio_note).color(TIP)
                    } else if offset > 0 {
                        note(&format!("Filter {rbw:.0} kHz, tuned {} kHz beside the signal: FM is read on the filter's edge.", offset / 1000))
                    } else {
                        note(&format!("Filter {rbw:.0} kHz. The tinySA's screen is busy while this runs; touching it stops the stream."))
                    };
                    ui.label(line);
                });
                card(ui, "What to expect", |ui| {
                    let lines: &[&str] = match self.decoder.kind {
                        Kind::Pulses => &[
                            "The tinySA reports the level 8228 times a second, so pulses shorter than about 0.3 ms cannot be told apart. Most cheap 433 MHz sensors and remotes are slower than that.",
                            "Known formats: Nexus-type temperature and humidity sensors, and EV1527 / PT2262 fixed-code remotes. Everything else is shown as pulse times and bits.",
                            "Tyre sensors (TPMS) send 10 000 to 20 000 bits a second as FSK: they appear as a steady burst of 5 to 50 ms, about once a minute while the car moves. Their content is out of reach.",
                            "Sensors send every 30 to 60 seconds. Press a remote's button close by; a few centimetres of wire is antenna enough.",
                            "Modern garage and car remotes change their code with every press: what is shown is of no use afterwards. A fixed code can be copied by anyone, which is a reason to replace such a remote.",
                        ],
                        Kind::Pager => &[
                            "Find the pager frequency on the Spectrum tab first (in the US 152 to 159 MHz and 929 to 932 MHz); the buttons are only common ones.",
                            "Shown: that a transmission is POCSAG, its speed (512, 1200 or 2400 baud) and its length. FLEX, which most US paging uses now, is not recognised.",
                            "The messages are not decoded. Reading other people's pages is against the law in the US and many other countries.",
                        ],
                        Kind::Morse => &[
                            "Tune to the signal: the filter is 3 kHz wide, so within a kilohertz is close enough. One signal at a time; a busy band gives nonsense.",
                            "The speed is followed by itself, about 8 to 35 words a minute. An underscore stands for a sign that is no letter.",
                            "Voice (SSB) and FT8 cannot be received: the tinySA measures strength only.",
                        ],
                        Kind::Aprs => &[
                            "Experimental. The tinySA has no FM detector; the tones are read off the filter's edge and need a strong, clean signal. If nothing is read, try 3 to 6 kHz up or down.",
                            "A packet is shown only when its checksum is right, so what appears is what was sent.",
                            "Testing with your own handheld: keep it metres away or use an attenuator. 5 W into an antenna beside the tinySA's can destroy the input.",
                        ],
                    };
                    for l in lines {
                        ui.label(note(l));
                        ui.add_space(3.0);
                    }
                    ui.label(RichText::new("Antennas: a wire or telescopic antenna straight on the input can kill it with static. None in a thunderstorm, and keep away from transmitting antennas.").color(TIP).small());
                    if self.decode_mhz > tips::ULTRA_START {
                        ui.label(RichText::new("Above 800 MHz the tinySA works in Ultra mode: no input filter, so a burst can also be a mirror of a signal elsewhere.").color(TIP).small());
                    }
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(right, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let secs = |v: &[f32], unit: f64| -> PlotPoints { v.iter().enumerate().map(|(i, &y)| [i as f64 * unit / decode::RATE as f64, y as f64]).collect() };
                card(ui, "Level, the last 3 seconds", |ui| {
                    let (a, b) = self.decoder.trace.as_slices();
                    let all: Vec<f32> = a.iter().chain(b).copied().collect();
                    // the highest of every four samples: a short pulse stays visible
                    let thin: Vec<f32> = all.chunks(4).map(|c| c.iter().fold(f32::MIN, |m, &v| m.max(v))).collect();
                    let thr = self.decoder.threshold as f64;
                    Plot::new("decode level")
                        .height(150.0)
                        .allow_scroll(false)
                        .allow_drag(false)
                        .allow_zoom(false)
                        .include_y(-5.0)
                        .include_y(45.0)
                        .include_x(0.0)
                        .include_x(3.0)
                        .y_axis_label("dB above noise")
                        .show(ui, |p| {
                            p.hline(egui_plot::HLine::new(thr).color(TIP).style(egui_plot::LineStyle::dashed_dense()));
                            p.line(Line::new(secs(&thin, 4.0)).color(ACCENT).width(1.2_f32));
                        });
                    if !self.decode_want {
                        ui.label(note("Press Watch. The dashed line is the level that counts as a signal."));
                    } else if !self.radio_playing {
                        ui.label(note("Starting ..."));
                    } else {
                        ui.label(note("Watching. The dashed line is the level that counts as a signal: keep it above the noise."));
                    }
                });
                match self.decoder.kind {
                    Kind::Pulses => card(ui, "The last burst", |ui| {
                        Plot::new("decode burst")
                            .height(150.0)
                            .allow_scroll(true)
                            .include_y(-5.0)
                            .include_y(45.0)
                            .x_axis_label("milliseconds (scroll to zoom, drag to move)")
                            .show(ui, |p| p.line(Line::new(secs(&self.decoder.burst, 1000.0)).color(Color32::from_rgb(90, 190, 255)).width(1.2_f32)));
                        let pulses = &self.decoder.pulses;
                        if pulses.is_empty() {
                            ui.label(note("Nothing caught yet."));
                        } else {
                            let list: Vec<String> = pulses.iter().take(14).map(|(m, g)| format!("{m:.0}/{g:.0}")).collect();
                            ui.label(RichText::new(format!("{} pulses. On/off times in microseconds (each +-120): {}{}", pulses.len(), list.join("  "), if pulses.len() > 14 { " ..." } else { "" })).monospace().small());
                        }
                    }),
                    Kind::Morse => card(ui, "Text", |ui| {
                        if self.decoder.wpm > 0.0 {
                            ui.label(note(&format!("About {:.0} words a minute", self.decoder.wpm)));
                        }
                        let text = &self.decoder.text;
                        let tail: String = text.chars().skip(text.chars().count().saturating_sub(600)).collect();
                        ui.add_sized([ui.available_width(), 120.0], egui::Label::new(RichText::new(if tail.is_empty() { "Nothing read yet." } else { &tail }).monospace().size(16.0)).wrap());
                        if ui.small_button("Clear").clicked() {
                            self.decoder.text.clear();
                        }
                    }),
                    _ => {}
                }
                card(ui, "Found", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(note(&format!("{} so far", self.decode_log.len())));
                        if ui.small_button("Save").clicked() {
                            let text: String = self.decode_log.iter().map(|(t, l)| format!("{t}  {l}\n")).collect();
                            self.save(&format!("decoded_{}.txt", timestamp()), |p| std::fs::write(p, text).map_err(|e| e.to_string()));
                        }
                        if ui.small_button("Clear").clicked() {
                            self.decode_log.clear();
                        }
                    });
                    egui::ScrollArea::vertical().id_salt("found").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                        if self.decode_log.is_empty() {
                            ui.label(note("Nothing yet. What is found is listed here, the newest first."));
                        }
                        for (time, line) in self.decode_log.iter().rev().take(200) {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new(time.rsplit('_').next().unwrap_or(time)).monospace().small().color(DIM));
                                ui.add(egui::Label::new(line).wrap());
                            });
                        }
                    });
                });
            });
        });
        if self.decode_want {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn radio(&mut self, ui: &mut egui::Ui) {
        if !self.connected() {
            ui.centered_and_justified(|ui| ui.label("Connect to a tinySA to listen to the radio through this computer"));
            return;
        }
        if self.generating {
            ui.centered_and_justified(|ui| ui.label("The tinySA is a signal generator now. Press \"Back to analyzer\" on the Generator tab first."));
            return;
        }
        let top = self.max_mhz();
        let left = 520.0;
        let right = (ui.available_width() - left - 10.0).clamp(380.0, 620.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, "Tuner", |ui| {
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(44.0));
                            ui.spacing_mut().interact_size.y = 58.0;
                            ui.add(egui::DragValue::new(&mut self.radio_mhz).speed(0.01).range(0.1..=top).max_decimals(4).min_decimals(3));
                        });
                        ui.label(RichText::new("MHz").size(20.0).color(DIM));
                    });
                    ui.horizontal(|ui| {
                        let step = match self.radio_mode {
                            RadioMode::Am => 0.01,
                            RadioMode::Fm => 0.1,
                            RadioMode::Nfm => 0.025,
                        };
                        if ui.add(egui::Button::new("<  Down").min_size(egui::vec2(76.0, 28.0))).on_hover_text("One channel down").clicked() {
                            self.radio_mhz -= step;
                        }
                        if ui.add(egui::Button::new("Up  >").min_size(egui::vec2(76.0, 28.0))).on_hover_text("One channel up").clicked() {
                            self.radio_mhz += step;
                        }
                        ui.add_space(10.0);
                        for m in [RadioMode::Am, RadioMode::Fm, RadioMode::Nfm] {
                            ui.selectable_value(&mut self.radio_mode, m, mode_name(m));
                        }
                        if let Some(m) = self.markers.first() {
                            ui.add_space(10.0);
                            if ui.button("Marker 1").on_hover_text(format!("Tune to marker 1 of the spectrum, {:.4} MHz", m.mhz)).clicked() {
                                self.radio_mhz = m.mhz;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let (text, fill) = if self.radio_want { ("Stop", RED) } else { ("Listen", GREEN) };
                    if ui.add_sized([ui.available_width(), 44.0], big_button(text, 20.0, fill, egui::Vec2::ZERO)).clicked() {
                        self.radio_want = !self.radio_want;
                        self.radio_note.clear();
                    }
                });
                self.radio_mhz = (self.radio_mhz * 1e4).round() / 1e4;
                card(ui, "Sound", |ui| {
                    let loud = self.audio_level >= 0.98;
                    egui::Grid::new("sound").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Volume");
                        ui.spacing_mut().slider_width = 380.0;
                        ui.add(egui::Slider::new(&mut self.radio_volume, 0.0..=12.0).show_value(false));
                        ui.end_row();
                        ui.label("Level");
                        ui.add(egui::ProgressBar::new(self.audio_level.clamp(0.0, 1.0)).desired_width(380.0).fill(if loud { RED } else { GREEN }));
                        ui.end_row();
                    });
                    // one line always, so nothing moves when it changes
                    let line = if loud {
                        RichText::new("Too loud: distorted. Turn the volume down.").color(TIP)
                    } else if !self.radio_note.is_empty() {
                        RichText::new(&self.radio_note).color(TIP)
                    } else {
                        note("Sound comes from this computer's speakers.")
                    };
                    ui.label(line);
                    ui.horizontal(|ui| {
                        let text = if self.wav_on { "Stop recording" } else { "Record the sound" };
                        if ui.add_enabled(self.radio_playing, egui::Button::new(text)).on_hover_text("A WAV file in the captures folder, as it comes from the tinySA (before the volume)").clicked() {
                            self.wav_on = !self.wav_on;
                            let path = self.wav_on.then(|| self.save_dir.join(format!("radio_{:.4}MHz_{}.wav", self.radio_mhz, timestamp())));
                            self.send(Request::RecordAudio(path));
                        }
                        if self.wav_on {
                            ui.label(RichText::new("recording").color(RED));
                        }
                    });
                });
                if !self.weather.is_empty() || (162.3..=162.6).contains(&self.radio_mhz) {
                    card(ui, "Weather radio alerts", |ui| {
                        if self.weather.is_empty() {
                            ui.label(note("Listening for the data burst that starts an alert (SAME, US weather radio). It needs a clear signal, in NFM. A weekly test is sent most Wednesdays around noon."));
                        }
                        for (time, text, header) in self.weather.iter().rev().take(6) {
                            ui.label(RichText::new(format!("{time}  {text}")).color(TIP).strong());
                            ui.label(RichText::new(header).monospace().small().color(DIM));
                        }
                        ui.label(note("Decoded by this program from the sound. Do not rely on it for your safety: a missed burst is a missed alert."));
                    });
                }
                card(ui, "Good to know", |ui| {
                    if self.radio_mhz > tips::ULTRA_START {
                        ui.label(RichText::new("Above 800 MHz the tinySA listens in Ultra mode, without its input filter: a station can be a mirror of a strong signal elsewhere, and its oscillator leaks out of the antenna (up to -10 dBm).").small().color(TIP));
                    }
                    ui.label(note(
                        "The tinySA has no real radio detector: the level in its filter is the sound. That is AM as it is; FM is heard \
                         on the edge of the filter and sounds like AM radio at best. If FM is weak or rough, tune 25 or 50 kHz up or \
                         down. Needs the task-screen firmware of this project.",
                    ));
                    ui.label(
                        RichText::new("Antennas: a telescopic or long wire antenna straight on the input can kill it with static. Use an antenna that is DC grounded or a DC blocker, and none in a thunderstorm. Keep it away from your own transmitter's antenna.")
                            .small()
                            .color(TIP),
                    );
                });
                Self::tips(ui, &tips::radio(self.radio_mhz));
            });

            ui.allocate_ui_with_layout(egui::vec2(right, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, "Stations", |ui| {
                    ui.label(note(&format!("Up to {MAX_STATIONS}, names of 14 plain characters. \"Send to tinySA\" puts them in its Radio screen (band \"Presets\") and on its SD card.")));
                    let mut remove = None;
                    let mut tune = None;
                    egui::Grid::new("stations").num_columns(4).striped(true).spacing([10.0, 5.0]).show(ui, |ui| {
                        for (i, s) in self.stations.iter_mut().enumerate() {
                            if ui.button("Tune").clicked() {
                                tune = Some(i);
                            }
                            ui.label(RichText::new(format!("{:>9.4} MHz {:<3}", s.mhz, mode_name(s.mode))).monospace());
                            let r = ui.add_sized([150.0, 24.0], egui::TextEdit::singleline(&mut s.name));
                            if r.lost_focus() {
                                s.name = station_name(&s.name);
                            }
                            if ui.small_button("Remove").clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    if self.stations.is_empty() {
                        ui.label(note("No stations yet. Tune to one, give it a name and add it."));
                    }
                    if let Some(i) = tune {
                        self.radio_mhz = self.stations[i].mhz;
                        self.radio_mode = self.stations[i].mode;
                    }
                    if let Some(i) = remove {
                        self.stations.remove(i);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.station_edit).desired_width(140.0).hint_text("name"));
                        let room = self.stations.len() < MAX_STATIONS;
                        if ui.add_enabled(room, egui::Button::new("Add the tuned frequency")).clicked() {
                            self.stations.push(Station { mhz: self.radio_mhz, mode: self.radio_mode, name: station_name(&self.station_edit) });
                            self.stations.sort_by(|a, b| a.mhz.total_cmp(&b.mhz));
                            self.station_edit.clear();
                            self.store_settings();
                        }
                    });
                    let scanning = self.scan.is_some();
                    ui.horizontal(|ui| {
                    if ui.add_enabled(self.stations.len() > 1, egui::Button::new(if scanning { "Stop the scan" } else { "Scan the list" }).min_size(egui::vec2(0.0, 30.0)))
                        .on_hover_text("Plays each station for a few seconds, one after the other. Press it again on the one you want to keep.")
                        .clicked()
                    {
                        self.scan = if scanning { None } else { Some((usize::MAX, Instant::now())) };
                    }
                    ui.add_sized([60.0, 24.0], egui::DragValue::new(&mut self.scan_dwell).speed(0.5).range(2.0..=60.0).suffix(" s")).on_hover_text("How long on each station");
                    });
                    if ui.add_sized([160.0, 30.0], big_button("Send to tinySA", 14.0, ACCENT_DARK, egui::Vec2::ZERO)).clicked() {
                        self.radio_want = false;
                        self.send(Request::PushStations(station_commands(&self.stations)));
                        self.store_settings();
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------------ screen, console, device

    fn screen(&mut self, ui: &mut egui::Ui) {
        let Some(c) = &self.connection else {
            ui.centered_and_justified(|ui| ui.label("Connect to a tinySA to see its screen"));
            return;
        };
        let (w, h) = (c.width, c.height);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.mirror_live, "Live");
            if ui.add_enabled(!self.mirror_live, egui::Button::new("Capture")).clicked() {
                self.send(Request::Capture);
            }
            if ui.checkbox(&mut self.invert, "Invert colours").on_hover_text("A light background, for printing").changed() {
                self.show_screen(ui.ctx());
            }
            if ui.add_enabled(self.screen_rgb.is_some(), egui::Button::new("Save as PNG")).clicked() {
                self.save_screen();
            }
            ui.label(RichText::new("The mouse is your finger: click, or hold and drag").weak());
        });
        ui.label(RichText::new("What you change here is changed on the tinySA, as on its own screen: the generator output, calibration and CONFIG menus too. The other tabs do not follow it.").small().color(TIP));
        let Some(texture) = &self.screen_texture else {
            if !self.mirror_live {
                ui.label("No picture yet");
            }
            return;
        };
        let avail = ui.available_size();
        let scale = (avail.x / w as f32).min(avail.y / h as f32).max(0.25);
        let scale = if scale >= 1.0 { scale.floor().min(3.0) } else { scale };
        let size = egui::vec2(w as f32 * scale, h as f32 * scale);
        let r = ui.add(egui::Image::new(texture).fit_to_exact_size(size).sense(egui::Sense::click_and_drag()));
        let at = r.interact_pointer_pos().map(|p| {
            let x = ((p.x - r.rect.min.x) / scale).clamp(0.0, w as f32 - 1.0) as usize;
            let y = ((p.y - r.rect.min.y) / scale).clamp(0.0, h as f32 - 1.0) as usize;
            (x, y)
        });
        let down = r.is_pointer_button_down_on();
        match (down, at, self.pressed) {
            (true, Some((x, y)), None) => {
                self.send(Request::Touch(x, y));
                self.pressed = Some((x, y, Instant::now()));
            }
            (true, Some((x, y)), Some((px, py, t))) => {
                // dragging: a new position now and then, not for every pixel
                if (x.abs_diff(px) > 3 || y.abs_diff(py) > 3) && t.elapsed() > Duration::from_millis(80) {
                    self.send(Request::Touch(x, y));
                    self.pressed = Some((x, y, Instant::now()));
                }
            }
            (false, _, Some((_, _, t))) => {
                // the firmware looks at the touch only now and then: a very short tap would be missed
                let held = t.elapsed();
                if held < Duration::from_millis(250) {
                    std::thread::sleep(Duration::from_millis(250) - held);
                }
                self.send(Request::Release);
                self.send(Request::Capture);
                self.pressed = None;
            }
            _ => {}
        }
    }

    fn run_command(&mut self, command: &str) {
        let command = command.trim();
        if command.is_empty() || !self.connected() {
            return;
        }
        if self.console_history.last().map(String::as_str) != Some(command) {
            self.console_history.push(command.to_string());
        }
        self.history_at = self.console_history.len();
        self.send(Request::Command(command.to_string()));
    }

    fn console(&mut self, ui: &mut egui::Ui) {
        card(ui, "Command", |ui| {
            ui.horizontal(|ui| {
                ui.label("Command");
                let r = ui.add(egui::TextEdit::singleline(&mut self.console_input).desired_width(360.0).font(egui::TextStyle::Monospace));
                if r.has_focus() && !self.console_history.is_empty() {
                    let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
                    if up && self.history_at > 0 {
                        self.history_at -= 1;
                        self.console_input = self.console_history[self.history_at].clone();
                    }
                    if down && self.history_at < self.console_history.len() {
                        self.history_at += 1;
                        self.console_input = self.console_history.get(self.history_at).cloned().unwrap_or_default();
                    }
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Send").clicked() || enter {
                    let command = std::mem::take(&mut self.console_input);
                    self.run_command(&command);
                    r.request_focus();
                }
                if ui.button("Clear").clicked() {
                    self.console.clear();
                }
                if ui.button("Save").clicked() {
                    let text: String = self.console.iter().map(|(c, t)| format!("ch> {c}\n{t}\n")).collect();
                    self.save(&format!("console_{}.txt", timestamp()), |p| std::fs::write(p, text).map_err(|e| e.to_string()));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Macros");
                for i in 0..4 {
                    let r = ui.button(&self.macros[i].0).on_hover_text("Click to send its commands, right click to change it");
                    if r.clicked() {
                        let lines: Vec<String> =
                            self.macros[i].1.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';')).map(String::from).collect();
                        for l in lines {
                            self.run_command(&l);
                        }
                    }
                    if r.secondary_clicked() {
                        self.macro_edit = Some(i);
                    }
                }
            });
            ui.label(RichText::new("Up and Down bring back earlier commands. Commands that send binary data (capture, scanraw, audio) are not for this box.").weak().small());
            ui.label(RichText::new("Commands act at once and are not checked: \"output on\" transmits, \"clearconfig\", \"leveloffset\" and \"correction\" change the calibration, \"reset dfu\" waits for new firmware. Type \"help\" for the list.").small().color(TIP));
        });
        card(ui, "Answers", |ui| {
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for (command, text) in &self.console {
                ui.label(RichText::new(format!("ch> {command}")).monospace().color(Color32::from_rgb(255, 200, 0)));
                if !text.is_empty() {
                    ui.label(RichText::new(text).monospace());
                }
            }
        });
        });
    }


    fn device(&mut self, ui: &mut egui::Ui) {
        let Some(version) = self.connection.as_ref().map(|c| c.version.clone()) else {
            ui.centered_and_justified(|ui| ui.label("Connect to a tinySA to see what it is"));
            return;
        };
        ui.set_max_width(980.0);
        card(ui, "This tinySA", |ui| {
            ui.label(RichText::new(version).size(19.0).strong());
            ui.label(RichText::new(&self.info).monospace().color(DIM));
            ui.horizontal(|ui| {
                if ui.button("Set its clock to this computer's time").clicked() {
                    self.send(Request::Run(vec![clock_command()]));
                    self.status = "Clock set".into();
                }
                if ui.button("Save config").on_hover_text("Stores the tinySA's configuration (calibration, level offsets, touch) in its flash memory").clicked() {
                    self.send(Request::Run(vec!["saveconfig".into()]));
                    self.status = "Configuration saved in the tinySA".into();
                }
            });
        });
        card(ui, "Safe use and limits", |ui| {
            for t in SAFE_USE {
                ui.label(RichText::new(format!("- {t}")).color(TIP));
            }
            if self.connection.as_ref().is_some_and(|c| c.ultra()) {
                ui.add_space(4.0);
                ui.label(note(match self.ultra {
                    Some(true) => "Ultra mode is enabled: 0 to 800 MHz with the input filter, above it to 6 GHz calibrated and to 12 GHz uncalibrated. Its limits are on the Spectrum tab.",
                    Some(false) => "Ultra mode is disabled: 0 to 800 MHz. Enable it on the Spectrum tab.",
                    None => "This firmware does not say whether Ultra mode is enabled. The Spectrum tab can enable it.",
                }));
                ui.label(note("Smallest filter 200 Hz. Below 100 kHz the sensitivity drops. The tinySA's processor shows at 48 MHz and its multiples, more with an antenna close by."));
            }
        });
        card(ui, "Battery", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.battery.map(|v| format!("{v:.2} V")).unwrap_or("-".into())).size(26.0).strong().color(ACCENT));
                ui.label(note("Read every 6 seconds while connected (not while the radio plays)."));
                if ui.small_button("Clear").clicked() {
                    self.battery_log.clear();
                }
            });
            Plot::new("battery")
                .height(260.0)
                .allow_scroll(false)
                .x_axis_label("minutes")
                .include_y(3.3)
                .include_y(4.3)
                .include_x(0.0)
                .include_x(1.0)
                .show(ui, |p| p.line(Line::new(PlotPoints::from(self.battery_log.clone())).color(ACCENT).width(2.0_f32)));
        });
    }

    /// A question in the middle of the window. Returns Some(true) for yes, Some(false) for no.
    fn ask(ctx: &egui::Context, title: &str, lines: &[&str], yes: &str, no: Option<&str>) -> Option<bool> {
        let mut answer = None;
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_width(560.0);
            for l in lines {
                ui.label(format!("- {l}"));
                ui.add_space(2.0);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(big_button(yes, 14.0, ACCENT_DARK, egui::vec2(0.0, 30.0))).clicked() {
                    answer = Some(true);
                }
                if let Some(no) = no {
                    if ui.add(egui::Button::new(no).min_size(egui::vec2(0.0, 30.0))).clicked() {
                        answer = Some(false);
                    }
                }
            });
        });
        answer
    }

    fn questions(&mut self, ctx: &egui::Context) {
        if !self.safety_seen {
            if Self::ask(ctx, "Before you connect anything", SAFE_USE, "I have read this", None).is_some() {
                self.safety_seen = true;
                self.store_settings();
            }
            return;
        }
        if let Some(range) = self.ultra_ask {
            match Self::ask(ctx, "Enable Ultra mode?", ULTRA_TERMS, "I understand, enable Ultra mode", Some("Cancel")) {
                Some(true) => {
                    self.send(Request::SetUltra(true));
                    self.ultra = Some(true);
                    self.status = "Ultra mode is enabled and saved on the tinySA".into();
                    if let Some((a, b)) = range {
                        (self.start_mhz, self.stop_mhz) = (a, b);
                    }
                    self.ultra_ask = None;
                }
                Some(false) => self.ultra_ask = None,
                None => {}
            }
        }
        if self.rf_ask {
            match Self::ask(ctx, "Switch the RF output on?", RF_CHECKS, "Checked, switch it on", Some("Cancel")) {
                Some(true) => {
                    self.rf_confirmed = true; // asked once for every connection
                    self.gen_rf = self.generating;
                    self.rf_ask = false;
                }
                Some(false) => self.rf_ask = false,
                None => {}
            }
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        self.questions(ctx);
        if let Some((i, mut path)) = self.load_memory.take() {
            let mut keep = true;
            egui::Window::new(format!("Load a CSV file into M{}", i + 1)).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label("Path of the file (frequency in Hz and level in dBm in the first two columns):");
                ui.add(egui::TextEdit::singleline(&mut path).desired_width(520.0));
                ui.horizontal(|ui| {
                    if ui.button("Load").clicked() {
                        let loaded = std::fs::read_to_string(path.trim())
                            .map_err(|e| e.to_string())
                            .and_then(|t| Trace::from_csv(&t).ok_or("no rows of frequency and level in it".to_string()));
                        match loaded {
                            Ok(t) => {
                                self.store_memory(i, Some(t));
                                self.status = format!("Loaded into M{}", i + 1);
                                keep = false;
                            }
                            Err(e) => self.status = format!("Could not load {path}: {e}"),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.load_memory = Some((i, path));
            }
        }
        if let Some(mut path) = self.replay_path.take() {
            let mut keep = true;
            egui::Window::new("Open a recording").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label("Folder with the recorded sweeps:");
                ui.add(egui::TextEdit::singleline(&mut path).desired_width(520.0));
                ui.horizontal(|ui| {
                    if ui.button("Open").clicked() {
                        self.replay_load(&path);
                        keep = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.replay_path = Some(path);
            }
        }
        if let Some(mut name) = self.own_band_name.take() {
            let mut keep = true;
            egui::Window::new("Keep this range as a band").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(format!("{} to {} MHz. Its name (11 plain characters show on the tinySA):", self.start_mhz, self.stop_mhz));
                ui.text_edit_singleline(&mut name);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!name.trim().is_empty(), egui::Button::new("Keep")).clicked() {
                        self.own_bands.push((self.start_mhz, self.stop_mhz, station_name(&name)));
                        self.store_settings();
                        keep = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.own_band_name = Some(name);
            }
        }
        if let Some(i) = self.macro_edit {
            let mut keep = true;
            egui::Window::new(format!("Macro {}", i + 1)).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut self.macros[i].0);
                });
                ui.label("Commands, one a line. Lines that start with # or ; are comments.");
                ui.add(egui::TextEdit::multiline(&mut self.macros[i].1).desired_rows(8).desired_width(420.0).font(egui::TextStyle::Monospace));
                if ui.button("Done").clicked() {
                    keep = false;
                }
            });
            if !keep {
                self.macro_edit = None;
                self.store_settings();
            }
        }
    }

    fn take_screenshot(&mut self, ctx: &egui::Context) {
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            let (w, h) = (image.width() as u32, image.height() as u32);
            self.save(&format!("window_{}.png", timestamp()), |p| image::save_buffer(p, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string()));
        }
        if self.screenshot_wanted {
            self.screenshot_wanted = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take_events(ctx);
        self.take_screenshot(ctx);
        if self.tab == Tab::Spectrum {
            self.spectrum_keys(ctx);
        }
        if self.tab != Tab::Generator {
            self.gen_hold = false;
        }
        let bar = egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(12.0, 7.0));
        egui::TopBottomPanel::top("top").frame(bar).show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status").frame(bar.inner_margin(egui::Margin::symmetric(12.0, 5.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status).color(DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(note(&format!("Files: {}", self.save_dir.display())));
                    if let Some(v) = self.battery {
                        chip(ui, &format!("Battery {v:.2} V"), if v < 3.5 { RED } else { GREEN });
                    }
                    if let (Tab::Spectrum, Some(s)) = (self.tab, &self.sweep) {
                        let step = (s.stop - s.start) as f64 / s.dbm.len() as f64;
                        let speed = if self.sweep_took > Duration::ZERO { s.dbm.len() as f32 / self.sweep_took.as_secs_f32() } else { 0.0 };
                        let step = if step >= 1e6 {
                            format!("{:.3} MHz", step / 1e6)
                        } else if step >= 1e3 {
                            format!("{:.3} kHz", step / 1e3)
                        } else {
                            format!("{step:.0} Hz")
                        };
                        if self.avg_n > 1 {
                            chip(ui, &format!("Avg {}/{}", self.history.len().min(self.avg_n), self.avg_n), ACCENT);
                        }
                        chip(ui, &format!("{speed:.0} points/s"), ACCENT);
                        chip(ui, &format!("Sweeps {}", self.sweep_count), ACCENT);
                        chip(ui, &format!("Step {step}"), ACCENT);
                    }
                    if self.tab == Tab::Spectrum && !self.generating && self.stop_mhz > tips::ULTRA_START && self.connection.as_ref().is_some_and(|c| c.ultra()) {
                        let text = if self.spur == Spur::Off { "Ultra mode, spur removal off" } else { "Ultra mode" };
                        chip(ui, text, TIP);
                    }
                    if self.limit_on && self.sweep.as_ref().is_some_and(|s| s.dbm.iter().any(|&v| v as f64 > self.limit_dbm)) {
                        chip(ui, "OVER THE LIMIT", RED);
                    }
                    if self.alert_on {
                        chip(ui, if self.alert_active { "ALERT" } else { "Watching" }, if self.alert_active { RED } else { ACCENT });
                    }
                    if self.replay.is_some() {
                        chip(ui, "Replay", TIP);
                    }
                    if self.recording.is_some() {
                        chip(ui, "Recording", RED);
                    }
                    if self.generating {
                        chip(ui, if self.gen_rf { "Generator: RF ON" } else { "Generator: RF off" }, if self.gen_rf { RED } else { TIP });
                    }
                    if self.radio_playing {
                        chip(ui, "Radio playing", GREEN);
                    }
                });
            });
        });
        let side = egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::same(8.0));
        if self.tab == Tab::Spectrum {
            egui::SidePanel::left("controls").resizable(false).exact_width(326.0).frame(side).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });
            if !self.generating {
                egui::TopBottomPanel::bottom("markers").resizable(false).exact_height(226.0).frame(side.inner_margin(egui::Margin::symmetric(12.0, 8.0))).show(ctx, |ui| self.markers_panel(ui));
            }
        }
        let page = egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(10.0));
        egui::CentralPanel::default().frame(page).show(ctx, |ui| match self.tab {
            Tab::Spectrum => self.spectrum(ui),
            Tab::Screen => self.screen(ui),
            Tab::Console => self.console(ui),
            Tab::Generator => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.generator(ui));
            }
            Tab::Radio => {
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| self.radio(ui));
            }
            Tab::Decode => {
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| self.decode(ui));
            }
            Tab::Device => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.device(ui));
            }
        });
        self.windows(ctx);
        self.sync();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.generating {
            self.send(Request::Run(vec!["output off".into()])); // never leave the RF on behind a closed window
            std::thread::sleep(Duration::from_millis(300));
        }
        self.store_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_are_the_strong_local_maxima() {
        let mut v = vec![-100.0f32; 100];
        v[20] = -50.0;
        v[21] = -60.0;
        v[70] = -40.0;
        v[90] = -95.0; // not 10 dB above the floor
        assert_eq!(find_peaks(&v, 5), vec![70, 20]);
        assert_eq!(find_peaks(&v, 1), vec![70]);
        assert!(find_peaks(&vec![-100.0; 100], 5).is_empty());
    }

    #[test]
    fn peak_between_two_points() {
        // a parabola with its top at 10.3
        let v: Vec<f32> = (0..20).map(|i| -50.0 - (i as f32 - 10.3).powi(2)).collect();
        let (i, level) = interpolated_peak(&v).unwrap();
        assert!((i - 10.3).abs() < 0.01, "{i}");
        assert!((level + 50.0).abs() < 0.01, "{level}");
        assert_eq!(interpolated_peak(&[1.0, 0.0, 0.0]).unwrap().0, 0.0);
    }

    #[test]
    fn average_is_of_power() {
        let h: VecDeque<Vec<f32>> = VecDeque::from(vec![vec![-10.0], vec![-20.0], vec![-90.0]]);
        // (0.1 + 0.01) / 2 mW = -12.6 dBm, not -15
        assert!((power_average(&h, 2)[0] + 12.596).abs() < 0.01);
        assert!((power_average(&h, 1)[0] + 10.0).abs() < 0.001);
    }

    #[test]
    fn trace_axis_and_csv() {
        let t = Trace { start: 100_000_000, stop: 200_000_000, dbm: (0..100).map(|i| -(i as f32)).collect() };
        assert_eq!(t.mhz(50), 150.0);
        assert_eq!(t.index(150.0), 50);
        assert_eq!(t.index(10.0), 0);
        assert_eq!(t.index(999.0), 99);
        let back = Trace::from_csv(&t.csv("my name")).unwrap();
        assert_eq!((back.start, back.stop, back.dbm.len()), (100_000_000, 200_000_000, 100));
        assert_eq!(back.dbm[7], -7.0);
        // other files use semicolons and have no header
        assert_eq!(Trace::from_csv("100;-50\n200;-60\n300;-70\n").unwrap().dbm, vec![-50.0, -60.0, -70.0]);
        assert!(Trace::from_csv("nothing here").is_none());
    }

    #[test]
    fn band_commands_are_what_the_firmware_takes() {
        let c = band_commands(&[(433.0, 435.0, "My remotes here".into()), (0.5, 1.7, "".into())]);
        assert_eq!(c, vec!["band clear", "band add 433000000 435000000 My_remotes", "band add 500000 1700000 band", "band save"]);
    }

    #[test]
    fn station_commands_are_what_the_firmware_takes() {
        let s = vec![
            Station { mhz: 88.5, mode: RadioMode::Fm, name: "KUT Austin".into() },
            Station { mhz: 1.01, mode: RadioMode::Am, name: "Señal;| weird name that is far too long".into() },
            Station { mhz: 162.55, mode: RadioMode::Nfm, name: "".into() },
        ];
        assert_eq!(
            station_commands(&s),
            vec!["station clear", "station add 88500000 fm KUT_Austin", "station add 1010000 am Seal_weird_nam", "station add 162550000 nfm -", "station save"]
        );
    }

    #[test]
    fn clock_and_timestamp() {
        assert_eq!(clock_command_for(2026, 12, 12, 18, 30, 15), "time b 0x261212 0x183015");
        assert_eq!(civil(1_797_100_215), (2026, 12, 12, 18, 30, 15));
        assert_eq!(timestamp().len(), 17);
    }

    #[test]
    fn audible_bands() {
        assert_eq!(audible(98.2056).map(|a| ((a.0 * 1e4).round(), a.1, a.2)), Some((982000.0, RadioMode::Fm, "FM broadcast")));
        assert_eq!(audible(1.0123).map(|a| ((a.0 * 1e4).round(), a.1)), Some((10100.0, RadioMode::Am)));
        assert_eq!(audible(162.547).map(|a| ((a.0 * 1e4).round(), a.1, a.2)), Some((1625500.0, RadioMode::Nfm, "weather radio")));
        assert_eq!(audible(121.49).map(|a| ((a.0 * 1e4).round(), a.1)), Some((1215000.0, RadioMode::Am)));
        assert!(audible(433.92).is_some());
        assert!(audible(2440.0).is_none());
        assert!(audible(300.0).is_none());
    }

    #[test]
    fn heat_ends() {
        assert_eq!(heat(0.0), [5, 5, 40]);
        assert_eq!(heat(1.0), [255, 40, 30]);
        assert_eq!(heat(7.0), [255, 40, 30]);
    }
}
