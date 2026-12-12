/*
 * PC simulator for the task screens: compiles ez_ui.c against a frame buffer and a made up
 * spectrum, plays a list of touches and writes every screen as a BMP file.
 *
 *   make -C sim        (writes PNG files in sim/out on macOS, BMP files elsewhere)
 */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include <math.h>

typedef uint64_t freq_t;
typedef uint16_t pixel_t;

#define LCD_WIDTH  480
#define LCD_HEIGHT 320
#define RGB565(r,g,b)  ( (((g)&0x1c)<<11) | (((b)&0xf8)<<5) | ((r)&0xf8) | (((g)&0xe0)>>5) )
#define S_LARROW   "\032"
#define S_RARROW   "\033"

extern const uint8_t x7x11b_bits[];
extern const uint8_t x10x14_bits[];
#define bFONT_START_CHAR   0x16
#define bFONT_GET_HEIGHT     11
#define bFONT_STR_HEIGHT     11
#define bFONT_GET_DATA(ch)   (  &x7x11b_bits[(ch-bFONT_START_CHAR)*bFONT_GET_HEIGHT])
#define bFONT_GET_WIDTH(ch)  (8-(x7x11b_bits[(ch-bFONT_START_CHAR)*bFONT_GET_HEIGHT]&7))
#define wFONT_START_CHAR   0x16
#define wFONT_GET_HEIGHT     14
#define wFONT_STR_HEIGHT     16
#define wFONT_GET_DATA(ch)   (   &x10x14_bits[(ch-wFONT_START_CHAR)*2*wFONT_GET_HEIGHT  ])
#define wFONT_GET_WIDTH(ch)  (14-(x10x14_bits[(ch-wFONT_START_CHAR)*2*wFONT_GET_HEIGHT+1]&0x7))

//------------------------------------------------------------------ display
static pixel_t fb[LCD_HEIGHT][LCD_WIDTH];
static pixel_t spi_buffer[4096];
pixel_t foreground_color, background_color;
static long fills;

void ili9341_fill(int x, int y, int w, int h)
{
  fills++;
  for (int j = y; j < y + h; j++)
    for (int i = x; i < x + w; i++)
      if (i >= 0 && i < LCD_WIDTH && j >= 0 && j < LCD_HEIGHT) fb[j][i] = background_color;
      else { fprintf(stderr, "fill outside the screen: %d,%d %dx%d\n", x, y, w, h); exit(1); }
}

static void ili9341_bulk(int x, int y, int w, int h)
{
  pixel_t *b = spi_buffer;
  for (int j = y; j < y + h; j++)
    for (int i = x; i < x + w; i++, b++)
      if (i >= 0 && i < LCD_WIDTH && j >= 0 && j < LCD_HEIGHT) fb[j][i] = *b;
      else { fprintf(stderr, "text outside the screen: %d,%d %dx%d\n", x, y, w, h); exit(1); }
}

// The next four are copies of the functions in ili9341.c
void ili9341_blitBitmap(int x, int y, int width, int height, const uint8_t *b)
{
  pixel_t *buf = spi_buffer;
  uint8_t bits = 0;
  for (uint16_t c = 0; c < height; c++) {
    for (uint16_t r = 0; r < width; r++) {
      if ((r&7) == 0) bits = *b++;
      *buf++ = (0x80 & bits) ? foreground_color : background_color;
      bits <<= 1;
    }
  }
  ili9341_bulk(x, y, width, height);
}

void ili9341_drawstring_7x13(const char *str, int x, int y)
{
  while (*str) {
    uint8_t ch = *str++;
    const uint8_t *char_buf = bFONT_GET_DATA(ch);
    uint16_t w = bFONT_GET_WIDTH(ch);
    ili9341_blitBitmap(x, y, w, bFONT_GET_HEIGHT, char_buf);
    x += w;
  }
}

void ili9341_drawstring_10x14(const char *str, int x, int y)
{
  while (*str) {
    uint8_t ch = *str++;
    const uint8_t *char_buf = wFONT_GET_DATA(ch);
    uint16_t w = wFONT_GET_WIDTH(ch);
    ili9341_blitBitmap(x, y, (w<=8) ? 9 : w, wFONT_GET_HEIGHT, char_buf);
    x += w;
  }
}

int ili9341_drawstring_size(const char *str, int x, int y, uint8_t size, int x_max)
{
  while (*str) {
    uint8_t ch = *str++;
    uint16_t *buf = spi_buffer;
    const uint16_t *char_buf = (uint16_t *)wFONT_GET_DATA(ch);
    uint16_t w = wFONT_GET_WIDTH(ch);
    if (x > x_max) return x;
    if (w*size + x > x_max) w = (x_max - x)/size;
    for (int c = 0; c < wFONT_GET_HEIGHT; c++, char_buf++)
      for (int i = 0; i < size; i++) {
        uint16_t bits = *char_buf;bits=(bits>>8)|(bits<<8);
        for (int r = 0; r < w; r++, bits <<= 1)
          for (int j = 0; j < size; j++)
            *buf++ = (0x8000 & bits) ? foreground_color : background_color;
      }
    ili9341_bulk(x, y, w * size, wFONT_GET_HEIGHT * size);
    x += w * size;
  }
  return x;
}

static void save(const char *name)
{
  char path[200];
  snprintf(path, sizeof path, "out/%s.bmp", name);
  FILE *f = fopen(path, "wb");
  if (!f) { perror(path); exit(1); }
  uint32_t size = 54 + LCD_WIDTH * LCD_HEIGHT * 3;
  uint8_t h[54] = {'B','M', size, size>>8, size>>16, size>>24, 0,0,0,0, 54,0,0,0, 40,0,0,0,
                   LCD_WIDTH & 255, LCD_WIDTH >> 8, 0,0, LCD_HEIGHT & 255, LCD_HEIGHT >> 8, 0,0, 1,0, 24,0};
  fwrite(h, 1, 54, f);
  for (int y = LCD_HEIGHT - 1; y >= 0; y--)
    for (int x = 0; x < LCD_WIDTH; x++) {
      pixel_t v = fb[y][x];
      uint8_t p[3] = {(v >> 5) & 0xf8, ((v >> 11) & 0x1c) | ((v << 5) & 0xe0), v & 0xf8};
      fwrite(p, 1, 3, f);
    }
  fclose(f);
  printf("%-22s %ld fills\n", name, fills);
  fills = 0;
}

//------------------------------------------------------------------ the tinySA behind the screens
enum { M_LOW, M_HIGH, M_GENLOW, M_GENHIGH };
#define MODE_OUTPUT(x)  ((x) == M_GENLOW || (x) == M_GENHIGH )
enum { ST_START, ST_STOP, ST_CENTER, ST_SPAN, ST_CW };

static struct { int mode; float external_gain; bool mute; float level; freq_t frequency0, frequency1; } setting;
static int sweep_points = 450;
static float actual_t[450];
static freq_t minFreq = 0, maxFreq = 5340000000ULL;
static bool dirty, sweeping, stock_shown, stock_generator;
static const char TINYSA_VERSION[] = "tinySA4_sim";

static int plot_printf(char *str, int size, const char *fmt, ...)
{
  va_list ap;
  va_start(ap, fmt);
  int n = vsnprintf(str, size, fmt, ap);
  va_end(ap);
  return n;
}
static int adc_vbat_read(void) { return 4012; }
static freq_t getFrequency(int i) { return setting.frequency0 + (setting.frequency1 - setting.frequency0) * i / (sweep_points - 1); }
static void set_sweep_frequency(int type, freq_t f)
{
  if (f > maxFreq) f = maxFreq;
  switch (type) {
  case ST_START: setting.frequency0 = f; if (setting.frequency1 < f) setting.frequency1 = f; break;
  case ST_STOP:  setting.frequency1 = f; if (setting.frequency0 > f) setting.frequency0 = f; break;
  case ST_CW:    setting.frequency0 = setting.frequency1 = f; break;
  }
}
static freq_t get_sweep_frequency(int type) { (void)type; return setting.frequency0 / 2 + setting.frequency1 / 2; }
static float level_min(void) { return -115; }
static float level_max(void) { return -19; }
static void reset_settings(int m)
{
  setting.mode = m;
  setting.mute = true;
  if (MODE_OUTPUT(m)) { setting.frequency0 = setting.frequency1 = 10000000; setting.level = -30; }
}
static void set_mode(int m) { if (setting.mode != m) reset_settings(m); }
static void set_level(float v) { setting.level = v < level_min() ? level_min() : v > level_max() ? level_max() : v; }
static float get_level(void) { return setting.level; }
static void toggle_mute(void) { setting.mute = !setting.mute; }
static void set_external_gain(float g) { setting.external_gain = g; }
static uint32_t rbw_set;
static void set_RBW(uint32_t rbw_x10) { rbw_set = rbw_x10; }
#define POINTS_COUNT 450
static void set_sweep_points(uint16_t n) { sweep_points = n; }
static void pause_sweep(void) { sweeping = false; }
static void resume_sweep(void) { sweeping = true; }

void ez_touch(int x, int y);
void ez_jog(int dir);
void ez_push(void);
void ez_long_push(void);
static void ez_hal_leave_stock(void) { stock_shown = false; }
static void ez_hal_enter_stock(bool generator) { stock_shown = true; stock_generator = generator; }
static void ez_hal_input(void) {}
static float ez_hal_measure(freq_t f);
static freq_t listening_to;
static int listen_calls;
static int listen_gain;
static bool (*listen_tap)(int);
static uint32_t ez_hal_listen(freq_t f, int gain, bool (*tap)(int)) { listening_to = f; listen_gain = gain; listen_tap = tap; listen_calls++; return 8333; }
static bool ez_hal_abort(void) { return false; }

#include "../ez_ui.c"

//------------------------------------------------------------------ signals on the air
typedef struct { double f, level, width; } tone_t;     // Hz, dBm at the connector, Hz
static const tone_t *tones;
static int n_tones;

static double level_at(double f, double rbw)
{
  double p = pow(10, (-150 + 10 * log10(rbw)) / 10);
  for (int k = 0; k < n_tones; k++) {
    double d = fabs(f - tones[k].f) - tones[k].width / 2;
    if (d < 0) d = 0;
    double att = d < rbw / 2 ? 0 : 60 * log10(d / (rbw / 2)) + 6;
    p += pow(10, (tones[k].level - att) / 10);
  }
  return 10 * log10(p);
}

static float ez_hal_measure(freq_t f) { return (float)level_at((double)f, rbw_set * 100.0); }

// Weather radio alert as the audio loop would deliver it: the tones as a level change of amp RSSI
// steps, noise on top, rounded to an eighth of a step. speed is the error of the sample clock.
static unsigned rnd_state = 12345;
static double rnd(void) { rnd_state = rnd_state * 1103515245u + 12345u; return ((rnd_state >> 8) & 0xffff) / 65536.0 - 0.5; }
static double same_ph;
static int same_hits;
static void same_feed(int bit, double seconds, double amp, double noise, double speed)
{
  static double t_left = 0;
  t_left += seconds;
  double dt = speed / 8333.3333;
  while (t_left > 0) {
    double f = bit < 0 ? 0 : bit ? 2083.3333 : 1562.5;
    same_ph += 2 * M_PI * f * dt;
    double v = (bit < 0 ? 0 : amp * sin(same_ph)) + noise * (rnd() + rnd() + rnd()) * 2;
    if (ez_same_sample((int)(floor(v * 8 + 0.5) * 32))) same_hits++;
    t_left -= dt;
  }
}
static void same_burst(const char *text, double amp, double noise, double speed)
{
  for (int rep = 0; rep < 3; rep++) {
    for (int i = 0; i < 16 + (int)strlen(text); i++) {
      int c = i < 16 ? 0xAB : (unsigned char)text[i - 16];
      for (int b = 0; b < 8; b++) same_feed((c >> b) & 1, 1 / 520.8333, amp, noise, speed);
    }
    same_feed(-1, 1.0, amp, noise, speed);
  }
}

static void sweep(void)
{
  double step = (double)(setting.frequency1 - setting.frequency0) / (sweep_points - 1);
  double rbw = step < 3000 ? 3000 : step;
  for (int i = 0; i < sweep_points; i++) {
    double f = (double)getFrequency(i);
    double p = pow(10, (-150 + 10 * log10(rbw) + (rand() % 60) / 10.0 - 3) / 10);    // noise
    for (int k = 0; k < n_tones; k++) {
      double d = fabs(f - tones[k].f) - tones[k].width / 2;
      if (d < 0) d = 0;
      double att = d < rbw / 2 ? 0 : 60 * log10(d / (rbw / 2)) + 6;                    // filter skirt
      p += pow(10, (tones[k].level - att) / 10);
    }
    actual_t[i] = 10 * log10(p) - setting.external_gain;
  }
}

static void run(int sweeps)
{
  ez_run(false);
  for (int i = 0; i < sweeps; i++) {
    if (sweeping && !MODE_OUTPUT(setting.mode)) sweep();
    ez_run(sweeping);
  }
}

static void expect(bool ok, const char *what)
{
  if (!ok) { fprintf(stderr, "FAILED: %s\n", what); exit(1); }
  printf("  ok: %s\n", what);
}

int main(void)
{
  static const tone_t air[] = {
    {145.050e6, -62, 0}, {146.520e6, -48, 12e3}, {147.330e6, -71, 12e3}, {144.390e6, -85, 0},
    {88.5e6, -45, 180e3}, {94.9e6, -38, 180e3}, {101.1e6, -52, 180e3}, {105.7e6, -60, 180e3}, {98.3e6, -70, 180e3},
  };
  // 5 W on 20m through 40 dB: +37 dBm, harmonics at -52, -61, -75, -80 dBc
  static const tone_t tx_good[] = { {14.2e6, 37 - 40, 0}, {28.4e6, -15 - 40, 0}, {42.6e6, -24 - 40, 0}, {56.8e6, -38 - 40, 0}, {71.0e6, -43 - 40, 0} };
  static const tone_t tx_bad[]  = { {14.2e6, 37 - 40, 0}, {28.4e6, -15 - 40, 0}, {42.6e6, 2 - 40, 0}, {56.8e6, -38 - 40, 0} };
  tones = air; n_tones = sizeof air / sizeof air[0];

  ez_home();
  run(1);
  expect(ez_screen == EZ_HOME && !sweeping, "starts in the home screen with the sweep paused");
  save("01_home");
  ez_jog(1); ez_jog(1);
  expect(ez.sel == 2, "jog moves the selection");
  save("02_home_jog");

  ez_touch(240, 100);                                   // Band Scan
  run(1);
  save("03_scan_start");
  run(3);
  expect(ez_screen == EZ_SCAN && sweeping, "band scan sweeps");
  save("04_scan_2m");
  for (int i = 0; i < 40 && strcmp(ez_bands[ez.band].name, "FM radio"); i++) ez_touch(40, 48);
  run(3);
  expect(setting.frequency0 == 87500000 && setting.frequency1 == 108000000, "band buttons tune the band");
  save("05_scan_fm");
  tones = NULL; n_tones = 0;
  ez_jog(-1);
  run(3);
  save("06_scan_empty");
  ez_long_push();
  run(1);
  expect(ez_screen == EZ_HOME && !sweeping, "long press goes home and pauses");

  ez_touch(80, 100);                                    // Transmitter Check
  run(1);
  save("07_tx_warning");
  expect(ez_screen == EZ_TXWARN && !sweeping, "warning first, nothing sweeps");
  setting.external_gain = 3;                            // a setting of the user, to be given back
  ez_touch(100, 280);
  run(3);
  expect(ez_screen == EZ_TX && setting.external_gain == -40, "attenuator is counted in");
  expect(setting.frequency0 == 7000000 && setting.frequency1 == 75337500, "sweep covers half the band to the 5th harmonic");
  save("08_tx_waiting");
  tones = tx_good; n_tones = 5;
  run(2);
  save("09_tx_pass");
  tones = tx_bad; n_tones = 4;
  run(2);
  save("10_tx_fail");
  tones = NULL; n_tones = 0;
  run(2);
  save("11_tx_unkeyed_keeps_result");
  ez_touch(400, 48);                                    // ATTEN -> 50 dB
  run(2);
  expect(setting.external_gain == -50, "ATTEN steps");
  ez_touch(30, 10);
  run(1);
  expect(ez_screen == EZ_HOME && setting.external_gain == 3, "leaving gives the external gain back");

  static const tone_t bug[] = { {146.480e6, -67.3, 0} };
  tones = bug; n_tones = 1;
  ez_touch(400, 100);                                   // Signal Hunt
  run(30);
  save("12_hunt");
  ez_touch(250, 88);                                    // GO TO PEAK
  run(2);
  expect(ez.hunt_f > 146470000 && ez.hunt_f < 146490000, "go to peak tunes to the signal");
  ez_jog(1);
  expect(ez.hunt_f > 146570000, "jog steps the frequency");
  ez_touch(100, 50);                                    // frequency -> keypad
  run(1);
  save("13_keypad_empty");
  ez_touch(60, 230); ez_touch(60, 110); ez_touch(300, 170); ez_touch(60, 290); ez_touch(180, 170);   // 1 7 6 . 5
  run(1);
  save("14_keypad_typed");
  ez_touch(420, 170);                                   // MHz
  run(40);
  expect(ez_screen == EZ_HUNT && ez.hunt_f == 176500000, "keypad sets the frequency");
  expect(sweep_points == 51, "hunt sweeps few points");
  save("15_hunt_after_keypad");
  ez_touch(30, 10);

  run(1);
  expect(sweep_points == 450, "leaving hunt gives the 450 points back");
  ez_touch(80, 250);                                    // Signal Generator
  run(2);
  expect(ez_screen == EZ_GEN && setting.mode == M_GENLOW && setting.mute, "generator starts with the output off");
  save("16_gen_off");
  ez_touch(240, 200);
  run(1);
  expect(!setting.mute, "tap switches the output on");
  ez_touch(300, 130); ez_touch(420, 130);               // +1, +10
  expect(setting.level == -19, "level buttons stop at the maximum");
  ez_touch(100, 90);                                    // level keypad
  run(1);
  ez_touch(60, 110); ez_touch(180, 290); ez_touch(420, 110);     // 7 0 +/-
  run(1);
  save("17_keypad_level");
  ez_touch(420, 170);
  run(1);
  expect(setting.level == -73, "keypad sets the level, less the external gain of 3 dB as the stock form does");
  ez_touch(100, 50);
  ez_touch(60, 170); ez_touch(60, 170); ez_touch(60, 110); ez_touch(60, 290); ez_touch(180, 230); ez_touch(420, 170);  // 447.2 MHz
  run(1);
  expect(setting.frequency0 == 447200000, "keypad sets the generator frequency");
  save("18_gen_on");
  ez_touch(240, 275);                                   // MORE
  expect(ez_screen == EZ_STOCK && stock_shown && stock_generator && !setting.mute, "MORE hands over to the stock generator form, output untouched");
  ez_home();
  run(1);
  expect(ez_screen == EZ_HOME && setting.mode == M_LOW, "home from the stock generator switches the output off");

  ez_touch(30, 10);                                     // About, at the left of the home title
  run(1);
  expect(ez_screen == EZ_ABOUT, "About opens from the home title");
  save("19_about");
  ez_push();
  run(1);

  tones = air; n_tones = sizeof air / sizeof air[0];
  ez_touch(400, 250);                                   // Radio
  run(2);
  expect(ez_screen == EZ_RADIO && !sweeping && rbw_set == 3000, "radio starts on FM broadcast, wide filter, no sweep");
  expect(listening_to == 87500000 + 150000, "FM is tuned to the edge of the filter");
  save("20_radio_start");
  ez_touch(400, 130);                                   // SEEK up
  run(2);
  expect(ez.radio_f == 88500000, "seek stops at the first station");
  save("21_radio_fm_station");
  ez_touch(400, 130);
  run(2);
  expect(ez.radio_f == 94900000, "seek goes on to the next station");
  ez_jog(1);
  run(1);
  expect(ez.radio_f == 95000000 && listening_to == 95150000, "jog steps 100 kHz and retunes");
  ez_touch(400, 90); run(1);                            // STEP -> 1 kHz
  ez_jog(-1); run(1);
  expect(ez.radio_f == 94975000, "fine step for FM is 25 kHz");
  expect(listen_gain == 64, "volume starts at 3");
  ez_touch(180, 130); run(1);                           // VOL
  expect(listen_gain == 128, "VOL turns the sound up");
  save("23_radio_vol");
  ez_touch(40, 48);                                     // band left: AM broadcast
  run(2);
  expect(ez.radio_f == 530000 && rbw_set == 100 && listening_to == 530000, "AM broadcast: 10 kHz filter, tuned on frequency");
  save("22_radio_am");
  ez_touch(100, 90);                                    // frequency keypad
  ez_touch(60, 230); ez_touch(180, 290); ez_touch(60, 230); ez_touch(180, 290); ez_touch(420, 230);   // 1010 kHz
  run(2);
  expect(ez_screen == EZ_RADIO && ez.radio_f == 1010000 && listening_to == 1010000, "keypad tunes the radio");
  ez_touch(80, 130);                                    // MODE -> FM
  run(2);
  expect(rbw_set == 3000 && listening_to == 1160000, "MODE changes filter and offset");
  ez_touch(40, 48); run(2);                             // band left from AM: weather
  expect(ez.rband == EZ_RBAND_WX && ez.radio_f == 162400000 && rbw_set == 300 && listen_tap == ez_same_sample,
         "weather band: NFM and the alert decoder listens");
  save("24_radio_weather_waiting");
  const char *rwt = "ZCZC-WXR-RWT-048453-048491-048209+0030-3461815-KEC8/NWS-";
  same_feed(-1, 20, 0, 1.0, 1);
  expect(same_hits == 0 && ez_same.msg[0] == 0, "20 s of noise is not an alert");
  same_burst(rwt, 3, 0.3, 1);
  expect(same_hits == 3 && strcmp(ez_same.msg, rwt) == 0, "alert decoded from all three bursts");
  run(1);
  save("25_radio_weather_test");
  const char *tor = "ZCZC-WXR-TOR-048453+0045-3462030-KEC8/NWS-";
  same_hits = 0; same_burst(tor, 1.0, 0.5, 1.012);
  expect(same_hits >= 1 && strcmp(ez_same.msg, tor) == 0, "weak, noisy alert with the sample clock 1.2% off");
  run(1);
  save("26_radio_weather_tornado");
  same_hits = 0; same_burst(tor, 3, 0.3, 0.985);
  expect(same_hits == 3, "sample clock 1.5% slow");
  same_hits = 0; same_burst("ZCZC-WXR-T\x01R-048453+0045-3462030-KEC8/NWS-", 3, 0.3, 1);
  expect(same_hits == 0, "a damaged alert is dropped");
  same_hits = 0; same_burst("NNNN", 3, 0.3, 1);
  expect(same_hits == 3 && ez_same.eom, "end of message seen");
  run(1);
  save("27_radio_weather_ended");
  ez_touch(100, 48); run(2);                            // band right: back to AM
  expect(listen_tap == NULL, "no decoder outside the weather band");
  int calls = listen_calls;
  ez_long_push();
  run(2);
  expect(ez_screen == EZ_HOME && listen_calls == calls, "home stops the listening");

  ez_touch(240, 250);                                   // Full Analyzer
  expect(ez_screen == EZ_STOCK && stock_shown && !stock_generator, "Full Analyzer hands over to the stock screens");
  printf("all checks passed\n");
  return 0;
}
