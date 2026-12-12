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
#define EZ_STATIONS 16
typedef struct { uint32_t khz; uint8_t mode; char name[15]; } ez_station_t;
#define EZ_CUSTOM 4
typedef struct { uint32_t lo, hi; char name[12]; } ez_custom_t;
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
static struct { bool ultra; } config = { true };
static int config_saves, spur_set = 2;
enum { S_OFF = 0, S_ON = 1, S_AUTO_OFF = 2, S_AUTO_ON = 3 };
static int config_save(void) { config_saves++; return 0; }
static void set_spur(int v) { spur_set = v; }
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
  spur_set = S_AUTO_OFF;
  maxFreq = config.ultra ? 5340000000ULL : 800000000ULL;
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
static int32_t sim_level;
static int32_t ez_hal_level(void) { return sim_level; }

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

// Signals for the Decode screen, as the listening loop would hand them over: dB above a floor
// of -95 dBm, with noise that grows smaller as the signal grows, in RSSI steps of 0.5 dB / 256.
static int dec_hits;
static double dec_t;                                    // microseconds left over
static void dec_feed(double db)
{
  double v = -95 + db + rnd() * 5 / (1 + db / 6);
  sim_level = (int32_t)((v + 130) * 512);
  if (ez_dec_sample(0)) { dec_hits++; ez_dec.fresh = 0; ez_dec.idle = 0; }
}
static void dec_piece(bool on, double us, double db)
{
  for (dec_t += us; dec_t > 0; dec_t -= 1e6 / EZ_DEC_RATE) dec_feed(on ? db : 0);
}
static void dec_nexus(int id, int tenths, int hum, int ch)
{
  uint64_t v = (uint64_t)id << 28 | 2ULL << 26 | (uint64_t)(ch - 1) << 24 | (uint64_t)(tenths & 0xFFF) << 12 | 0xF << 8 | hum;
  for (int rep = 0; rep < 6; rep++) {
    for (int i = 35; i >= 0; i--) { dec_piece(true, 500, 35); dec_piece(false, v >> i & 1 ? 2000 : 1000, 0); }
    dec_piece(true, 500, 35); dec_piece(false, 4000, 0);
  }
}
static void dec_ev1527(uint32_t word)
{
  for (int rep = 0; rep < 8; rep++) {
    for (int i = 23; i >= 0; i--) { int one = word >> i & 1; dec_piece(true, one ? 1050 : 350, 40); dec_piece(false, one ? 350 : 1050, 0); }
    dec_piece(true, 350, 40); dec_piece(false, 31 * 350, 0);
  }
}
static void dec_morse(const char *text, double wpm)
{
  double dot = 1.2e6 / wpm;
  for (; *text; text++) {
    unsigned code = 0;
    for (unsigned i = 0; i < sizeof ez_morse; i += 2) if (ez_morse[i + 1] == *text) code = ez_morse[i];
    if (code == 0) { dec_piece(false, 4 * dot, 0); continue; }
    int top = 31 - __builtin_clz(code);
    for (int i = top - 1; i >= 0; i--) { dec_piece(true, code >> i & 1 ? 3 * dot : dot, 25); dec_piece(false, dot, 0); }
    dec_piece(false, 2 * dot, 0);
  }
  dec_piece(false, 8 * dot, 0);
}
static void dec_pocsag(double baud, int batches)
{
  for (int i = 0; i < 576; i++) dec_piece(true, 1e6 / baud, i % 2 ? 17 : 23);
  for (int b = 0; b < batches; b++)
    for (int w = 0; w < 17; w++)
      for (int i = 31; i >= 0; i--) dec_piece(true, 1e6 / baud, (w ? 0x7A89C197u : 0x7CD215D8u) >> i & 1 ? 23 : 17);
}
static uint8_t aprs_bits[3000];
static void dec_aprs(const char *info, double speed)
{
  uint8_t f[200] = {'A' << 1, 'P' << 1, 'R' << 1, 'S' << 1, ' ' << 1, ' ' << 1, 0x60,
                    'N' << 1, '0' << 1, 'C' << 1, 'A' << 1, 'L' << 1, 'L' << 1, 0x60 | 9 << 1 | 1, 0x03, 0xF0};
  int n = 16, nb = 0, ones = 0;
  while (*info) f[n++] = *info++;
  uint16_t fcs = ~ez_dec_crc(f, n);
  f[n++] = fcs & 255; f[n++] = fcs >> 8;
  for (int k = 0; k < 30; k++) for (int i = 0; i < 8; i++) aprs_bits[nb++] = 0x7E >> i & 1;
  for (int k = 0; k < n; k++)
    for (int i = 0; i < 8; i++) {
      int bit = f[k] >> i & 1;
      aprs_bits[nb++] = bit;
      ones = bit ? ones + 1 : 0;
      if (ones == 5) { aprs_bits[nb++] = 0; ones = 0; }
    }
  for (int k = 0; k < 3; k++) for (int i = 0; i < 8; i++) aprs_bits[nb++] = 0x7E >> i & 1;
  double ph = 0, rate = EZ_DEC_RATE * speed;
  int tone = 1, at = -1;
  for (int k = 0; k < (int)(nb * rate / 1200); k++) {
    int i = (int)(k * 1200 / rate);
    if (i != at) { at = i; if (!aprs_bits[i]) tone = !tone; }
    ph += 2 * M_PI * (tone ? 1200 : 2200) / rate;
    dec_feed(25 + 2.5 * sin(ph));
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

static void expect2(bool ok) { if (!ok) { fprintf(stderr, "FAILED: a band above 800 MHz without Ultra mode\n"); exit(1); } }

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
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "FM radio"); i++) ez_touch(40, 48);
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
  ez_touch(400, 200);                                   // Radio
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
  ez_touch(100, 48); run(2);                            // band right: no presets yet, so on to AM
  expect(ez.rband == 0 && listen_tap == NULL, "without presets the preset band is skipped; no decoder outside the weather band");
  ez_stations[0] = (ez_station_t){ 88500, 1, "KUT Austin" };
  ez_stations[1] = (ez_station_t){ 1010, 0, "News 1010" };
  ez_station_count = 2;
  ez_touch(40, 48); run(2);                             // band left from AM: presets
  expect(ez.rband == EZ_RBAND_PRESET && ez.radio_f == 88500000 && ez.rmode == 1 && listening_to == 88650000, "preset band starts on the first station");
  save("28_radio_preset");
  ez_jog(1); run(2);
  expect(ez.radio_f == 1010000 && ez.rmode == 0 && rbw_set == 100, "jog goes to the next preset, with its mode");
  ez_jog(1); run(2);
  expect(ez.radio_f == 88500000, "and around to the first");
  ez_touch(100, 48); run(2);                            // band right: AM broadcast
  int calls = listen_calls;
  ez_long_push();
  run(2);
  expect(ez_screen == EZ_HOME && listen_calls == calls, "home stops the listening");

  // Decode: sensors and remotes, Morse, pagers, packet
  ez_touch(400, 280);                                   // the lower half of the last tile
  run(2);
  expect(ez_screen == EZ_DECODE && !sweeping && rbw_set == 6000 && listening_to == 433920000 && listen_tap == ez_dec_sample,
         "Decode opens on 433.92 MHz with the widest filter, listening");
  save("40_decode");
  dec_hits = 0;
  dec_piece(false, 3e6, 0);
  expect(ez_dec.found == 0, "3 s of noise is nothing");
  dec_nexus(77, -53, 61, 2);
  dec_piece(false, 5e5, 0);
  expect(ez_dec.found == 1 && strstr(ez_dec.msg[0], "Thermometer -5.3 C  61%  channel 2  id 77  sent 3x") != NULL, ez_dec.msg[0]);
  ez_dec_show(); save("41_decode_thermometer");
  dec_ev1527(0xA5C3E4);
  dec_piece(false, 5e5, 0);
  expect(ez_dec.found == 2 && strstr(ez_dec.msg[0], "fixed code A5C3E button 4, sent 5x") != NULL, ez_dec.msg[0]);
  ez_dec_show(); save("42_decode_remote");
  dec_piece(true, 14000, 30);
  dec_piece(false, 5e5, 0);
  expect(ez_dec.found == 3 && strncmp(ez_dec.msg[0], "Steady burst", 12) == 0 && strncmp(ez_dec.msg[1], "1", 1) == 0, "a steady burst (tyre sensor) is told apart");
  ez_dec_show(); save("43_decode_steady");
  ez_touch(400, 90);                                    // NEXT FREQ
  run(2);
  expect(listening_to == 315000000, "NEXT FREQ goes to 315 MHz");
  ez_touch(100, 48); run(2);                            // kind right: pagers
  expect(ez_dec.kind == EZ_DK_PAGER && rbw_set == 300 && listening_to == 152840000 + 15000, "pagers: narrow filter, tuned to its edge");
  static const int bauds[3] = {512, 1200, 2400};
  for (int i = 0; i < 3; i++) {
    dec_piece(false, 1e6, 0);
    dec_pocsag(bauds[i], 2);
    dec_piece(false, 4e6, 0);
    char want[40];
    snprintf(want, sizeof want, "%d baud, 2 batches", bauds[i]);
    expect(ez_dec.found == i + 1 && strstr(ez_dec.msg[0], want) != NULL, want);
  }
  ez_dec_show(); save("44_decode_pager");
  dec_piece(false, 20e6, 0);
  expect(ez_dec.found == 3, "20 s of noise is no pager");
  ez_touch(100, 48); run(2);                            // Morse
  expect(ez_dec.kind == EZ_DK_MORSE && rbw_set == 30 && listening_to == 7030000, "Morse: 3 kHz filter on 7.030 MHz");
  dec_piece(false, 1e6, 0);
  dec_morse("CQ CQ DE W1AW K", 13);
  expect(strcmp(ez_dec.text, "CQ CQ DE W1AW K ") == 0, ez_dec.text);
  ez_jog(1); run(1);
  expect(listening_to == 7030100 && ez_dec.text[0] == 0, "the jog tunes Morse in steps of 100 Hz and starts afresh");
  dec_piece(false, 1e6, 0);
  dec_morse("TEST 599 5NN", 28);
  expect(strcmp(ez_dec.text, "TEST 599 5NN ") == 0, ez_dec.text);
  dec_morse("E E DE W1AW", 14);
  expect(strstr(ez_dec.text, "DE W1AW ") != NULL, "a slower sender is followed after a sign or two");
  ez_dec_show(); save("45_decode_morse");
  ez_touch(100, 48); run(2);                            // APRS
  expect(ez_dec.kind == EZ_DK_APRS && listening_to == 144390000 + 15000, "APRS on 144.390 MHz, on the filter's edge");
  dec_piece(false, 1e6, 0);
  dec_aprs("!3015.00N/09745.00W>test", 1.0);
  dec_piece(false, 3e5, 0);
  expect(ez_dec.found == 1 && strcmp(ez_dec.msg[0], "N0CALL-9>APRS: !3015.00N/09745.00W>test") == 0, ez_dec.msg[0]);
  dec_aprs("!3015.00N/09745.00W>the sample clock is 1.2 percent off", 1.012);
  dec_piece(false, 3e5, 0);
  dec_aprs("!3015.00N/09745.00W>or 1.2 percent off the other way", 0.988);
  dec_piece(false, 3e5, 0);
  expect(ez_dec.found == 3, "packets with the sample clock 1.2% off either way");
  ez_dec_show(); save("46_decode_aprs");
  dec_piece(false, 20e6, 0);
  expect(ez_dec.found == 3, "20 s of noise is no packet");
  ez_touch(60, 130); run(1);                            // SIGNAL
  expect(ez_dec.thr == 1, "SIGNAL changes the level that counts");
  ez_touch(160, 90); run(1);                            // the frequency: keypad
  ez_touch(60, 230); ez_touch(60, 170); ez_touch(60, 170); ez_touch(420, 170);     // 144 MHz
  run(2);
  expect(ez_screen == EZ_DECODE && listening_to == 144000000 + 15000, "the keypad tunes it");
  ez_long_push();
  run(2);
  calls = listen_calls;
  run(2);
  expect(ez_screen == EZ_HOME && listen_calls == calls, "home ends the listening");
  save("47_home");

  // Ultra mode, safe use and the advice line of the band scan
  static const tone_t wifi[] = { {2437e6, -58, 0}, {2462e6, -70, 0}, {98.1e6, -20, 180e3}, {433.92e6, 3, 0} };
  tones = wifi; n_tones = 4;
  ez_touch(40, 10);                                     // Safety, About
  run(1);
  ez_touch(240, 290);                                   // SAFE USE
  run(1);
  expect(ez_screen == EZ_SAFE && !sweeping, "About opens the safe use page");
  save("30_safe_use");
  ez_push();
  run(1);
  expect(ez_screen == EZ_ABOUT, "and comes back to About");
  ez_long_push();
  ez_touch(240, 100);                                   // Band Scan
  run(2);
  ez_touch(400, 48);                                    // ULTRA ON
  run(1);
  expect(ez_screen == EZ_ULTRA && !sweeping, "the Ultra button of the band scan opens the Ultra page");
  save("31_ultra_enabled");
  ez_touch(100, 290);                                   // DISABLE ULTRA
  run(1);
  expect(!config.ultra && config_saves == 1 && maxFreq == 800000000ULL, "Ultra mode is switched off and saved");
  save("32_ultra_disabled");
  ez_touch(420, 290);                                   // BACK
  run(2);
  expect(ez_screen == EZ_SCAN && sweeping, "back in the band scan");
  for (int i = 0; i < EZ_BANDS + 2; i++) { ez_jog(1); expect2(ez_b(ez.band)->hi <= EZ_ULTRA_KHZ); }
  printf("  ok: no band above 800 MHz without Ultra mode\n");
  ez_touch(400, 48);
  run(1);
  ez_touch(100, 290);                                   // I AGREE: ENABLE
  ez_touch(280, 290);                                   // SPUR OFF
  run(1);
  expect(config.ultra && config_saves == 2 && ez.nospur, "Ultra mode on again, spur removal off");
  ez_touch(420, 290);
  run(1);
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "2.4 GHz"); i++) ez_jog(1);
  run(3);
  expect(setting.frequency0 == 2400000000ULL && spur_set == S_OFF, "an Ultra band is scanned without spur removal when asked");
  save("33_scan_ultra_spur_off");
  ez_touch(400, 48);
  run(1);
  ez_touch(280, 290);                                   // SPUR AUTO
  ez_touch(420, 290);
  run(3);
  expect(!ez.nospur && spur_set == S_AUTO_OFF && ez.nfound == 2, "spur removal automatic again, two signals listed");
  save("34_scan_ultra");
  ez_touch(240, 150);                                   // the plot: max hold
  run(2);
  tones = NULL; n_tones = 0;
  run(2);
  expect(ez.maxhold && ez.held[EZ_PW * 37 / 100] > -70 && ez.held[10] < -80, "max hold keeps a signal that is gone");
  save("34b_scan_max_hold");
  tones = wifi; n_tones = 4;
  ez_touch(240, 150);
  run(2);
  expect(!ez.maxhold, "and is switched off again");
  ez_touch(100, 250);                                   // the first signal of the list
  run(3);
  expect(ez_screen == EZ_HUNT && ez.hunt_f > 2436000000ULL && ez.hunt_f < 2438000000ULL, "a tap on a listed signal hunts it");
  save("34c_hunt_window_power");
  ez.hunt_f = 98100000; ez_hunt_tune();
  ez_touch(400, 88);                                    // LISTEN
  run(2);
  expect(ez_screen == EZ_RADIO && ez.radio_f == 98100000 && ez.rband == 1 && ez.rmode == 1, "LISTEN opens the radio on the hunted frequency, FM in the FM band");
  ez_long_push();
  ez_custom_count = 1; ez_custom[0].lo = 433000; ez_custom[0].hi = 435000; strcpy(ez_custom[0].name, "My remotes");
  ez_touch(240, 100);
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "My remotes"); i++) ez_jog(1);
  run(3);
  expect(setting.frequency0 == 433000000 && setting.frequency1 == 435000000, "a band of the user's own is in the list");
  save("34d_scan_own_band");
  ez_custom_count = 0;
  ez_jog(1); run(2);
  expect(ez.band < EZ_BANDS, "and gone when it is taken away");
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "2.4 GHz"); i++) ez_jog(1);
  run(3);
  ez_touch(100, 250);
  run(3);
  ez_long_push();
  ez_touch(240, 100);
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "FM radio"); i++) ez_jog(1);
  run(3);
  save("35_scan_strong");
  for (int i = 0; i < 40 && strcmp(ez_b(ez.band)->name, "70cm"); i++) ez_jog(1);
  run(3);
  save("36_scan_too_strong");
  ez_long_push();
  ez_touch(80, 250);                                    // Signal Generator
  run(1);
  expect(ez_screen == EZ_GEN, "generator");
  save("37_generator");
  ez.gen_f = 2450000000ULL; set_sweep_frequency(ST_CW, ez.gen_f); ez_gen_values();
  save("38_generator_ultra");
  ez_long_push();
  run(1);

  ez_touch(240, 250);                                   // Full Analyzer
  expect(ez_screen == EZ_STOCK && stock_shown && !stock_generator, "Full Analyzer hands over to the stock screens");
  printf("all checks passed\n");
  return 0;
}
