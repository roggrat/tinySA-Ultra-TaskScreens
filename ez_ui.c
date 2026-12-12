/*
 * Task screens for the tinySA Ultra: a home menu in front of the stock user interface.
 *
 * This file is included at the end of ui.c (and by sim/ez_sim.c on a PC), it is not
 * compiled on its own. Nothing of the stock firmware is removed: HOME -> FULL ANALYZER
 * gives the unchanged stock screens, MODE -> Home screen comes back here.
 *
 * While ez_screen != 0 the stock drawing is silent (UI_OFF in nanovna.h) and the sweep
 * thread calls ez_run() instead of ui_process() and draw_all().
 */

uint8_t ez_screen = 0;                    // 0: the stock user interface owns the screen

enum { EZ_STOCK = 0, EZ_HOME, EZ_TXWARN, EZ_TX, EZ_SCAN, EZ_HUNT, EZ_GEN, EZ_ABOUT, EZ_KEYPAD, EZ_RADIO, EZ_ULTRA, EZ_SAFE, EZ_DECODE };
enum { EZ_KP_HUNT_F = 0, EZ_KP_GEN_F, EZ_KP_GEN_L, EZ_KP_RADIO_F, EZ_KP_DEC_F };

#define EZ_BG      RGB565( 14, 18, 26)
#define EZ_PANEL   RGB565( 34, 42, 58)
#define EZ_BAR     RGB565(  0, 84,150)
#define EZ_BTN     RGB565( 52, 66, 92)
#define EZ_TEXT    RGB565(255,255,255)
#define EZ_DIM     RGB565(160,170,185)
#define EZ_ACC     RGB565(255,200,  0)
#define EZ_GOOD    RGB565( 30,170, 70)
#define EZ_BAD     RGB565(220, 40, 40)
#define EZ_TRACE   RGB565( 80,190,255)
#define EZ_GRID    RGB565( 70, 82,100)

#define EZ_TITLE_H 30
#define EZ_PX      15                     // spectrum plot: left edge and width
#define EZ_PW      450
#define EZ_HIST_N  220

typedef struct { const char *name; uint32_t lo, hi; uint8_t tx; } ez_band_t;   // kHz
static const ez_band_t ez_bands[] = {
  {"160m",        1800,    2000, 1}, {"80m",         3500,    4000, 1},
  {"60m",         5330,    5410, 1}, {"40m",         7000,    7300, 1},
  {"30m",        10100,   10150, 1}, {"20m",        14000,   14350, 1},
  {"17m",        18068,   18168, 1}, {"15m",        21000,   21450, 1},
  {"12m",        24890,   24990, 1}, {"CB",         26965,   27405, 1},
  {"10m",        28000,   29700, 1}, {"6m",         50000,   54000, 1},
  {"FM radio",   87500,  108000, 0}, {"Airband",   118000,  137000, 0},
  {"2m",        144000,  148000, 1}, {"Marine",    156000,  162600, 1},
  {"1.25m",     222000,  225000, 1}, {"70cm",      420000,  450000, 1},
  {"GMRS/FRS",  462500,  467750, 1}, {"LoRa 868",  863000,  870000, 1},
  {"33cm/915",  902000,  928000, 1}, {"23cm",     1240000, 1300000, 1},
  {"2.4 GHz",  2400000, 2500000, 0}, {"HF all",      1000,   30000, 0},
  {"VHF/UHF",    30000,  800000, 0},
  // Ultra mode only
  {"ADS-B 1090", 1080000, 1100000, 0}, {"GPS L1",   1565000, 1586000, 0},
  {"5 GHz WiFi", 5150000, 5850000, 0}, {"0.8-5.3 GHz", 800000, 5300000, 0},
};
#define EZ_ULTRA_KHZ 800000                 // above this the input filter is bypassed: Ultra mode
#define EZ_FIXED ((int)(sizeof ez_bands / sizeof ez_bands[0]))
// Bands of the user's own, sent from the PC with the band command and kept on the SD card
ez_custom_t ez_custom[EZ_CUSTOM];
uint8_t ez_custom_count;
#define EZ_BANDS (EZ_FIXED + ez_custom_count)

static const ez_band_t *ez_b(int i)
{
  static ez_band_t own;
  if (i < EZ_FIXED) return &ez_bands[i];
  if (i >= EZ_BANDS) return &ez_bands[0];
  own.name = ez_custom[i - EZ_FIXED].name;
  own.lo = ez_custom[i - EZ_FIXED].lo;
  own.hi = ez_custom[i - EZ_FIXED].hi;
  own.tx = 0;
  return &own;
}

static const uint16_t ez_steps[] = {1, 10, 100, 1000, 10000};          // kHz
static const uint16_t ez_wins[]  = {30, 300, 3000};                     // kHz
static const uint8_t  ez_atts[]  = {0, 10, 20, 30, 40, 50, 60};         // dB

static struct {
  uint8_t sel, band, txband, att, step, win, redraw, top_set;
  uint8_t kp_kind, kp_len, back, stale;
  uint8_t rband, rmode, rfine, rvol;
  uint8_t nospur, info_back, nfound, maxhold;
  int8_t  held[EZ_PW];                    // band scan, max hold: the highest level of every column, dBm
  freq_t  found[4];                       // band scan: the signals in the list
  int8_t  seek;
  freq_t  radio_f;
  char    kp_buf[13];
  int16_t top;                            // band scan: level of the top of the plot
  freq_t  hunt_f, gen_f;
  float   hold, saved_gain;
  uint8_t hist_n;
  int8_t  hist[EZ_HIST_N];
} ez = { .band = 14, .txband = 5, .att = 4, .step = 2, .win = 1, .hunt_f = 146520000, .rband = 1, .rmode = 1, .rvol = 2, .radio_f = 87500000 };

static char ez_buf[64];

//------------------------------------------------------------------ drawing
static int ez_fh(int font) { return font == 0 ? bFONT_GET_HEIGHT : font == 1 ? wFONT_GET_HEIGHT : wFONT_GET_HEIGHT * font; }

static int ez_tw(int font, const char *s)
{
  int w = 0;
  while (*s) {
    uint8_t ch = *s++;
    if (font == 0) w += bFONT_GET_WIDTH(ch);
    else w += wFONT_GET_WIDTH(ch) * (font > 1 ? font : 1);
  }
  return w;
}

static void ez_fill(int x, int y, int w, int h, uint16_t c)
{
  if (w <= 0 || h <= 0) return;
  background_color = c;
  ili9341_fill(x, y, w, h);
}

// font 0: 7x11 bold, 1: 10x14, 2 and 3: 10x14 enlarged. Returns the x after the text.
static int ez_text(int font, const char *s, int x, int y, uint16_t fg, uint16_t bg)
{
  foreground_color = fg;
  background_color = bg;
  if (font == 0)      ili9341_drawstring_7x13(s, x, y);
  else if (font == 1) ili9341_drawstring_10x14(s, x, y);
  else                ili9341_drawstring_size(s, x, y, font, LCD_WIDTH);
  return x + ez_tw(font, s);
}

static void ez_ctext(int font, const char *s, int cx, int y, uint16_t fg, uint16_t bg)
{
  ez_text(font, s, cx - ez_tw(font, s) / 2, y, fg, bg);
}

// Text in a field of fixed width: the rest of the field is cleared, so a value can be redrawn in place
static void ez_field(int font, const char *s, int x, int y, int w, uint16_t fg, uint16_t bg)
{
  int e = ez_text(font, s, x, y, fg, bg) + (font == 1 ? 2 : 0);
  ez_fill(e, y, x + w - e, ez_fh(font), bg);
}

static void ez_btn(int x, int y, int w, int h, const char *label, uint16_t bg)
{
  ez_fill(x, y, w, h, bg);
  ez_ctext(1, label, x + w / 2, y + (h - wFONT_GET_HEIGHT) / 2, EZ_TEXT, bg);
}

#define EZ_IN(px, py, x, y, w, h) ((px) >= (x) && (px) < (x) + (w) && (py) >= (y) && (py) < (y) + (h))

static void ez_title(const char *t)
{
  ez_fill(0, 0, LCD_WIDTH, EZ_TITLE_H, EZ_BAR);
  if (ez_screen == EZ_HOME)
    ez_text(1, "Safety, About", 8, 8, EZ_TEXT, EZ_BAR);
  else if (ez_screen != EZ_KEYPAD)
    ez_text(1, S_LARROW " HOME", 8, 8, EZ_TEXT, EZ_BAR);
  ez_ctext(1, t, LCD_WIDTH / 2, 8, EZ_TEXT, EZ_BAR);
  int mv = adc_vbat_read();
  int pct = (mv - 3300) / 9;              // 3.3 V empty, 4.2 V full
  if (pct < 0) pct = 0;
  if (pct > 100) pct = 100;
  plot_printf(ez_buf, sizeof ez_buf, "%d%%", pct);
  ez_text(0, ez_buf, LCD_WIDTH - 8 - ez_tw(0, ez_buf), 10, pct < 15 ? EZ_ACC : EZ_TEXT, EZ_BAR);
}

static void ez_clear(const char *t)
{
  ez_fill(0, EZ_TITLE_H, LCD_WIDTH, LCD_HEIGHT - EZ_TITLE_H, EZ_BG);
  ez_title(t);
}

// "146.520 MHz", with 6 decimals when fine is set
static void ez_fmt_freq(char *b, int size, freq_t f, bool fine)
{
  uint32_t mhz = f / 1000000;
  uint32_t rest = f % 1000000;
  if (fine) plot_printf(b, size, "%u.%06u MHz", mhz, rest);
  else      plot_printf(b, size, "%u.%03u MHz", mhz, (rest + 500) / 1000 > 999 ? 999 : (rest + 500) / 1000);
}

//------------------------------------------------------------------ measurement helpers
static freq_t ez_khz(uint32_t k) { return (freq_t)k * 1000; }

static void ez_analyze(freq_t start, freq_t stop, bool defaults)
{
  if (defaults || setting.mode != M_LOW)
    reset_settings(M_LOW);
  set_sweep_frequency(ST_START, start);
  set_sweep_frequency(ST_STOP, stop);
  dirty = true;
  ez.stale = 1;                           // a sweep finished before this change is not shown
  resume_sweep();
}

static bool ez_band_ok(int i, bool tx)
{
  if (tx && !ez_b(i)->tx) return false;
  return ez_khz(ez_b(i)->hi) <= maxFreq && ez_khz(ez_b(i)->lo) >= minFreq;
}

static int ez_band_step(int i, int dir, bool tx)
{
  for (int n = 0; n < EZ_BANDS; n++) {
    i += dir;
    if (i < 0) i = EZ_BANDS - 1;
    if (i >= EZ_BANDS) i = 0;
    if (ez_band_ok(i, tx)) break;
  }
  return i;
}

static int ez_freq_index(freq_t f)
{
  freq_t f0 = getFrequency(0), f1 = getFrequency(sweep_points - 1);
  if (f <= f0 || f1 <= f0) return 0;
  if (f >= f1) return sweep_points - 1;
  return (int)((f - f0) * (sweep_points - 1) / (f1 - f0));
}

static int ez_max_index(int from, int to)
{
  int best = from;
  if (from < 0) from = 0;
  if (to > sweep_points - 1) to = sweep_points - 1;
  if (best < from) best = from;
  for (int i = from; i <= to; i++)
    if (actual_t[i] > actual_t[best]) best = i;
  return best;
}

static float ez_mean(void)
{
  float sum = 0;
  for (int i = 0; i < sweep_points; i++) sum += actual_t[i];
  return sum / sweep_points;
}

//------------------------------------------------------------------ home
static const char * const ez_home_text[7][3] = {
  {"Transmitter", "Check",     "power and harmonics"},
  {"Band",        "Scan",      "strongest signals"},
  {"Signal",      "Hunt",      "level meter"},
  {"Signal",      "Generator", "frequency and level"},
  {"Full",        "Analyzer",  "all stock functions"},
  {"Radio",       "",          "listen to AM and FM"},
  {"Decode",      "",          "sensors, Morse, APRS"},
};

static void ez_home_tile(int i)
{
  int x = 8 + (i % 3) * 157, y = 40 + (i / 3) * 139, w = 150, h = 132;
  uint16_t bg = i == 4 ? EZ_BTN : EZ_PANEL;
  if (i >= 5) {                           // Radio and Decode share the last place
    x = 322; y = 179 + (i - 5) * 68; h = 64;
    ez_fill(x, y, w, h, i == ez.sel ? EZ_ACC : bg);
    ez_fill(x + 3, y + 3, w - 6, h - 6, bg);
    ez_ctext(1, ez_home_text[i][0], x + w / 2, y + 12, EZ_TEXT, bg);
    ez_ctext(0, ez_home_text[i][2], x + w / 2, y + 40, EZ_DIM, bg);
    return;
  }
  ez_fill(x, y, w, h, i == ez.sel ? EZ_ACC : bg);
  ez_fill(x + 3, y + 3, w - 6, h - 6, bg);
  ez_ctext(1, ez_home_text[i][0], x + w / 2, y + 30, EZ_TEXT, bg);
  ez_ctext(1, ez_home_text[i][1], x + w / 2, y + 52, EZ_TEXT, bg);
  ez_ctext(0, ez_home_text[i][2], x + w / 2, y + 88, EZ_DIM, bg);
}

static void ez_home_draw(void)
{
  ez_clear("tinySA Ultra");
  for (int i = 0; i < 7; i++) ez_home_tile(i);
}

//------------------------------------------------------------------ band scan
#define EZ_SCAN_Y 84
#define EZ_SCAN_H 140

static void ez_band_row(int band, const char *extra)
{
  ez_fill(0, EZ_TITLE_H, LCD_WIDTH, 38, EZ_BG);
  ez_btn(8, 34, 56, 30, S_LARROW, EZ_BTN);
  ez_btn(72, 34, 56, 30, S_RARROW, EZ_BTN);
  int x = ez_text(1, ez_b(band)->name, 140, 42, EZ_ACC, EZ_BG) + 12;
  plot_printf(ez_buf, sizeof ez_buf, "%u.%03u - %u.%03u MHz", ez_b(band)->lo / 1000, ez_b(band)->lo % 1000,
              ez_b(band)->hi / 1000, ez_b(band)->hi % 1000);
  if (!extra || x + ez_tw(0, ez_buf) < 346)
    ez_text(0, ez_buf, x, 44, EZ_DIM, EZ_BG);
  if (extra) ez_btn(352, 34, 120, 30, extra, EZ_BTN);
}

static bool ez_scan_ultra(void) { return ez_b(ez.band)->hi > EZ_ULTRA_KHZ; }

static void ez_scan_enter(bool defaults)
{
  if (ez.band >= EZ_BANDS) ez.band = 0;
  if (!ez_band_ok(ez.band, false)) ez.band = ez_band_step(ez.band, 1, false);
  ez_analyze(ez_khz(ez_b(ez.band)->lo), ez_khz(ez_b(ez.band)->hi), defaults);
  if (ez.nospur && ez_scan_ultra()) set_spur(S_OFF);     // for use with a band filter: fast, mirrors stay
  ez.top_set = 0;
  ez.nfound = 0;
  memset(ez.held, -128, sizeof ez.held);
}

// One line of advice under the list: the level at the input first, then what Ultra mode costs
static void ez_scan_advice(int peak)
{
  const char *t = "Tap a signal in the list to hunt it. Tap the plot: max hold on or off.";
  uint16_t c = EZ_DIM;
  if (peak >= 0)        { t = "TOO STRONG: disconnect or add attenuation. +6 dBm destroys the input."; c = EZ_BAD; }
  else if (peak > -25)  { t = "Strong signal: add attenuation, best under -25 dBm. False signals show."; c = EZ_ACC; }
  else if (ez_scan_ultra()) {
    t = ez.nospur ? "Ultra, spur removal off: mirrors show without a band filter."
                  : "Ultra: slow. Bursts and signals wider than 600 kHz can be missed or false.";
    c = EZ_ACC;
  }
  ez_field(0, t, 8, 306, 464, c, EZ_BG);
}

static void ez_scan_row(void) { ez_band_row(ez.band, config.ultra ? "ULTRA ON" : "ULTRA OFF"); }

static void ez_scan_draw(void)
{
  ez_clear("Band Scan");
  ez_scan_row();
  ez_scan_advice(-100);
  ez_fill(EZ_PX, EZ_SCAN_Y, EZ_PW, EZ_SCAN_H, EZ_PANEL);
  ez_ctext(1, "Scanning...", LCD_WIDTH / 2, EZ_SCAN_Y + 60, EZ_DIM, EZ_PANEL);
}

static void ez_scan_update(void)
{
  int n = sweep_points;
  if (n < 2) return;
  float mean = ez_mean();
  int mx = ez_max_index(0, n - 1);
  int peak = (int)actual_t[mx];
  // Top of the plot in steps of 10 dB, moved only when the strongest signal leaves a 30 dB window
  if (!ez.top_set || peak > ez.top - 3 || peak < ez.top - 33) {
    int t = peak + 5;
    ez.top = (t / 10) * 10 + (t > 0 ? 10 : 0);
    if (ez.top < -50) ez.top = -50;
    ez.top_set = 1;
  }
  const float range = 80;
  for (int x = 0; x < EZ_PW; x++) {
    float v = actual_t[x * n / EZ_PW];
    int bar = (int)((v - (ez.top - range)) * EZ_SCAN_H / range);
    if (bar < 0) bar = 0;
    if (bar > EZ_SCAN_H) bar = EZ_SCAN_H;
    ez_fill(EZ_PX + x, EZ_SCAN_Y, 1, EZ_SCAN_H - bar, EZ_PANEL);
    ez_fill(EZ_PX + x, EZ_SCAN_Y + EZ_SCAN_H - bar, 1, bar, EZ_TRACE);
    if (ez.maxhold) {                     // the highest level seen: catches what comes and goes
      int8_t now = v < -127 ? -127 : v > 20 ? 20 : (int8_t)v;
      if (now > ez.held[x]) ez.held[x] = now;
      int hb = (int)((ez.held[x] - (ez.top - range)) * EZ_SCAN_H / range);
      if (hb > bar && hb < EZ_SCAN_H) ez_fill(EZ_PX + x, EZ_SCAN_Y + EZ_SCAN_H - hb, 1, 2, EZ_ACC);
    }
  }
  if (ez.maxhold) ez_text(0, "MAX HOLD", EZ_PX + EZ_PW - 62, EZ_SCAN_Y + 3, EZ_ACC, EZ_PANEL);
  // Wi-Fi: where the channels are
  uint32_t blo = ez_b(ez.band)->lo, bw = ez_b(ez.band)->hi - blo;
  if (blo == 2400000 || blo == 5150000)
    for (int c = (blo == 2400000 ? 1 : 36); c <= (blo == 2400000 ? 13 : 165); c += (blo == 2400000 ? 1 : c < 64 || (c >= 100 && c < 144) || c >= 149 ? 16 : c == 64 ? 36 : 5)) {
      uint32_t f = (blo == 2400000 ? 2407000 : 5000000) + 5000 * c;
      int cx = EZ_PX + (int)((uint64_t)(f - blo) * EZ_PW / bw);
      plot_printf(ez_buf, sizeof ez_buf, "%d", c);
      ez_fill(cx, EZ_SCAN_Y + EZ_SCAN_H - 5, 1, 5, EZ_TEXT);
      ez_text(0, ez_buf, cx - ez_tw(0, ez_buf) / 2, EZ_SCAN_Y + EZ_SCAN_H - 18, EZ_TEXT, EZ_TRACE);
    }
  for (int k = 1; k < 8; k++)
    ez_fill(EZ_PX, EZ_SCAN_Y + k * EZ_SCAN_H / 8, EZ_PW, 1, EZ_GRID);
  plot_printf(ez_buf, sizeof ez_buf, "%d dBm", ez.top);
  ez_text(0, ez_buf, EZ_PX + 3, EZ_SCAN_Y + 3, EZ_TEXT, EZ_PANEL);
  plot_printf(ez_buf, sizeof ez_buf, "%d", ez.top - (int)range);
  ez_text(0, ez_buf, EZ_PX + 3, EZ_SCAN_Y + EZ_SCAN_H - 13, EZ_TEXT, EZ_PANEL);

  ez_scan_advice(peak);
  ez.nfound = 0;
  // The four strongest signals at least 10 dB above the average level, each counted once
  int16_t lo[4], hi[4];
  ez_fill(0, EZ_SCAN_Y - 14, LCD_WIDTH, 13, EZ_BG);
  for (int k = 0; k < 4; k++) {
    int best = -1;
    float bv = mean + 10;
    for (int i = 0; i < n; i++) {
      if (actual_t[i] <= bv) continue;
      int j;
      for (j = 0; j < k; j++)
        if (i >= lo[j] && i <= hi[j]) break;
      if (j < k) continue;
      best = i;
      bv = actual_t[i];
    }
    int x = 8 + (k % 2) * 236, y = EZ_SCAN_Y + EZ_SCAN_H + 12 + (k / 2) * 34;
    if (best < 0) {                       // no more signals: clear the rest of the list
      ez_fill(x - 4, y, 480 - x, 30, EZ_BG);
      if (k < 2) ez_fill(4, y + 34, 472, 30, EZ_BG);
      if (k == 0) ez_text(1, "No signal above the noise", 16, y + 8, EZ_DIM, EZ_BG);
      break;
    }
    int a = best, b = best;               // the whole signal down to 10 dB under its top is one signal
    while (a > 0 && actual_t[a - 1] > bv - 10 && actual_t[a - 1] <= actual_t[a] + 3) a--;
    while (b < n - 1 && actual_t[b + 1] > bv - 10 && actual_t[b + 1] <= actual_t[b] + 3) b++;
    lo[k] = a - 3;
    hi[k] = b + 3;
    char num[2] = {(char)('1' + k), 0};
    ez_text(0, num, EZ_PX + best * EZ_PW / n - 3, EZ_SCAN_Y - 13, EZ_ACC, EZ_BG);
    ez_fill(x, y, 232, 30, EZ_PANEL);
    int tx = ez_text(1, num, x + 8, y + 8, EZ_ACC, EZ_PANEL) + 10;
    ez.found[k] = getFrequency(best);
    ez.nfound = k + 1;
    ez_fmt_freq(ez_buf, sizeof ez_buf, ez.found[k], false);
    ez_text(1, ez_buf, tx, y + 8, EZ_TEXT, EZ_PANEL);
    plot_printf(ez_buf, sizeof ez_buf, "%.1f", bv);
    ez_text(1, ez_buf, x + 224 - ez_tw(1, ez_buf), y + 8, EZ_TEXT, EZ_PANEL);
  }
}

//------------------------------------------------------------------ transmitter check
static void ez_txwarn_draw(void)
{
  ez_clear("Transmitter Check");
  ez_fill(20, 44, 440, 34, EZ_BAD);
  ez_ctext(1, "Never connect a transmitter directly", 240, 54, EZ_TEXT, EZ_BAD);
  static const char * const t[] = {
    "The tinySA input takes very little power. Put an attenuator",
    "or a sampler between the radio and the tinySA, rated for",
    "the transmit power, so that no more than 0 dBm (1 mW)",
    "reaches the tinySA.",
    "",
    "1 W needs 40 dB, 10 W 50 dB, 100 W 60 dB, rated for the power.",
    "",
    "Set ATTEN on the next screen to the attenuation used,",
    "then key the transmitter with a plain carrier (FM, CW, AM).",
  };
  for (int i = 0; i < 9; i++)
    ez_text(0, t[i], 24, 92 + i * 16, EZ_TEXT, EZ_BG);
  ez_btn(20, 262, 280, 46, "ATTENUATOR IS IN PLACE", EZ_GOOD);
  ez_btn(316, 262, 144, 46, "BACK", EZ_BTN);
}

static void ez_tx_enter(void)
{
  if (!ez_band_ok(ez.txband, true)) ez.txband = ez_band_step(ez.txband, 1, true);
  freq_t stop = ez_khz(ez_b(ez.txband)->hi) * 21 / 4;      // past the 5th harmonic
  if (stop > maxFreq) stop = maxFreq;
  ez_analyze(ez_khz(ez_b(ez.txband)->lo) / 2, stop, true);
  set_external_gain(-(float)ez_atts[ez.att]);
}

static void ez_tx_draw(void)
{
  ez_clear("Transmitter Check");
  plot_printf(ez_buf, sizeof ez_buf, "ATTEN %d dB", ez_atts[ez.att]);
  char a[16];
  plot_printf(a, sizeof a, "%s", ez_buf);
  ez_band_row(ez.txband, a);
  ez_ctext(2, "Key the transmitter", 240, 120, EZ_DIM, EZ_BG);
  ez_text(0, "Limits: 43 dB below the carrier under 30 MHz, 60 dB above (FCC 97.307).", 8, 290, EZ_DIM, EZ_BG);
  ez_text(0, "Keep the level at the tinySA input under 0 dBm.", 8, 304, EZ_DIM, EZ_BG);
}

static void ez_tx_update(void)
{
  int n = sweep_points;
  const ez_band_t *b = ez_b(ez.txband);                       // never one of the user's own: those are not transmit bands
  float floor = ez_mean();
  int ci = ez_max_index(ez_freq_index(ez_khz(b->lo)) - 1, ez_freq_index(ez_khz(b->hi)) + 1);
  float carrier = actual_t[ci];
  float at_input = carrier + setting.external_gain;           // external gain is minus the attenuation
  if (at_input < -60 || carrier < floor + 20) {
    return;                                                    // no carrier: the last result stays on the screen
  }
  freq_t fc = getFrequency(ci);
  freq_t step = (getFrequency(n - 1) - getFrequency(0)) / (n - 1);

  ez_fill(0, 72, LCD_WIDTH, 212, EZ_BG);
  uint32_t k10 = (uint32_t)((fc + 5000) / 10000);             // the sweep is coarse: show 10 kHz
  plot_printf(ez_buf, sizeof ez_buf, "%u.%02u MHz", k10 / 100, k10 % 100);
  ez_text(2, ez_buf, 12, 74, EZ_TEXT, EZ_BG);
  float w = expf((carrier - 30.0f) * 0.2302585f);
  if (w >= 1.0f)       plot_printf(ez_buf, sizeof ez_buf, "%.1f W", w);
  else                 plot_printf(ez_buf, sizeof ez_buf, "%.1f mW", w * 1000.0f);
  ez_text(2, ez_buf, 468 - ez_tw(2, ez_buf), 74, EZ_ACC, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "%.1f dBm    at the tinySA input: %.1f dBm", carrier, at_input);
  int x = ez_text(0, ez_buf, 12, 108, EZ_DIM, EZ_BG) + 10;
  if (at_input > 0)         ez_text(0, "TOO STRONG, ADD ATTENUATION", x, 108, EZ_BAD, EZ_BG);
  else if (at_input < -45)  ez_text(0, "weak, use less attenuation", x, 108, EZ_ACC, EZ_BG);

  int verdict = 1;                                             // 1 pass, 0 fail, 2 can not tell
  float limit = fc < 30000000 ? -43.0f : -60.0f;
  static const char * const nth[] = {"2nd", "3rd", "4th", "5th"};
  for (int h = 2; h <= 5; h++) {
    int y = 126 + (h - 2) * 24;
    freq_t fh = fc * h;
    ez_text(1, nth[h - 2], 12, y + 4, EZ_TEXT, EZ_BG);
    if (fh + step > getFrequency(n - 1)) {
      ez_text(1, "out of range", 70, y + 4, EZ_DIM, EZ_BG);
      continue;
    }
    int hi = ez_freq_index(fh);
    hi = ez_max_index(hi - h - 2, hi + h + 2);                 // the carrier frequency is known to one step only
    float dbc = actual_t[hi] - carrier;
    bool in_noise = actual_t[hi] < floor + 6;
    uint32_t hk = (uint32_t)((getFrequency(hi) + 5000) / 10000);
    plot_printf(ez_buf, sizeof ez_buf, "%u.%02u MHz", hk / 100, hk % 100);
    ez_text(1, ez_buf, 70, y + 4, EZ_TEXT, EZ_BG);
    plot_printf(ez_buf, sizeof ez_buf, "%s%.1f dBc", in_noise ? "< " : "", dbc);
    ez_text(1, ez_buf, 330 - ez_tw(1, ez_buf), y + 4, EZ_TEXT, EZ_BG);
    if (dbc <= limit)       ez_btn(348, y, 120, 22, "PASS", EZ_GOOD);
    else if (in_noise)    { ez_btn(348, y, 120, 22, "IN NOISE", EZ_BTN); if (verdict == 1) verdict = 2; }
    else                  { ez_btn(348, y, 120, 22, "FAIL", EZ_BAD); verdict = 0; }
  }
  const char *v = verdict == 1 ? "HARMONICS PASS" : verdict == 0 ? "HARMONICS FAIL" : "NOT SURE: TOO LITTLE SIGNAL";
  uint16_t c = verdict == 1 ? EZ_GOOD : verdict == 0 ? EZ_BAD : EZ_BTN;
  ez_fill(12, 228, 456, 50, c);
  ez_ctext(verdict == 2 ? 1 : 2, v, 240, verdict == 2 ? 246 : 239, EZ_TEXT, c);
}

//------------------------------------------------------------------ signal hunt
static void ez_hunt_tune(void)
{
  freq_t half = ez_khz(ez_wins[ez.win]) / 2;
  if (ez.hunt_f < minFreq + half) ez.hunt_f = minFreq + half;
  if (ez.hunt_f > maxFreq - half) ez.hunt_f = maxFreq - half;
  ez_analyze(ez.hunt_f - half, ez.hunt_f + half, false);
  set_RBW(ez_wins[ez.win]);               // a tenth of the window (in 0.1 kHz): the automatic choice is far slower
  set_sweep_points(51);                   // and few points: several readings per second
  ez.hold = -200;
  ez.hist_n = 0;
}

static void ez_step_label(char *b, int size, const char *name, uint32_t khz)
{
  if (khz >= 1000) plot_printf(b, size, "%s %u MHz", name, khz / 1000);
  else             plot_printf(b, size, "%s %u kHz", name, khz);
}

static void ez_hunt_freq(void)
{
  ez_fmt_freq(ez_buf, sizeof ez_buf, ez.hunt_f, false);
  ez_field(2, ez_buf, 12, 38, 300, EZ_TEXT, EZ_BG);
}

static void ez_hunt_draw(void)
{
  ez_clear("Signal Hunt");
  ez_hunt_freq();
  ez_step_label(ez_buf, sizeof ez_buf, "STEP", ez_steps[ez.step]);
  ez_btn(328, 36, 144, 30, ez_buf, EZ_BTN);
  ez_step_label(ez_buf, sizeof ez_buf, "WINDOW", ez_wins[ez.win]);
  ez_btn(8, 74, 168, 30, ez_buf, EZ_BTN);
  ez_btn(184, 74, 140, 30, "GO TO PEAK", EZ_BTN);
  ez_btn(332, 74, 140, 30, "LISTEN", EZ_GOOD);
  ez_fill(20, 190, 440, 22, EZ_PANEL);
  ez_fill(20, 222, 440, 90, EZ_PANEL);
}

static void ez_hunt_update(void)
{
  int i = ez_max_index(0, sweep_points - 1);
  float v = actual_t[i];
  if (v > ez.hold) ez.hold = v;
  plot_printf(ez_buf, sizeof ez_buf, "%.1f dBm", v);
  ez_field(3, ez_buf, 20, 112, 440, v >= 0 ? EZ_BAD : EZ_ACC, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "hold %.1f", ez.hold);
  ez_field(1, ez_buf, 336, 164, 136, EZ_TEXT, EZ_BG);
  char f[20];
  ez_fmt_freq(f, sizeof f, getFrequency(i), false);
  plot_printf(ez_buf, sizeof ez_buf, "peak at %s", f);
  if (v >= 0)        ez_field(1, "TOO STRONG: ADD ATTENUATION", 20, 164, 310, EZ_BAD, EZ_BG);
  else if (v > -25)  ez_field(1, "strong: add attenuation", 20, 164, 310, EZ_ACC, EZ_BG);
  else               ez_field(1, ez_buf, 20, 164, 310, EZ_DIM, EZ_BG);

  // Meter, -120 to 0 dBm
  int bar = (int)((v + 120) * 440 / 120), hp = (int)((ez.hold + 120) * 440 / 120);
  if (bar < 0) bar = 0;
  if (bar > 440) bar = 440;
  if (hp < 2) hp = 2;
  if (hp > 440) hp = 440;
  ez_fill(20, 190, bar, 22, EZ_GOOD);
  ez_fill(20 + bar, 190, 440 - bar, 22, EZ_PANEL);
  ez_fill(20 + hp - 2, 190, 2, 22, EZ_TEXT);

  // History, newest at the right, scaled to what it holds (at least 20 dB)
  if (ez.hist_n == EZ_HIST_N) {
    for (int k = 1; k < EZ_HIST_N; k++) ez.hist[k - 1] = ez.hist[k];
    ez.hist_n--;
  }
  ez.hist[ez.hist_n++] = v < -127 ? -127 : v > 20 ? 20 : (int8_t)v;
  int lo = 127, hi = -127;
  for (int k = 0; k < ez.hist_n; k++) {
    if (ez.hist[k] < lo) lo = ez.hist[k];
    if (ez.hist[k] > hi) hi = ez.hist[k];
  }
  lo -= 2;
  hi += 2;
  if (hi - lo < 20) lo = hi - 20;
  for (int k = 0; k < EZ_HIST_N; k++) {
    int src = k - (EZ_HIST_N - ez.hist_n), h = 0;
    if (src >= 0) h = (ez.hist[src] - lo) * 90 / (hi - lo);
    ez_fill(20 + k * 2, 222, 2, 90 - h, EZ_PANEL);
    ez_fill(20 + k * 2, 222 + 90 - h, 2, h, EZ_TRACE);
  }
  plot_printf(ez_buf, sizeof ez_buf, "%d", hi);
  ez_text(0, ez_buf, 23, 225, EZ_TEXT, EZ_PANEL);
  plot_printf(ez_buf, sizeof ez_buf, "%d", lo);
  ez_text(0, ez_buf, 23, 298, EZ_TEXT, EZ_PANEL);
  // All power in the window: the filter is a tenth of the window and the 51 points are a fiftieth
  // apart, so every bit of power is counted five times
  float sum = 0;
  for (int k = 0; k < sweep_points; k++) sum += expf(actual_t[k] * 0.2302585f);
  plot_printf(ez_buf, sizeof ez_buf, "window power %.1f dBm", 4.3429448f * logf(sum / 5.0f));
  ez_text(0, ez_buf, 456 - ez_tw(0, ez_buf), 225, EZ_TEXT, EZ_PANEL);
}

//------------------------------------------------------------------ signal generator
static float ez_gen_level(void) { return get_level() + setting.external_gain; }

static void ez_gen_enter(void)
{
  set_mode(M_GENLOW);                     // a mode change starts with the output off
  if (ez.gen_f) set_sweep_frequency(ST_CW, ez.gen_f);
  set_level(get_level());
  resume_sweep();
}

static void ez_gen_values(void)
{
  ez.gen_f = get_sweep_frequency(ST_CENTER);
  ez_fmt_freq(ez_buf, sizeof ez_buf, ez.gen_f, true);
  ez_field(2, ez_buf, 12, 38, 456, EZ_TEXT, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "%.1f dBm", ez_gen_level());
  ez_field(2, ez_buf, 12, 78, 204, EZ_ACC, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "%d to %d dBm", (int)(level_min() + setting.external_gain),
              (int)(level_max() + setting.external_gain));
  ez_field(0, ez_buf, 220, 88, 104, EZ_DIM, EZ_BG);
  bool on = !setting.mute;
  uint16_t c = on ? EZ_BAD : EZ_PANEL;
  ez_fill(8, 162, 464, 84, c);
  ez_ctext(2, on ? "RF OUTPUT ON" : "RF OUTPUT OFF", 240, 176, EZ_TEXT, c);
  ez_ctext(0, on ? "tap or press the jog button to switch off" : "tap or press the jog button to switch on",
           240, 212, EZ_TEXT, c);
  ez_ctext(0, "This connector is also the input: nothing may send power or DC into it", 240, 228, EZ_TEXT, c);
  if (ez.gen_f > ez_khz(EZ_ULTRA_KHZ))
    ez_field(0, "Above 800 MHz: not a clean sine and the level is less exact. Use a filter.", 8, 304, 464, EZ_ACC, EZ_BG);
  else
    ez_field(0, "Tap the frequency or the level to type a value. Jog: frequency.", 8, 304, 464, EZ_DIM, EZ_BG);
}

static void ez_gen_draw(void)
{
  ez_clear("Signal Generator");
  ez_step_label(ez_buf, sizeof ez_buf, "STEP", ez_steps[ez.step]);
  ez_btn(328, 76, 144, 32, ez_buf, EZ_BTN);
  static const char * const l[] = {"-10 dB", "-1 dB", "+1 dB", "+10 dB"};
  for (int i = 0; i < 4; i++) ez_btn(8 + i * 117, 118, 113, 34, l[i], EZ_BTN);
  ez_btn(8, 258, 464, 40, "MODULATION, SWEEP, MORE ...", EZ_BTN);
  ez_gen_values();
}

static void ez_gen_set_level(float shown)
{
  set_level(shown - setting.external_gain);
  ez_gen_values();
}

static void ez_freq_jog(freq_t *f, int dir)
{
  freq_t s = ez_khz(ez_steps[ez.step]);
  if (dir > 0) *f += s;
  else *f = *f > s + minFreq ? *f - s : minFreq;
  if (*f > maxFreq) *f = maxFreq;
}

//------------------------------------------------------------------ weather radio alerts (SAME)
// US weather radio and broadcast stations announce an alert with a data burst, sent three times:
// 520.83 bits per second, a 1 is four cycles of 2083.3 Hz, a 0 is three cycles of 1562.5 Hz.
// Sixteen bytes 0xAB come first, then text: ZCZC-ORG-EEE-PSSCCC-PSSCCC+TTTT-JJJHHMM-LLLLLLLL-
// The audio loop gives 16 samples per bit. Both tones fit a whole number of times in 16 samples,
// so two correlations over the last 16 samples tell which tone is there, whatever its phase.
#define EZ_SAME_MAX 96
static const int8_t ez_sin16[16] = {0, 49, 90, 117, 127, 117, 90, 49, 0, -49, -90, -117, -127, -117, -90, -49};
static struct {
  int16_t x[16];
  uint8_t n, phase, last, synced, nbits, len, dashes;
  uint16_t reg;
  char buf[EZ_SAME_MAX];
  char msg[EZ_SAME_MAX];                  // the last alert header received whole
  uint8_t fresh, eom;
  uint32_t rate;
} ez_same;

static bool ez_same_byte(uint8_t c)
{
  if (ez_same.len < 4) {                  // ZCZC starts an alert, NNNN ends one
    if (c == 0xAB && ez_same.len == 0) return false;
    if ((c != 'Z' && c != 'C' && c != 'N') || (ez_same.len && (c == 'N') != (ez_same.buf[0] == 'N'))) goto drop;
    ez_same.buf[ez_same.len++] = c;
    if (ez_same.len == 4) {
      if (memcmp(ez_same.buf, "NNNN", 4) == 0) { ez_same.eom = ez_same.fresh = 1; goto drop_done; }
      if (memcmp(ez_same.buf, "ZCZC", 4) != 0) goto drop;
      ez_same.dashes = 0;
    }
    return false;
  }
  if (!(c == '-' || c == '+' || c == '/' || c == ' ' || (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z'))) goto drop;
  if (ez_same.len >= EZ_SAME_MAX - 1) goto drop;
  ez_same.buf[ez_same.len++] = c;
  if (c == '+') ez_same.dashes = 1;
  else if (c == '-' && ez_same.dashes && ++ez_same.dashes == 4) {      // the dash after the station name
    ez_same.buf[ez_same.len] = 0;
    memcpy(ez_same.msg, ez_same.buf, EZ_SAME_MAX);
    ez_same.eom = 0;
    ez_same.fresh = 1;
    goto drop_done;
  }
  return false;
drop_done:
  ez_same.synced = 0;
  return true;
drop:
  ez_same.synced = 0;
  return false;
}

// One audio sample; true when an alert or its end has just been received
static bool ez_same_sample(int d)
{
  d >>= 4;
  if (d > 1023) d = 1023;
  if (d < -1023) d = -1023;
  ez_same.x[ez_same.n++ & 15] = d;
  int32_t mi = 0, mq = 0, si = 0, sq = 0;
  for (int k = 0; k < 16; k++) {
    int32_t v = ez_same.x[k];
    mi += v * ez_sin16[(4 * k) & 15];
    mq += v * ez_sin16[(4 * k + 4) & 15];
    si += v * ez_sin16[(3 * k) & 15];
    sq += v * ez_sin16[(3 * k + 4) & 15];
  }
  mi >>= 8; mq >>= 8; si >>= 8; sq >>= 8;
  uint8_t bit = mi * mi + mq * mq > si * si + sq * sq;
  if (bit != ez_same.last) {              // a change of tone is seen half a bit after it happened
    ez_same.last = bit;
    if (ez_same.phase >= 1 && ez_same.phase < 8) ez_same.phase--;
    else if (ez_same.phase >= 8) ez_same.phase++;
  }
  ez_same.phase = (ez_same.phase + 1) & 15;
  if (ez_same.phase != 8) return false;   // the middle of the bit
  ez_same.reg = (ez_same.reg >> 1) | (bit << 15);
  if (!ez_same.synced) {
    if (ez_same.reg == 0xABAB) { ez_same.synced = 1; ez_same.nbits = 0; ez_same.len = 0; }
    return false;
  }
  if (++ez_same.nbits < 8) return false;
  ez_same.nbits = 0;
  return ez_same_byte(ez_same.reg >> 8);
}

static const struct { char code[4]; const char *name; } ez_same_events[] = {
  {"TOR", "Tornado Warning"},        {"TOA", "Tornado Watch"},
  {"SVR", "Severe Thunderstorm Warning"}, {"SVA", "Severe Thunderstorm Watch"},
  {"SVS", "Severe Weather Statement"}, {"SPS", "Special Weather Statement"},
  {"FFW", "Flash Flood Warning"},    {"FFA", "Flash Flood Watch"},
  {"FLW", "Flood Warning"},          {"FLA", "Flood Watch"},
  {"WSW", "Winter Storm Warning"},   {"WSA", "Winter Storm Watch"},
  {"BZW", "Blizzard Warning"},       {"HWW", "High Wind Warning"},
  {"HUW", "Hurricane Warning"},      {"HUA", "Hurricane Watch"},
  {"TRW", "Tropical Storm Warning"}, {"TSW", "Tsunami Warning"},
  {"EWW", "Extreme Wind Warning"},   {"SMW", "Special Marine Warning"},
  {"FRW", "Fire Warning"},           {"CEM", "Civil Emergency Message"},
  {"CAE", "Child Abduction Emergency"}, {"EVI", "Evacuation Immediate"},
  {"SPW", "Shelter in Place Warning"}, {"EAN", "National Emergency"},
  {"NPT", "National Periodic Test"}, {"RMT", "Required Monthly Test"},
  {"RWT", "Required Weekly Test"},   {"DMO", "Demonstration"},
};

// The lower part of the Radio screen on the weather band
static void ez_same_draw(void)
{
  const char *m = ez_same.msg;
  ez_fill(0, 228, 480, 92, EZ_BG);
  if (ez_same.rate) {
    plot_printf(ez_buf, sizeof ez_buf, "%u samples/s", ez_same.rate);
    ez_text(0, ez_buf, 370, 304, EZ_DIM, EZ_BG);
  }
  if (strlen(m) < 14 || m[8] != '-') {
    ez_text(0, "Waiting for an alert. Weather radio sends a short data burst before", 12, 236, EZ_DIM, EZ_BG);
    ez_text(0, "each alert and the weekly test; it shows here when one is received.", 12, 252, EZ_DIM, EZ_BG);
    return;
  }
  const char *name = NULL;
  for (unsigned i = 0; i < sizeof ez_same_events / sizeof ez_same_events[0]; i++)
    if (memcmp(m + 9, ez_same_events[i].code, 3) == 0) name = ez_same_events[i].name;
  plot_printf(ez_buf, sizeof ez_buf, "%s%s%.3s%s%s", name ? name : "Alert ", name ? " (" : "", m + 9, name ? ")" : "", ez_same.eom ? " - ended" : "");
  ez_text(1, ez_buf, 12, 232, ez_same.eom ? EZ_DIM : EZ_ACC, EZ_BG);
  const char *plus = strchr(m, '+');
  if (plus == NULL || strlen(plus) < 15) return;
  // +TTTT-JJJHHMM-LLLLLLLL-
  char station[9];
  int n = 0;
  for (const char *p = plus + 14; *p && *p != '-' && n < 8; p++) station[n++] = *p;
  station[n] = 0;
  plot_printf(ez_buf, sizeof ez_buf, "From %.3s %s, for %.2s:%.2s h, issued day %.3s at %.2s:%.2s UTC",
              m + 5, station, plus + 1, plus + 3, plus + 6, plus + 9, plus + 11);
  ez_text(0, ez_buf, 12, 254, EZ_TEXT, EZ_BG);
  n = plot_printf(ez_buf, sizeof ez_buf, "Areas");
  for (const char *p = m + 13; p < plus && n < 58; p += 7)
    n += plot_printf(ez_buf + n, sizeof ez_buf - n, " %.6s", p);
  ez_text(0, ez_buf, 12, 270, EZ_TEXT, EZ_BG);
  ez_text(0, "Area: state and county number (FIPS)", 12, 304, EZ_DIM, EZ_BG);
}

//------------------------------------------------------------------ radio
// The tinySA has no real FM or AM detector: the level of the signal in the filter goes to the audio
// output (the stock LISTEN function). That is AM as it is. FM is heard by tuning to the edge of the
// filter, where a change of frequency becomes a change of level (slope detection).
typedef struct { const char *name; uint32_t lo, hi; uint8_t step, mode; } ez_rband_t;   // kHz
static const ez_rband_t ez_rbands[] = {
  {"AM broadcast",    530,   1700,  10, 0},
  {"FM broadcast",  87500, 108000, 100, 1},
  {"Shortwave",      2300,  26100,   5, 0},
  {"CB",            26965,  27405,  10, 0},
  {"Airband",      118000, 137000,  25, 0},
  {"Weather (US)", 162400, 162550,  25, 2},
  {"Presets",           0,      0,   0, 0},     // the stations sent from the PC: stepping goes from one to the next
};
#define EZ_RBANDS ((int)(sizeof ez_rbands / sizeof ez_rbands[0]))
#define EZ_RBAND_WX 5
#define EZ_RBAND_PRESET 6
ez_station_t ez_stations[EZ_STATIONS];
uint8_t ez_station_count;

// The preset on the tuned frequency, -1 when there is none
static int ez_station_here(void)
{
  for (int i = 0; i < ez_station_count; i++)
    if (ez_khz(ez_stations[i].khz) == ez.radio_f) return i;
  return -1;
}

static void ez_station_name(void)
{
  int i = ez_station_here();
  ez_field(1, i < 0 ? "" : ez_stations[i].name, 326, 168, 150, EZ_TEXT, EZ_BG);
}
// per mode: name, filter width in 0.1 kHz, tuning offset in kHz to put the signal on the filter edge
// and the fine tuning step in kHz
static const struct { const char *name; uint16_t rbw_x10, offset; uint8_t fine; } ez_rmodes[] = {
  {"AM", 100, 0, 1}, {"FM", 3000, 150, 25}, {"NFM", 300, 15, 1},
};

static void ez_radio_tune(void)
{
  if (setting.mode != M_LOW) reset_settings(M_LOW);
  if (ez.radio_f < minFreq) ez.radio_f = minFreq;
  if (ez.radio_f > maxFreq) ez.radio_f = maxFreq;
  set_sweep_frequency(ST_CW, ez.radio_f);
  set_RBW(ez_rmodes[ez.rmode].rbw_x10);
  dirty = true;
  pause_sweep();                          // no sweep: ez_run() tunes and listens
}

static uint32_t ez_radio_step(void) { return ez.rfine ? ez_rmodes[ez.rmode].fine : ez_rbands[ez.rband].step; }

static void ez_radio_freq(void)
{
  ez_fmt_freq(ez_buf, sizeof ez_buf, ez.radio_f, false);
  ez_field(2, ez_buf, 12, 76, 300, EZ_TEXT, EZ_BG);
  ez_station_name();
}

static void ez_radio_draw(void)
{
  const ez_rband_t *b = &ez_rbands[ez.rband];
  ez_clear("Radio");
  ez_btn(8, 34, 56, 30, S_LARROW, EZ_BTN);
  ez_btn(72, 34, 56, 30, S_RARROW, EZ_BTN);
  int x = ez_text(1, b->name, 140, 42, EZ_ACC, EZ_BG) + 12;
  if (ez.rband == EZ_RBAND_PRESET) plot_printf(ez_buf, sizeof ez_buf, "%d of %d", ez_station_here() + 1, ez_station_count);
  else plot_printf(ez_buf, sizeof ez_buf, "%u.%03u - %u.%03u MHz", b->lo / 1000, b->lo % 1000, b->hi / 1000, b->hi % 1000);
  ez_text(0, ez_buf, x, 44, EZ_DIM, EZ_BG);
  ez_radio_freq();
  if (ez.rband == EZ_RBAND_PRESET) plot_printf(ez_buf, sizeof ez_buf, "JOG: NEXT");
  else ez_step_label(ez_buf, sizeof ez_buf, "STEP", ez_radio_step());
  ez_btn(328, 74, 144, 32, ez_buf, EZ_BTN);
  plot_printf(ez_buf, sizeof ez_buf, "MODE %s", ez_rmodes[ez.rmode].name);
  ez_btn(8, 116, 110, 32, ez_buf, EZ_BTN);
  plot_printf(ez_buf, sizeof ez_buf, "VOL %d", ez.rvol + 1);
  ez_btn(126, 116, 110, 32, ez_buf, EZ_BTN);
  ez_btn(244, 116, 110, 32, S_LARROW " SEEK", EZ_BTN);
  ez_btn(362, 116, 110, 32, "SEEK " S_RARROW, EZ_BTN);
  ez_text(0, "Signal", 12, 172, EZ_DIM, EZ_BG);
  ez_fill(20, 200, 440, 18, EZ_PANEL);
  static const char * const t[] = {
    "Sound comes from the audio output of the tinySA. VOL has 5 steps.",
    "FM is heard on the edge of the filter: if it is weak or rough, tap",
    "STEP for small steps and tune a little up or down.",
    "The level is measured when you tune; tap it to measure again.",
  };
  if (ez.rband == EZ_RBAND_WX) ez_same_draw();
  else for (int i = 0; i < 4; i++) ez_text(0, t[i], 12, 236 + i * 16, EZ_DIM, EZ_BG);
}

static float ez_radio_meter(void)
{
  float v = ez_hal_measure(ez.radio_f);
  plot_printf(ez_buf, sizeof ez_buf, "%.1f dBm", v);
  ez_field(2, ez_buf, 80, 160, 240, EZ_ACC, EZ_BG);
  int bar = (int)((v + 120) * 440 / 120);
  if (bar < 0) bar = 0;
  if (bar > 440) bar = 440;
  ez_fill(20, 200, bar, 18, EZ_GOOD);
  ez_fill(20 + bar, 200, 440 - bar, 18, EZ_PANEL);
  return v;
}

static void ez_radio_move(int dir)
{
  if (ez.rband == EZ_RBAND_PRESET && ez_station_count) {      // to the next or the previous station
    int i = ez_station_here();
    i = i < 0 ? 0 : (i + ez_station_count + dir) % ez_station_count;
    ez.radio_f = ez_khz(ez_stations[i].khz);
    ez.rmode = ez_stations[i].mode % 3;
    ez_radio_tune();
    ez.redraw = 1;
    return;
  }
  const ez_rband_t *b = &ez_rbands[ez.rband];
  freq_t s = ez_khz(ez_radio_step()), lo = ez_khz(b->lo), hi = ez_khz(b->hi);
  if (dir > 0) ez.radio_f = ez.radio_f + s > hi ? lo : ez.radio_f + s;
  else         ez.radio_f = ez.radio_f < lo + s ? hi : ez.radio_f - s;
  ez_radio_tune();
  ez_radio_freq();
}

static void ez_radio_band(int dir)
{
  for (int n = 0; n < EZ_RBANDS; n++) {
    ez.rband = (ez.rband + EZ_RBANDS + dir) % EZ_RBANDS;
    if (ez.rband == EZ_RBAND_PRESET ? ez_station_count != 0 : ez_khz(ez_rbands[ez.rband].hi) <= maxFreq) break;
  }
  if (ez.rband == EZ_RBAND_PRESET) {
    ez.radio_f = ez_khz(ez_stations[0].khz);
    ez.rmode = ez_stations[0].mode % 3;
  } else {
    ez.radio_f = ez_khz(ez_rbands[ez.rband].lo);
    ez.rmode = ez_rbands[ez.rband].mode;
  }
  ez.rfine = 0;
  ez_radio_tune();
  ez.redraw = 1;
}

// Step through the band until a signal stands 15 dB above the weakest level met on the way, then
// on to the top of that signal. Any touch or jog move stops it.
static void ez_radio_seek(int dir)
{
  if (ez.rband == EZ_RBAND_PRESET) {
    ez_radio_move(dir);
    return;
  }
  const ez_rband_t *b = &ez_rbands[ez.rband];
  int n = (int)((b->hi - b->lo) / b->step);
  float floor = ez_radio_meter(), top = -200;
  freq_t first = 0, last = 0;             // the steps within 1 dB of the top of the signal found
  ez.rfine = 0;
  while (n-- > 0 && !ez_hal_abort()) {
    ez_radio_move(dir);
    float v = ez_radio_meter();
    if (first && v < top - 3) {           // past the signal: its middle is the station
      freq_t s = ez_khz(b->step), mid = first / 2 + last / 2;
      ez.radio_f = ez_khz(b->lo) + (mid - ez_khz(b->lo) + s / 2) / s * s;
      ez_radio_tune();
      break;
    }
    if (v < floor) floor = v;
    if (v > floor + 15) {
      if (v > top + 1) { top = v; first = ez.radio_f; }
      if (v >= top - 1) last = ez.radio_f;
    }
  }
  ez.redraw = 1;
}

// Called from ez_run() on every pass: measure, show the level, then sound until the next input
static void ez_radio_listen(void)
{
  if (ez.seek) {
    int dir = ez.seek;
    ez.seek = 0;
    ez_radio_seek(dir);
    return;
  }
  ez_radio_meter();
  bool wx = ez.rband == EZ_RBAND_WX;
  uint32_t rate = ez_hal_listen(ez.radio_f + ez_khz(ez_rmodes[ez.rmode].offset), 16 << ez.rvol, wx ? ez_same_sample : NULL);
  if (wx && (ez_same.fresh || (rate && rate != ez_same.rate))) {
    ez_same.fresh = 0;
    if (rate) ez_same.rate = rate;
    if (!ez.redraw && ez_screen == EZ_RADIO) ez_same_draw();
  }
}

//------------------------------------------------------------------ decode
// Slow data read out of the level of the signal, which the listening loop hands over EZ_DEC_RATE
// times a second: on/off keyed sensors and remotes, Morse, POCSAG pagers (recognised, not read) and
// 1200 baud packet (APRS), whose tones are picked up on the edge of the filter like FM sound.
// Anything that changes more than about 3000 times a second is out of reach.
#define EZ_DEC_RATE 8280
enum { EZ_DK_PULSE = 0, EZ_DK_PAGER, EZ_DK_MORSE, EZ_DK_APRS, EZ_DKINDS };
static const struct { const char *name; uint16_t rbw_x10, offset, step; uint32_t f[5]; } ez_dkinds[EZ_DKINDS] = {   // kHz, kHz, Hz, kHz
  {"Sensors, remotes", 6000,  0, 10000, {433920, 315000, 390000, 868300, 915000}},
  {"Pagers (POCSAG)",   300, 15,  1000, {152840, 157450, 929600, 0, 0}},
  {"Morse",              30,  0,   100, {7030, 3530, 10110, 14030, 21030}},
  {"APRS packet",       300, 15,  1000, {144390, 144800, 145825, 0, 0}},
};
static const uint8_t ez_dec_thr[] = {12, 18, 25, 8};
static const uint8_t ez_morse[] = {
  0x05,'A', 0x18,'B', 0x1a,'C', 0x0c,'D', 0x02,'E', 0x12,'F', 0x0e,'G', 0x10,'H', 0x04,'I', 0x17,'J', 0x0d,'K', 0x14,'L', 0x07,'M', 0x06,'N',
  0x0f,'O', 0x16,'P', 0x1d,'Q', 0x0a,'R', 0x08,'S', 0x03,'T', 0x09,'U', 0x11,'V', 0x0b,'W', 0x19,'X', 0x1b,'Y', 0x1c,'Z', 0x3f,'0', 0x2f,'1',
  0x27,'2', 0x23,'3', 0x21,'4', 0x20,'5', 0x30,'6', 0x38,'7', 0x3c,'8', 0x3e,'9', 0x55,'.', 0x73,',', 0x4c,'?', 0x32,'/', 0x31,'=', 0x2a,'+',
};
// one cycle and a bit of 1200 Hz, almost two of 2200 Hz: cos and sin over 7 samples
static const int8_t ez_afsk[4][7] = {
  {127, 78, -31, -116, -111, -20, 87}, {0, 100, 123, 51, -61, -125, -93},
  {127, -13, -125, 37, 117, -60, -105}, {0, 126, -25, -121, 49, 112, -71},
};
#define EZ_DEC_TEXT 40
static struct {
  uint8_t kind, thr, fresh, fi;
  uint16_t found;
  freq_t f;
  float floor, seen, peak, smooth, mid, tone_lp, dc;
  uint32_t idle, len, reg, bits, since;
  // bursts: marks and gaps in samples, in work[]
  uint8_t in, high, n;
  uint16_t mark, space;
  // morse
  uint8_t key, sym;
  uint16_t run, unit;
  // packet and pager
  int16_t ring[7];
  uint8_t rn, tone, prev, raw, ones, byte, nbit, inframe, cls, ncross;
  uint16_t pll, flen, cross, baud, batches;
  char msg[2][68];
  char text[EZ_DEC_TEXT + 1];
  uint8_t work[256];
} ez_dec;

static void ez_dec_reset(void)
{
  uint8_t kind = ez_dec.kind, thr = ez_dec.thr, fi = ez_dec.fi;
  freq_t f = ez_dec.f;
  memset(&ez_dec, 0, sizeof ez_dec);
  ez_dec.kind = kind; ez_dec.thr = thr; ez_dec.fi = fi; ez_dec.f = f;
  ez_dec.floor = -1000;
  ez_dec.unit = EZ_DEC_RATE * 6 / 100;    // 20 words a minute to begin with
}

static void ez_dec_tune(void)
{
  if (setting.mode != M_LOW) reset_settings(M_LOW);
  if (ez_dec.f == 0) ez_dec.f = ez_khz(ez_dkinds[ez_dec.kind].f[0]);
  if (ez_dec.f < minFreq) ez_dec.f = minFreq;
  if (ez_dec.f > maxFreq) ez_dec.f = maxFreq;
  set_sweep_frequency(ST_CW, ez_dec.f);
  set_RBW(ez_dkinds[ez_dec.kind].rbw_x10);
  dirty = true;
  pause_sweep();
  ez_dec_reset();
}

// The value at pct percent of the n marks (odd = 0) or gaps (odd = 1), zeros left out
static int ez_dec_pct(int n, int odd, int pct)
{
  int total = 0;
  for (int i = 0; i < n; i++) total += ez_dec.work[2 * i + odd] != 0;
  for (int v = 1; v < 255; v++) {
    int c = 0;
    for (int i = 0; i < n; i++) c += ez_dec.work[2 * i + odd] != 0 && ez_dec.work[2 * i + odd] <= v;
    if (c * 100 >= pct * total) return v;
  }
  return 255;
}

// A burst has ended: what was it?
static void ez_dec_burst(int ms)
{
  const uint8_t *w = ez_dec.work;
  int n = ez_dec.n;
  char *m = ez_dec.msg[0];
  if (n <= 2 && ms < 1) return;           // a click
  ez_dec.fresh = 1;
  ez_dec.found++;
  plot_printf(ez_dec.msg[1], 68, "%d ms, %d pulses, %d dB above the noise", ms, n, (int)ez_dec.peak);
  if (n <= 2) {
    plot_printf(m, 68, "Steady burst: FSK or fast data (tyre sensor, car key). Not readable.");
    return;
  }
  if (ez_dec_pct(n, 0, 50) <= 2) {
    plot_printf(m, 68, "On/off burst, pulses under 0.25 ms: too fast to read.");
    return;
  }
  int sync = ez_dec_pct(n, 1, 90) * 16 / 10;
  // packets end at a gap much longer than those inside them; the one sent most often counts
  struct { uint64_t v; uint8_t nb, way, count; } c[4], *best = NULL;
  int nc = 0;
  for (int s = 0, i = 0; i < n; i++) {
    if (w[2 * i + 1] != 0 && w[2 * i + 1] <= sync) continue;
    int len = i - s + 1, m0 = 255, m1 = 0, g0 = 255, g1 = 0, way, nb;
    const uint8_t *p = w + 2 * s;
    s = i + 1;
    if (len < 9) continue;
    for (int k = 0; k < len; k++) {
      if (p[2 * k] < m0) m0 = p[2 * k];
      if (p[2 * k] > m1) m1 = p[2 * k];
      if (k < len - 1 && p[2 * k + 1] < g0) g0 = p[2 * k + 1];
      if (k < len - 1 && p[2 * k + 1] > g1) g1 = p[2 * k + 1];
    }
    if (m1 * 10 >= m0 * 16) { way = 0; nb = len % 4 == 1 ? len - 1 : len; }      // the pulse width is the bit
    else if (g1 * 10 >= g0 * 16) { way = 1; nb = len - 1; }                        // the gap is
    else continue;
    if (nb > 64) continue;
    uint64_t v = 0;
    for (int k = 0; k < nb; k++) v = v << 1 | (way ? p[2 * k + 1] * 2 > g0 + g1 : p[2 * k] * 2 > m0 + m1);
    int k = 0;
    while (k < nc && !(c[k].v == v && c[k].nb == nb && c[k].way == way)) k++;
    if (k == nc) { if (nc == 4) continue; c[nc].v = v; c[nc].nb = nb; c[nc].way = way; c[nc++].count = 0; }
    c[k].count++;
    if (best == NULL || c[k].count > best->count) best = &c[k];
  }
  if (best == NULL) {
    plot_printf(m, 68, "On/off burst, no format I know.");
    return;
  }
  uint64_t v = best->v;
  if (best->way && best->nb == 36 && ((v >> 8) & 15) == 15 && (v & 255) <= 100) {
    int t = (v >> 12) & 0xFFF;
    if (t >= 2048) t -= 4096;
    plot_printf(m, 68, "Thermometer %s%d.%d C  %d%%  channel %d  id %d  sent %dx", t < 0 ? "-" : "", (t < 0 ? -t : t) / 10, (t < 0 ? -t : t) % 10,
                (int)(v & 255), (int)((v >> 24) & 3) + 1, (int)((v >> 28) & 255), best->count);
  } else if (!best->way && best->nb == 24)
    plot_printf(m, 68, "Remote, fixed code %05X button %X, sent %dx", (uint32_t)(v >> 4), (uint32_t)(v & 15), best->count);
  else
    plot_printf(m, 68, "On/off data, %d bits in the %s: %08X%08X, sent %dx", best->nb, best->way ? "gaps" : "pulses",
                (uint32_t)(v >> 32), (uint32_t)v, best->count);
}

static void ez_dec_push(void)
{
  if (ez_dec.n >= 127) return;
  ez_dec.work[2 * ez_dec.n] = ez_dec.mark > 255 ? 255 : ez_dec.mark;
  ez_dec.work[2 * ez_dec.n + 1] = ez_dec.space > 255 ? 255 : ez_dec.space;
  ez_dec.n++;
}

static void ez_dec_pulse(float x)
{
  float thr = ez_dec_thr[ez_dec.thr];
  if (!ez_dec.in) {
    if (x > thr) { ez_dec.in = ez_dec.high = 1; ez_dec.n = 0; ez_dec.mark = 1; ez_dec.space = 0; ez_dec.len = 0; ez_dec.peak = x; }
    return;
  }
  ez_dec.len++;
  if (x > ez_dec.peak) ez_dec.peak = x;
  // strong signals are cut well up their flanks, where the slow fall of the receiver matters less
  float up = ez_dec.peak - 12 > thr ? ez_dec.peak - 12 : thr;
  if (ez_dec.high) {
    if (x < up - 3) { ez_dec.high = 0; ez_dec.space = 1; }
    else ez_dec.mark++;
  } else if (x > up) { ez_dec_push(); ez_dec.high = 1; ez_dec.mark = 1; }
  else ez_dec.space++;
  bool quiet = !ez_dec.high && ez_dec.space > EZ_DEC_RATE / 40;
  if (!quiet && ez_dec.len < 2 * EZ_DEC_RATE) return;
  ez_dec.in = 0;
  if (ez_dec.high) { ez_dec.floor = -1000; return; }        // it stays: the floor from now on
  ez_dec.space = 0;
  ez_dec_push();
  ez_dec_burst((int)(ez_dec.len - EZ_DEC_RATE / 40) * 1000 / EZ_DEC_RATE);
}

static void ez_dec_char(char c)
{
  int n = strlen(ez_dec.text);
  if (n == EZ_DEC_TEXT) memmove(ez_dec.text, ez_dec.text + 1, n--);
  ez_dec.text[n] = c;
  ez_dec.text[n + 1] = 0;
  ez_dec.fresh = 1;
}

static void ez_dec_morse(float x)
{
  float thr = ez_dec_thr[ez_dec.thr];
  ez_dec.smooth += (x - ez_dec.smooth) * 0.1f;
  bool key = ez_dec.smooth > (ez_dec.key ? thr - 3 : thr);
  if (key == ez_dec.key) {
    if (ez_dec.run < 60000) ez_dec.run++;
    if (key) return;
    if (ez_dec.sym && ez_dec.run > ez_dec.unit * 2) {     // the letter is over
      char c = '_';
      for (unsigned i = 0; i < sizeof ez_morse; i += 2) if (ez_morse[i] == ez_dec.sym) c = ez_morse[i + 1];
      ez_dec.sym = 0;
      ez_dec_char(c);
    }
    int n = strlen(ez_dec.text);
    if (ez_dec.run > ez_dec.unit * 5 && n && ez_dec.text[n - 1] != ' ') ez_dec_char(' ');
    return;
  }
  int len = ez_dec.run;
  ez_dec.key = key;
  ez_dec.run = 1;
  if (key || len < EZ_DEC_RATE * 12 / 1000) return;           // a gap was dealt with as it went; a click
  int u = ez_dec.unit;                                         // the dot length follows the sender
  if (len * 5 < u * 3) u = len;
  else if (len > u * 5) u = len / 3;
  if (ez_dec.sym == 0) ez_dec.sym = 1;
  if (len < 2 * u) { ez_dec.sym <<= 1; u = (4 * u + len) / 5; }
  else { ez_dec.sym = ez_dec.sym << 1 | 1; u = (4 * u + len / 3) / 5; }
  ez_dec.unit = u;
}

static uint16_t ez_dec_crc(const uint8_t *p, int n)
{
  uint16_t crc = 0xFFFF;
  while (n--) {
    crc ^= *p++;
    for (int i = 0; i < 8; i++) crc = crc & 1 ? (crc >> 1) ^ 0x8408 : crc >> 1;
  }
  return crc;
}

// A whole AX.25 frame in work[]: SOURCE>DEST: text
static void ez_dec_packet(void)
{
  const uint8_t *w = ez_dec.work;
  char line[136];
  int n = 0, at = 14;
  for (int a = 1; a >= 0; a--) {
    for (int i = 0; i < 6; i++) if ((w[a * 7 + i] >> 1) > ' ') line[n++] = w[a * 7 + i] >> 1;
    int ssid = (w[a * 7 + 6] >> 1) & 15;
    if (ssid) n += plot_printf(line + n, 4, "-%d", ssid);
    line[n++] = a ? '>' : ':';
  }
  line[n++] = ' ';
  while (!(w[at - 1] & 1) && at + 7 <= ez_dec.flen - 2) at += 7;      // the stations it went through
  for (int i = at + 2; i < ez_dec.flen - 2 && n < 134; i++) line[n++] = w[i] >= ' ' && w[i] < 127 ? w[i] : ' ';
  line[n] = 0;
  plot_printf(ez_dec.msg[0], 68, "%.67s", line);
  plot_printf(ez_dec.msg[1], 68, "%s", n > 67 ? line + 67 : "");
  ez_dec.fresh = 1;
  ez_dec.found++;
}

// True at the moment a bit is to be read: the clock runs at baud and is pulled so that changes
// fall in the middle between two readings
static bool ez_dec_clock(bool level, uint8_t *last, uint32_t baud)
{
  if (level != *last) {
    *last = level;
    ez_dec.pll += (32768 - (int)ez_dec.pll) * 3 / 8;
  }
  uint32_t p = ez_dec.pll + baud * 65536 / EZ_DEC_RATE;
  ez_dec.pll = p;
  return p >= 65536;
}

static void ez_dec_aprs(float l)
{
  ez_dec.dc += (l - ez_dec.dc) * 0.01f;
  ez_dec.ring[ez_dec.rn] = (int16_t)((l - ez_dec.dc) * 256);
  ez_dec.rn = (ez_dec.rn + 1) % 7;
  int32_t s[4] = {0, 0, 0, 0};
  for (int k = 0; k < 7; k++) {
    int v = ez_dec.ring[(ez_dec.rn + k) % 7];
    for (int j = 0; j < 4; j++) s[j] += v * ez_afsk[j][k];
  }
  float a = s[0], b = s[1], c = s[2], d = s[3];
  ez_dec.tone_lp += ((a * a + b * b) - (c * c + d * d) - ez_dec.tone_lp) * 0.5f;
  bool tone = ez_dec.tone_lp > 0;
  if (!ez_dec_clock(tone, &ez_dec.tone, 1200)) return;
  bool bit = tone == ez_dec.prev;         // no change of tone is a 1
  ez_dec.prev = tone;
  ez_dec.raw = ez_dec.raw >> 1 | bit << 7;
  if (ez_dec.raw == 0x7E) {               // the flag between frames
    if (ez_dec.inframe && ez_dec.nbit == 7 && ez_dec.flen >= 17 && ez_dec_crc(ez_dec.work, ez_dec.flen) == 0xF0B8) ez_dec_packet();
    ez_dec.flen = ez_dec.byte = ez_dec.nbit = ez_dec.ones = 0;
    ez_dec.inframe = 1;
    return;
  }
  if (!ez_dec.inframe) return;
  if (bit) {
    if (++ez_dec.ones >= 7) { ez_dec.inframe = 0; return; }
  } else {
    bool stuffed = ez_dec.ones == 5;
    ez_dec.ones = 0;
    if (stuffed) return;
  }
  ez_dec.byte |= bit << ez_dec.nbit;
  if (++ez_dec.nbit < 8) return;
  if (ez_dec.flen >= 255) { ez_dec.inframe = 0; return; }
  ez_dec.work[ez_dec.flen++] = ez_dec.byte;
  ez_dec.byte = ez_dec.nbit = 0;
}

static void ez_dec_pager(float l)
{
  // the middle of the two levels: found fast before the preamble, held steady through the data
  ez_dec.mid += (l - ez_dec.mid) * (ez_dec.baud ? 0.001f : 0.01f);
  bool bit = l > ez_dec.mid;
  if (ez_dec.baud == 0) {
    // the preamble is 576 bits of 1010...: the level crosses its middle at an even pace
    ez_dec.cross++;
    if (bit == ez_dec.prev) return;
    ez_dec.prev = bit;
    int c = ez_dec.cross, cls = c >= 15 && c <= 18 ? 1 : c >= 6 && c <= 8 ? 2 : c >= 3 && c <= 4 ? 3 : 0;
    ez_dec.cross = 0;
    if (cls == 0 || cls != ez_dec.cls) { ez_dec.cls = cls; ez_dec.ncross = 0; return; }
    if (++ez_dec.ncross < 48) return;
    ez_dec.baud = cls == 1 ? 512 : cls == 2 ? 1200 : 2400;
    ez_dec.batches = ez_dec.bits = ez_dec.since = ez_dec.ncross = 0;
    return;
  }
  if (!ez_dec_clock(bit, &ez_dec.prev, ez_dec.baud)) return;
  ez_dec.reg = ez_dec.reg << 1 | bit;
  ez_dec.bits++;
  // which way round the two frequencies come out depends on the side of the filter
  int diff = __builtin_popcount(ez_dec.reg ^ 0x7CD215D8);
  if (diff <= 2 || diff >= 30) { ez_dec.batches++; ez_dec.since = 0; }
  if (++ez_dec.since < 1244) return;
  if (ez_dec.batches) {
    plot_printf(ez_dec.msg[0], 68, "POCSAG pager: %d baud, %d batch%s. Messages are not read.", ez_dec.baud, ez_dec.batches, ez_dec.batches == 1 ? "" : "es");
    int t = (ez_dec.bits - 1244) * 10 / ez_dec.baud;
    plot_printf(ez_dec.msg[1], 68, "the data lasted %d.%d s", t / 10, t % 10);
    ez_dec.fresh = 1;
    ez_dec.found++;
  }
  ez_dec.baud = 0;
}

// One sample of the listening loop; true to leave it and show something
static bool ez_dec_sample(int d)
{
  (void)d;
  float l = ez_hal_level() * (1.0f / 512);
  if (ez_dec.floor < -900) ez_dec.floor = l;
  float x = l - ez_dec.floor;
  bool busy = ez_dec.in || (ez_dec.key && ez_dec.run < 3 * EZ_DEC_RATE);
  // the floor sits in the lower part of the noise and follows a lasting change in a second
  if (!busy) ez_dec.floor += (l - ez_dec.floor) * (l < ez_dec.floor ? 0.002f : 0.0005f);
  if (x > ez_dec.seen) ez_dec.seen = x;
  switch (ez_dec.kind) {
  case EZ_DK_PULSE: ez_dec_pulse(x); break;
  case EZ_DK_MORSE: ez_dec_morse(x); break;
  case EZ_DK_PAGER: ez_dec_pager(l); break;
  default:          ez_dec_aprs(l); break;
  }
  if (ez_dec.fresh) return true;
  // now and then, in a quiet moment, the strongest level seen is shown
  return ++ez_dec.idle > 2 * EZ_DEC_RATE && !busy && !ez_dec.sym && !ez_dec.baud && !ez_dec.inframe;
}

static void ez_dec_freq(void)
{
  ez_fmt_freq(ez_buf, sizeof ez_buf, ez_dec.f, ez_dec.kind == EZ_DK_MORSE);
  ez_field(2, ez_buf, 12, 76, 310, EZ_TEXT, EZ_BG);
}

static void ez_dec_show(void)
{
  ez_fill(0, 176, 480, 76, EZ_BG);
  if (ez_dec.kind == EZ_DK_MORSE) {
    ez_fill(8, 180, 464, 30, EZ_PANEL);
    ez_text(1, ez_dec.text, 14, 188, EZ_ACC, EZ_PANEL);
    if (ez_dec.text[0]) {
      plot_printf(ez_buf, sizeof ez_buf, "about %d words a minute", 1200 * EZ_DEC_RATE / 1000 / ez_dec.unit);
      ez_text(0, ez_buf, 12, 218, EZ_DIM, EZ_BG);
    }
    return;
  }
  if (ez_dec.found == 0) {
    ez_text(0, "Nothing found yet.", 12, 180, EZ_DIM, EZ_BG);
    return;
  }
  ez_text(0, ez_dec.msg[0], 8, 180, EZ_ACC, EZ_BG);
  ez_text(0, ez_dec.msg[1], 8, 196, EZ_TEXT, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "found %d", ez_dec.found);
  ez_text(0, ez_buf, 472 - ez_tw(0, ez_buf), 196, EZ_DIM, EZ_BG);
  if (ez_dec.kind != EZ_DK_PULSE || ez_dec.n < 3) return;
  // the start of the burst as it went on and off
  ez_fill(8, 214, 464, 34, EZ_PANEL);
  int total = 0, k = 0;
  while (k < ez_dec.n && k < 40) { total += ez_dec.work[2 * k] + ez_dec.work[2 * k + 1]; k++; }
  for (int i = 0, t = 0; i < k && total; i++) {
    int x0 = t * 460 / total, x1 = (t + ez_dec.work[2 * i]) * 460 / total;
    ez_fill(10 + x0, 218, x1 > x0 ? x1 - x0 : 1, 26, EZ_TRACE);
    t += ez_dec.work[2 * i] + ez_dec.work[2 * i + 1];
  }
}

static void ez_dec_meter(void)
{
  plot_printf(ez_buf, sizeof ez_buf, "strongest lately: %d dB above the noise", (int)ez_dec.seen);
  ez_field(0, ez_buf, 176, 126, 296, ez_dec.seen > ez_dec_thr[ez_dec.thr] ? EZ_GOOD : EZ_DIM, EZ_BG);
  ez_dec.seen = 0;
  ez_dec.idle = 0;
}

static void ez_dec_draw(void)
{
  static const char * const help[EZ_DKINDS][3] = {
    {"433 MHz thermometers, remotes, doorbells. Press a remote close by.", "Tyre sensors and car keys show as steady bursts: too fast to read.", "Codes that change with every press are of no use afterwards."},
    {"Tells that a pager transmitter sends, and how fast. Find its", "frequency with Band Scan first. Messages are not read: reading", "other people's pages is against the law in many countries."},
    {"Amateur radio Morse code. Tune within a kilohertz of one signal.", "The speed is followed, 8 to 35 words a minute. _ is an unknown sign.", "Voice (SSB) and FT8 cannot be received."},
    {"Amateur radio position packets. Experimental: needs a strong, clean", "signal. If nothing is read, tune 3 to 6 kHz up or down with the jog.", "Your own handheld: metres away, or it can destroy the input."},
  };
  ez_clear("Decode");
  ez_btn(8, 34, 56, 30, S_LARROW, EZ_BTN);
  ez_btn(72, 34, 56, 30, S_RARROW, EZ_BTN);
  ez_text(1, ez_dkinds[ez_dec.kind].name, 140, 42, EZ_ACC, EZ_BG);
  ez_dec_freq();
  ez_btn(328, 74, 144, 32, "NEXT FREQ", EZ_BTN);
  plot_printf(ez_buf, sizeof ez_buf, "SIGNAL +%d dB", ez_dec_thr[ez_dec.thr]);
  ez_btn(8, 116, 156, 32, ez_buf, EZ_BTN);
  ez_text(0, "Found", 12, 160, EZ_DIM, EZ_BG);
  ez_dec_show();
  for (int i = 0; i < 3; i++) ez_text(0, help[ez_dec.kind][i], 8, 258 + i * 16, EZ_DIM, EZ_BG);
  if (ez_dec.f > ez_khz(EZ_ULTRA_KHZ)) ez_text(0, "Ultra: can be a mirror", 330, 44, EZ_ACC, EZ_BG);
}

static void ez_dec_kind(int dir)
{
  ez_dec.kind = (ez_dec.kind + EZ_DKINDS + dir) % EZ_DKINDS;
  ez_dec.fi = 0;
  ez_dec.f = ez_khz(ez_dkinds[ez_dec.kind].f[0]);
  ez_dec_tune();
  ez.redraw = 1;
}

static void ez_dec_listen(void)
{
  ez_hal_listen(ez_dec.f + ez_khz(ez_dkinds[ez_dec.kind].offset), 16 << ez.rvol, ez_dec_sample);
  if (ez.redraw || ez_screen != EZ_DECODE) return;
  if (ez_dec.fresh) { ez_dec.fresh = 0; ez_dec_show(); }
  ez_dec_meter();
}

//------------------------------------------------------------------ about
static void ez_about_draw(void)
{
  ez_clear("About");
  int y = 46;
  ez_text(1, "tinySA Ultra with task screens", 16, y, EZ_ACC, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "Firmware %s", TINYSA_VERSION);
  ez_text(0, ez_buf, 16, y += 28, EZ_TEXT, EZ_BG);
  plot_printf(ez_buf, sizeof ez_buf, "Battery %d mV", adc_vbat_read());
  ez_text(0, ez_buf, 16, y += 18, EZ_TEXT, EZ_BG);
  static const char * const t[] = {
    "The home screens sit in front of the stock tinySA firmware",
    "by Erik Kaashoek. Nothing is removed: HOME > Full Analyzer",
    "opens the stock screens with every menu, calibration, self",
    "test, storage and the PC commands as before.",
    "",
    "From the stock screens: MODE > Home screen comes back here.",
    "Holding the jog button in for a second also goes HOME.",
    "",
    "Radio uses the audio output of the tinySA (stock LISTEN).",
  };
  y += 14;
  for (int i = 0; i < 9; i++) ez_text(0, t[i], 16, y += 16, EZ_TEXT, EZ_BG);
  ez_btn(16, 276, 140, 38, "HOME", EZ_BTN);
  ez_btn(168, 276, 140, 38, "SAFE USE", EZ_GOOD);
  ez_btn(320, 276, 144, 38, "ULTRA MODE", EZ_BTN);
}

static void ez_lines(const char * const *t, int n)
{
  for (int i = 0; i < n; i++)
    ez_text(0, t[i], 16, 42 + i * 17, t[i][0] == '!' ? EZ_ACC : EZ_TEXT, EZ_BG);
}

// The rules of the tinySA wiki's Safe Operation page
static void ez_safe_draw(void)
{
  ez_clear("Safe Use");
  static const char * const t[] = {
    "! Input: best under -25 dBm, never over 0 dBm (1 mW).",
    "+6 dBm or more can destroy the input. No screen can stop that.",
    "! Transmitters: never direct.",
    "1 W needs 40 dB of attenuation, 10 W 50 dB, 100 W 60 dB,",
    "in an attenuator rated for the power.",
    "! DC: over 5 V needs a DC blocker, then 3 dB of attenuation.",
    "! Static: no long wire or telescopic antenna straight on the",
    "input, and no outdoor antenna in a thunderstorm.",
    "! LNA on: the attenuator is off, strong signals overload it.",
    "! Generator: output and input are one connector. Nothing may",
    "send power back into it. An antenna on it transmits.",
    "The screens warn when a sweep finds a strong signal. By then",
    "it has already reached the input.",
  };
  ez_lines(t, 13);
  ez_btn(16, 276, 200, 38, "BACK", EZ_BTN);
}

// What Ultra mode costs, from the wiki's Ultra mode page. Enabling it here is agreeing to that,
// as the unlock code is in the stock CONFIG menu.
static void ez_ultra_draw(void)
{
  ez_clear("Ultra Mode");
  static const char * const t[] = {
    "Ultra mode measures above 800 MHz: calibrated up to 6 GHz.",
    "The input filter is bypassed up there, so:",
    "! - sweeps are slower: every point is measured several times",
    "! - short bursts and sweeping signals are missed",
    "! - signals wider than 600 kHz (Wi-Fi) can show false signals",
    "! - the oscillator leaks out of the connector, up to -10 dBm",
    "! - less sensitive: 10 dB above 2.5 GHz, 25 dB above 5.3 GHz",
    "Below 800 MHz nothing changes. The safe input level stays:",
    "best under -25 dBm, never over 0 dBm.",
    "SPUR OFF is fast and catches bursts, but shows mirrors: only",
    "with a band filter or an antenna made for the band.",
  };
  ez_lines(t, 11);
  ez_btn(16, 276, 196, 38, config.ultra ? "DISABLE ULTRA" : "I AGREE: ENABLE", config.ultra ? EZ_BTN : EZ_GOOD);
  ez_btn(220, 276, 136, 38, ez.nospur ? "SPUR OFF" : "SPUR AUTO", ez.nospur ? EZ_BAD : EZ_BTN);
  ez_btn(364, 276, 100, 38, "BACK", EZ_BTN);
}


//------------------------------------------------------------------ keypad
static const char * const ez_kp_keys[2][16] = {
  {"7", "8", "9", "GHz", "4", "5", "6", "MHz", "1", "2", "3", "kHz", ".", "0", "DEL", "CANCEL"},
  {"7", "8", "9", "+/-", "4", "5", "6", "dBm", "1", "2", "3", "",    ".", "0", "DEL", "CANCEL"},
};

static void ez_kp_show(void)
{
  ez_field(2, ez.kp_len ? ez.kp_buf : "_", 16, 40, 448, EZ_TEXT, EZ_BG);
}

static void ez_kp_draw(void)
{
  bool lvl = ez.kp_kind == EZ_KP_GEN_L;
  ez_clear(lvl ? "Output level" : "Frequency");
  for (int i = 0; i < 16; i++) {
    const char *k = ez_kp_keys[lvl][i];
    if (*k) ez_btn(4 + (i % 4) * 119, 80 + (i / 4) * 60, 115, 56, k, (i % 4) == 3 ? EZ_BAR : EZ_BTN);
  }
  ez_kp_show();
}

static void ez_goto(int s);
static void ez_info_open(int s)
{
  ez.info_back = ez_screen;
  ez_goto(s);
}

static void ez_kp_open(int kind)
{
  ez.kp_kind = kind;
  ez.kp_len = 0;
  ez.kp_buf[0] = 0;
  ez.back = ez_screen;
  ez_screen = EZ_KEYPAD;                  // not through ez_goto(): the screen below keeps running
  ez.redraw = 1;
}

static void ez_kp_close(void)
{
  ez_screen = ez.back;
  ez.redraw = 1;
}

// unit: 0 dBm, 1 kHz, 2 MHz, 3 GHz
static void ez_kp_enter(int unit)
{
  const char *p = ez.kp_buf;
  bool neg = false;
  uint64_t ip = 0, fp = 0, fd = 1;
  if (ez.kp_len == 0 || (ez.kp_len == 1 && (*p == '-' || *p == '.'))) return;
  if (*p == '-') { neg = true; p++; }
  while (*p >= '0' && *p <= '9') ip = ip * 10 + (*p++ - '0');
  if (*p == '.')
    for (p++; *p >= '0' && *p <= '9'; p++) { fp = fp * 10 + (*p - '0'); fd *= 10; }
  ez_kp_close();
  if (unit) {
    uint64_t m = unit == 1 ? 1000 : unit == 2 ? 1000000 : 1000000000ULL;
    freq_t f = ip * m + fp * m / fd;
    if (f < minFreq) f = minFreq;
    if (f > maxFreq) f = maxFreq;
    if (ez.kp_kind == EZ_KP_HUNT_F) { ez.hunt_f = f; ez_hunt_tune(); }
    else if (ez.kp_kind == EZ_KP_RADIO_F) { ez.radio_f = f; ez_radio_tune(); }
    else if (ez.kp_kind == EZ_KP_DEC_F) { ez_dec.f = f; ez_dec_tune(); }
    else { set_sweep_frequency(ST_CW, f); set_level(get_level()); }
  } else {
    float v = (float)ip + (float)fp / (float)fd;
    set_level((neg ? -v : v) - setting.external_gain);
  }
}

static void ez_kp_touch(int x, int y)
{
  if (y < 80) return;
  int i = ((y - 80) / 60) * 4 + x / 120;
  if (i > 15) return;
  bool lvl = ez.kp_kind == EZ_KP_GEN_L;
  const char *k = ez_kp_keys[lvl][i];
  if (i == 15) { ez_kp_close(); return; }
  if (i == 14) { if (ez.kp_len) ez.kp_buf[--ez.kp_len] = 0; }
  else if ((i % 4) == 3) {
    if (!lvl) { ez_kp_enter(3 - i / 4); return; }
    if (i == 7) { ez_kp_enter(0); return; }
    if (i == 3) {                                              // change the sign
      if (ez.kp_buf[0] == '-') { for (int j = 0; j < ez.kp_len; j++) ez.kp_buf[j] = ez.kp_buf[j + 1]; ez.kp_len--; }
      else if (ez.kp_len < 11) { for (int j = ez.kp_len + 1; j > 0; j--) ez.kp_buf[j] = ez.kp_buf[j - 1]; ez.kp_buf[0] = '-'; ez.kp_len++; }
    }
  } else if (ez.kp_len < 11) {
    if (*k == '.') for (int j = 0; j < ez.kp_len; j++) if (ez.kp_buf[j] == '.') return;
    ez.kp_buf[ez.kp_len++] = *k;
    ez.kp_buf[ez.kp_len] = 0;
  }
  ez_kp_show();
}

//------------------------------------------------------------------ screen changes
static void ez_goto(int s)
{
  int old = ez_screen;
  if (old == EZ_TX) set_external_gain(ez.saved_gain);
  if (old == EZ_HUNT) set_sweep_points(POINTS_COUNT);
  if (old == EZ_RADIO || old == EZ_DECODE) reset_settings(M_LOW);                 // the automatic filter width again
  if (old == EZ_GEN && s != EZ_STOCK) set_mode(M_LOW);        // output off
  ez_screen = s;
  ez.redraw = 1;
  switch (s) {
  case EZ_HOME: case EZ_ABOUT: case EZ_TXWARN: case EZ_ULTRA: case EZ_SAFE:
    pause_sweep();
    break;
  case EZ_TX:
    ez.saved_gain = setting.external_gain;
    ez_tx_enter();
    break;
  case EZ_SCAN: ez_scan_enter(true); break;
  case EZ_HUNT: reset_settings(M_LOW); ez_hunt_tune(); break;
  case EZ_GEN:  ez_gen_enter(); break;
  case EZ_RADIO: ez_radio_tune(); break;
  case EZ_DECODE: ez_dec_tune(); break;
  }
}

void ez_home(void)
{
  ez_hal_leave_stock();
  if (MODE_OUTPUT(setting.mode)) set_mode(M_LOW);
  ez_goto(EZ_HOME);
}

static void ez_draw(void)
{
  switch (ez_screen) {
  case EZ_HOME:   ez_home_draw(); break;
  case EZ_TXWARN: ez_txwarn_draw(); break;
  case EZ_TX:     ez_tx_draw(); break;
  case EZ_SCAN:   ez_scan_draw(); break;
  case EZ_HUNT:   ez_hunt_draw(); break;
  case EZ_GEN:    ez_gen_draw(); break;
  case EZ_ABOUT:  ez_about_draw(); break;
  case EZ_KEYPAD: ez_kp_draw(); break;
  case EZ_RADIO:  ez_radio_draw(); break;
  case EZ_ULTRA:  ez_ultra_draw(); break;
  case EZ_SAFE:   ez_safe_draw(); break;
  case EZ_DECODE: ez_dec_draw(); break;
  }
}

static void ez_home_select(int i)
{
  static const uint8_t target[7] = {EZ_TXWARN, EZ_SCAN, EZ_HUNT, EZ_GEN, EZ_STOCK, EZ_RADIO, EZ_DECODE};
  ez.sel = i;
  if (target[i] == EZ_STOCK) { ez_screen = EZ_STOCK; ez_hal_enter_stock(false); }
  else ez_goto(target[i]);
}

//------------------------------------------------------------------ input
void ez_touch(int x, int y)
{
  if (ez_screen != EZ_HOME && ez_screen != EZ_KEYPAD && y < EZ_TITLE_H && x < 110) { ez_goto(EZ_HOME); return; }
  switch (ez_screen) {
  case EZ_HOME:
    if (y < EZ_TITLE_H && x < 150) ez_goto(EZ_ABOUT);
    else if (y >= 40 && x >= 8) {
      int i = (x - 8) / 157 + ((y - 40) / 139) * 3;
      if (i == 5 && y >= 245) i = 6;
      if (i < 7 && (x - 8) / 157 < 3) ez_home_select(i);
    }
    break;
  case EZ_TXWARN:
    if (y >= 250) ez_goto(x < 308 ? EZ_TX : EZ_HOME);
    break;
  case EZ_TX:
  case EZ_SCAN:
    if (EZ_IN(x, y, 0, 30, 136, 40)) {
      bool tx = ez_screen == EZ_TX;
      uint8_t *b = tx ? &ez.txband : &ez.band;
      *b = ez_band_step(*b, x < 68 ? -1 : 1, tx);
      if (tx) ez_tx_enter(); else ez_scan_enter(false);
      ez.redraw = 1;
    } else if (ez_screen == EZ_TX && EZ_IN(x, y, 344, 30, 136, 40)) {
      ez.att = (ez.att + 1) % sizeof ez_atts;
      set_external_gain(-(float)ez_atts[ez.att]);
      ez.redraw = 1;
    } else if (ez_screen == EZ_SCAN && EZ_IN(x, y, 344, 30, 136, 40)) ez_info_open(EZ_ULTRA);
    else if (ez_screen == EZ_SCAN && EZ_IN(x, y, EZ_PX, EZ_SCAN_Y, EZ_PW, EZ_SCAN_H)) {
      ez.maxhold = !ez.maxhold;
      memset(ez.held, -128, sizeof ez.held);
      ez.stale = 1;                        // drawn again with the next sweep
    }
    else if (ez_screen == EZ_SCAN && EZ_IN(x, y, 4, 232, 472, 70)) {
      int k = (x >= 244) + 2 * (y >= 268);
      if (k < ez.nfound) {                 // straight to the level meter on that signal
        ez.hunt_f = ez.found[k];
        ez_goto(EZ_HUNT);
      }
    }
    break;
  case EZ_SAFE:
    if (y >= 270) ez_goto(ez.info_back);
    break;
  case EZ_ULTRA:
    if (y < 270) break;
    if (x < 216) {                         // as CONFIG > MORE > ENABLE ULTRA of the stock menu
      config.ultra = !config.ultra;
      config_save();
      reset_settings(M_LOW);
      ez.redraw = 1;
    } else if (x < 360) { ez.nospur = !ez.nospur; ez.redraw = 1; }
    else ez_goto(ez.info_back);
    break;
  case EZ_HUNT:
    if (EZ_IN(x, y, 0, 32, 320, 38)) ez_kp_open(EZ_KP_HUNT_F);
    else if (EZ_IN(x, y, 320, 32, 160, 38)) { ez.step = (ez.step + 1) % 5; ez.redraw = 1; }
    else if (EZ_IN(x, y, 0, 70, 180, 38)) { ez.win = (ez.win + 1) % 3; ez_hunt_tune(); ez.redraw = 1; }
    else if (EZ_IN(x, y, 180, 70, 148, 38)) {
      ez.hunt_f = getFrequency(ez_max_index(0, sweep_points - 1));
      ez_hunt_tune();
      ez.redraw = 1;
    } else if (EZ_IN(x, y, 328, 70, 152, 38)) {                // listen to it: the radio band it lies in, else narrow FM
      ez.radio_f = ez.hunt_f;
      ez.rmode = 2;
      for (int i = 0; i < EZ_RBAND_PRESET; i++)
        if (ez.hunt_f >= ez_khz(ez_rbands[i].lo) && ez.hunt_f <= ez_khz(ez_rbands[i].hi)) { ez.rband = i; ez.rmode = ez_rbands[i].mode; }
      ez.rfine = 1;
      ez_goto(EZ_RADIO);
    }
    break;
  case EZ_GEN:
    if (EZ_IN(x, y, 0, 32, 480, 40)) ez_kp_open(EZ_KP_GEN_F);
    else if (EZ_IN(x, y, 320, 72, 160, 40)) { ez.step = (ez.step + 1) % 5; ez.redraw = 1; }
    else if (EZ_IN(x, y, 0, 72, 320, 40)) ez_kp_open(EZ_KP_GEN_L);
    else if (EZ_IN(x, y, 8, 114, 464, 42)) {
      static const int8_t d[4] = {-10, -1, 1, 10};
      ez_gen_set_level(ez_gen_level() + d[(x - 8) / 117 > 3 ? 3 : (x - 8) / 117]);
    } else if (EZ_IN(x, y, 8, 160, 464, 88)) { toggle_mute(); ez_gen_values(); }
    else if (y >= 254 && y < 300) { ez_screen = EZ_STOCK; ez_hal_enter_stock(true); }
    break;
  case EZ_ABOUT:
    if (y >= 270) { if (x < 162) ez_goto(EZ_HOME); else ez_info_open(x < 314 ? EZ_SAFE : EZ_ULTRA); }
    break;
  case EZ_RADIO:
    if (EZ_IN(x, y, 0, 30, 136, 40)) ez_radio_band(x < 68 ? -1 : 1);
    else if (EZ_IN(x, y, 0, 70, 320, 42)) ez_kp_open(EZ_KP_RADIO_F);
    else if (EZ_IN(x, y, 320, 70, 160, 42)) { ez.rfine = !ez.rfine; ez.redraw = 1; }
    else if (EZ_IN(x, y, 0, 112, 122, 40)) {
      ez.rmode = (ez.rmode + 1) % 3;
      ez_radio_tune();
      ez.redraw = 1;
    } else if (EZ_IN(x, y, 122, 112, 118, 40)) { ez.rvol = (ez.rvol + 1) % 5; ez.redraw = 1; }
    else if (EZ_IN(x, y, 240, 112, 240, 40)) ez.seek = x < 358 ? -1 : 1;
    break;
  case EZ_DECODE:
    if (EZ_IN(x, y, 0, 30, 136, 40)) ez_dec_kind(x < 68 ? -1 : 1);
    else if (EZ_IN(x, y, 0, 70, 320, 42)) ez_kp_open(EZ_KP_DEC_F);
    else if (EZ_IN(x, y, 320, 70, 160, 42)) {
      const uint32_t *f = ez_dkinds[ez_dec.kind].f;
      do ez_dec.fi = (ez_dec.fi + 1) % 5; while (f[ez_dec.fi] == 0 || ez_khz(f[ez_dec.fi]) > maxFreq);
      ez_dec.f = ez_khz(f[ez_dec.fi]);
      ez_dec_tune();
      ez.redraw = 1;
    } else if (EZ_IN(x, y, 0, 112, 170, 40)) { ez_dec.thr = (ez_dec.thr + 1) % sizeof ez_dec_thr; ez.redraw = 1; }
    break;
  case EZ_KEYPAD:
    ez_kp_touch(x, y);
    break;
  }
}

// dir: +1 jog right (up), -1 jog left (down)
void ez_jog(int dir)
{
  switch (ez_screen) {
  case EZ_HOME: {
    int old = ez.sel;
    ez.sel = (ez.sel + 7 + dir) % 7;
    ez_home_tile(old);
    ez_home_tile(ez.sel);
    break;
  }
  case EZ_SCAN:
    ez.band = ez_band_step(ez.band, dir, false);
    ez_scan_enter(false);
    ez_scan_row();
    break;
  case EZ_TX:
    ez.txband = ez_band_step(ez.txband, dir, true);
    ez_tx_enter();
    ez.redraw = 1;
    break;
  case EZ_HUNT:
    ez_freq_jog(&ez.hunt_f, dir);
    ez_hunt_tune();
    ez_hunt_freq();
    break;
  case EZ_RADIO:
    ez_radio_move(dir);
    break;
  case EZ_DECODE: {
    freq_t st = ez_dkinds[ez_dec.kind].step;
    ez_dec.f = dir > 0 ? ez_dec.f + st : ez_dec.f > st ? ez_dec.f - st : ez_dec.f;
    ez_dec_tune();
    ez_dec_freq();
    break;
  }
  case EZ_GEN:
    ez_freq_jog(&ez.gen_f, dir);
    set_sweep_frequency(ST_CW, ez.gen_f);
    set_level(get_level());
    ez_gen_values();
    break;
  }
}

void ez_push(void)
{
  switch (ez_screen) {
  case EZ_HOME:   ez_home_select(ez.sel); break;
  case EZ_TXWARN: ez_goto(EZ_TX); break;
  case EZ_HUNT:   ez.hold = -200; break;
  case EZ_GEN:    toggle_mute(); ez_gen_values(); break;
  case EZ_ABOUT:  ez_goto(EZ_HOME); break;
  case EZ_ULTRA: case EZ_SAFE: ez_goto(ez.info_back); break;
  }
}

void ez_long_push(void)
{
  if (ez_screen == EZ_KEYPAD) ez_kp_close();
  else if (ez_screen != EZ_HOME) ez_goto(EZ_HOME);
}

// A change of screen is drawn when the finger goes down, the release is waited for after it
void ez_flush(void)
{
  if (ez_screen != EZ_STOCK && ez.redraw) {
    ez.redraw = 0;
    ez_draw();
  }
}

// Called from the sweep thread after every pass of its loop; completed: a whole new sweep is in actual_t
void ez_run(bool completed)
{
  ez_hal_input();
  if (ez_screen == EZ_STOCK) return;
  if (ez.stale) {
    ez.stale = 0;
    completed = false;
  }
  if (ez.redraw) {
    ez.redraw = 0;
    ez_draw();
    return;                               // the data on hand may be from before the change
  }
  if (ez_screen == EZ_RADIO) {
    ez_radio_listen();
    return;
  }
  if (ez_screen == EZ_DECODE) {
    ez_dec_listen();
    return;
  }
  if (!completed) return;
  switch (ez_screen) {
  case EZ_SCAN: ez_scan_update(); break;
  case EZ_TX:   ez_tx_update(); break;
  case EZ_HUNT: ez_hunt_update(); break;
  }
}
