# tinySA companion

A desktop program for the tinySA and tinySA Ultra on macOS and Linux, written in
Rust. It does the main things the Windows program tinySA-App does: shows the
spectrum on the big screen, runs the signal generator, mirrors and operates the
tinySA's own screen, and saves what you see. With the task-screen firmware of
this repository it also plays the radio through the computer's speakers and
fills the tinySA's station presets.

**[User manual](MANUAL.md)**: every tab and button explained in plain language,
with step-by-step examples and a word list.

It is an independent program, not a port of tinySA-App, and it does not have
everything that one has (see "Not there" below).

![Spectrum, on the built-in demo device](../doc/taskscreens/companion-spectrum.png)

| Generator | Radio and stations |
|---|---|
| ![Generator](../doc/taskscreens/companion-generator.png) | ![Radio](../doc/taskscreens/companion-radio.png) |

The pictures show the built-in demo device.

## What it does

**Decode tab** (needs the task-screen firmware)

Reads slow data out of the level stream (8228 samples a second):

- On/off keyed bursts on 433.92, 315, 868, 915 MHz: pulse view, pulse times,
  bits; Nexus-type temperature/humidity sensors and EV1527 / PT2262
  fixed-code remotes by name.
- Steady bursts (FSK: tyre sensors, car keys) are noted with their length;
  their content is out of reach, as is anything with pulses under 0.3 ms.
- POCSAG pagers: preamble and sync word recognised, speed and length shown,
  messages deliberately not read.
- Morse to text, 8 to 35 words a minute.
- APRS / 1200 baud AX.25 packets (experimental: the tones are read off the
  filter's edge).

Not possible with a tinySA: ADS-B (1 000 000 pulses a second), TPMS content,
SSB voice, FT8.

**Measure and Monitor panels**

![Measure panel](../doc/taskscreens/companion-measure.png)

- Channel power between two markers (or of the whole sweep) and the 99 %
  occupied bandwidth. Needs a fixed RBW.
- Harmonics 2 to 5 of the carrier in dBc with pass or fail against FCC 97.307.
- A limit line with an "over the limit" chip.
- Alerts: a level and a frequency range; each new signal is noted, written to
  `alerts.csv` and beeped.
- Occupancy: what share of the sweeps each frequency was in use.
- Replay of a folder made with Record.
- A band name beside each of the strongest signals (US allocations).
- Up to four bands of your own in the Bands menu, sent to the tinySA's Band
  Scan screen (`band` command of the task-screen firmware).
- Radio: scan through the station list, record the sound to a WAV file, and
  decode US weather radio alerts (SAME) from the sound.

**Ultra mode (tinySA Ultra, above 800 MHz)**

![Ultra mode, 2.4 GHz on the demo device](../doc/taskscreens/companion-ultra.png)

- The Spectrum tab shows whether Ultra mode is enabled, and enables or
  disables it (`ultra on|off`, then `saveconfig`). Enabling first shows what it
  costs and asks for agreement, as the unlock code does on the tinySA. While it
  is disabled, sweeps stop at 800 MHz. The state is read with the `ultra`
  command of the task-screen firmware; stock firmware does not say, and the
  program then shows "State unknown" and allows everything.
- Sweeps up to 12 GHz; presets for ADS-B, 23 cm, GPS L1, 2.4 GHz, 5 GHz Wi-Fi
  and a 0 to 6 GHz survey.
- Spur removal auto, off or on (`spur`).
- Advice that follows the sweep range: slower sweeps, missed bursts, false
  signals from wide signals, a sweep that crosses 800 MHz, lower sensitivity
  above 2.5 and 5.3 GHz, no calibration above 6 GHz, oscillator leakage. Dashed
  lines on the graph mark 800 MHz and 6 GHz, and the status bar says when a
  sweep is in Ultra mode.

**Wi-Fi (when the sweep touches 2.4 or 5 GHz)**

![Wi-Fi channels and a network on the demo device](../doc/taskscreens/companion-wifi.png)

- Channel marks along the top of the graph.
- "Find networks" asks this computer's own Wi-Fi card (`system_profiler` on
  macOS, `nmcli` on Linux) and draws each network as a bar over the part of
  the spectrum it uses, with its name. The tinySA cannot read names: it
  measures power, not data.
- macOS gives network names only to programs with Location permission, which
  this program cannot ask for: there the bars read "name hidden", with channel
  and width. Linux gives the names.
- Wi-Fi is bursts 20 MHz wide or more: use Max hold, and spur removal off with
  a Wi-Fi antenna on the input.

**Prompts and warnings**
- On first start: the safe-use rules, to be read once.
- Before the generator's output is switched on, once for every connection: a
  short check list (shared connector, antennas transmit, start low).
- Radio above 800 MHz, the console, the remote screen and the Device tab each
  say what can go wrong there.

**Spectrum**
- Sweeps any range the tinySA can, again and again or one at a time, with 51 to
  30000 points. Start/stop or centre/span, presets for common bands, or "From
  tinySA" to take the range set on the device. Scroll over the plot to zoom,
  drag to move, PgUp/PgDn to halve or double the span, Esc to stop.
- RBW and attenuation automatic or fixed; LNA on the Ultra.
- Traces: live, max hold, min hold, average over 2 to 64 sweeps (of power).
- Three memories M1 to M3: store the live trace, load or save a CSV file. They
  are kept between runs.
- Normalize: levels relative to the trace as it was, in dB. Auto scale.
- Waterfall under the spectrum.
- Up to eight markers: click the plot to add, click one to select, arrow keys
  move it, Del deletes it. "To peak", and "Delta" to show one relative to
  marker 1. "Follow the strongest signal" reads the peak between two points.
  The marker table and the five strongest signals sit in a panel of fixed
  height under the graph, so adding markers moves nothing.
- A green **Listen** button appears beside a marker or a strongest signal that
  lies in a band that carries sound (AM, shortwave, CB, FM broadcast, airband,
  2 m, marine VHF, weather radio, 70 cm, FRS/GMRS). It goes by the frequency,
  not by what the signal is. It tunes the Radio page to the nearest channel
  in the band's mode and starts playing.
- Saves the sweep as CSV, the window as PNG, or records every sweep to a
  folder. A name you give is written into the files.
- The status bar shows the frequency step, sweep count, speed and battery.

**Generator**
- Switches the tinySA to signal generator and back. Frequency, level (-115 to
  -19 dBm), RF on/off, path Accurate or Cleanest, CW, AM (rate, depth) or FM
  (rate, deviation).
- The output always starts off, Esc switches it off, and it is switched off
  when you leave the page or close the program.

**Radio** (needs the task-screen firmware)
- Plays AM, FM or narrow FM through the computer's speakers, with volume and a
  level meter. The firmware's `audio` command sends the level in the tinySA's
  filter 8333 times a second; that is the sound. Expect AM-radio quality at
  best: the tinySA has no radio detector.
- Station list with names. "Send to tinySA" puts up to 16 of them into the
  Radio screen of the tinySA (band "Presets") and saves them on its SD card as
  `stations.ini`, which the tinySA reads when it is switched on. Without an SD
  card they last until it is switched off.

**Filter suggestions**
- On the Spectrum, Generator and Radio pages a box says which filter or
  attenuator to put on the tinySA for what you are doing: a band-pass filter
  above 800 MHz where the Ultra has no input filter, a low-pass filter for HF
  with an antenna, a low-pass filter behind the generator, an FM band-stop
  filter for airband, and how to tell a real harmonic from one made inside
  the tinySA.

**Safe operation**
- Follows the tinySA wiki's Safe Operation page. A box on the Spectrum page
  works out the external attenuation a source needs (1 W: 40 dB, 10 W: 50 dB,
  100 W: 60 dB) and lists the rules for DC and static.
- Every sweep is checked. Above -25 dBm a yellow note says the tinySA is out of
  its best range. Above 0 dBm a red warning tells you to disconnect or
  attenuate, and the program switches the LNA off and sets the internal
  attenuator to 31 dB by itself (it stays there until you change it). The
  tinySA's own signal at 0 Hz is not counted.
- **This is a warning, not protection.** The program only sees a signal that
  has already reached the tinySA, and only while it sweeps; it cannot see DC or
  static at all. A DC blocker and an attenuator are hardware. The radio's sound
  does have a DC blocker in software (y[n] = x[n] - x[n-1] + 0.995 y[n-1]), but
  that only cleans the sound.

**Remote screen**
- Shows the tinySA's screen live, enlarged. The mouse is your finger: click to
  tap, hold and drag to drag.
- Saves the screen as PNG, with inverted colours if you like.

**Console**
- Sends any command to the tinySA and shows the answer. Up and Down bring back
  earlier commands. Four macro buttons (right click to change one).

**Device**
- What the tinySA says about itself, a plot of the battery voltage, set its
  clock to the computer's time, save its configuration.

Files are saved in `tinySA-captures` in your home folder, named by date and time
(UTC). Settings, stations, macros and the trace memories are kept in
`~/.config/tinysa-companion`.

## Build and run

You need Rust (https://rustup.rs).

```
cd companion
cargo run --release
```

On Linux the window library needs a few system packages first; on Debian or
Ubuntu:

```
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev
```

and your user must be allowed to use serial ports (`sudo usermod -aG dialout $USER`,
then log in again). The tinySA appears as `/dev/ttyACM0` or similar; on macOS as
`/dev/cu.usbmodem...`.

Pick the port at the top left and press **Connect**. **Demo device** connects to a
simulated tinySA instead, to try the program without one.

Options:

```
--demo              open the window connected to a simulated tinySA
--port NAME         open the window and connect to this serial port
--tab NAME          start on this tab: spectrum, generator, radio, screen, console or device
--list              list the serial ports and exit
--selftest [NAME]   without a window: connect, sweep, fetch the screen, play 3 s of radio, report
```

## Good to know

- The program measures with the tinySA's `scanraw` command. That leaves the
  sweep range shown on the tinySA itself alone, but RBW and attenuation are set
  on the tinySA, and stay as you set them here.
- With the task-screen firmware of this repository: use it from the home screen
  or from Full Analyzer. Other task screens set their own filter and take it
  back when you tune.
- A narrow RBW over a wide range is slow, as on the tinySA itself. The program
  waits; pick RBW auto if in doubt.
- Any trouble on the serial link ends the connection instead of guessing.
  Press Connect again.

## Not there

Compared with tinySA-App: no tracking generator with a second tinySA, no
firmware update, no calibration walk-through, no generator sweep or burst, no
linear scale, no appearance or CSV format settings, no phase noise
measurement. The tinySA's own functions for these can be reached through the
remote screen. Wi-Fi names on macOS need a signed app bundle with Location
permission, which this is not.

## How well tested

- 53 automatic tests (`cargo test`): the protocol decoding, the sound path,
  channel power, bandwidth, harmonics, occupancy, a synthetic weather alert
  burst with noise, the WAV header,
  trace maths, the commands sent for presets and the clock, and whole
  conversations with the simulated tinySA: sweep, presets, radio stream,
  generator, a refused scan.
- The Decode tab: every decoder reads its test signal from the simulated
  tinySA through the real stream handling, with noise. Not tried on any real
  signal, nor on the real tinySA, and the tab itself was not looked at (the
  window could not be captured).
- Seen on the simulated tinySA only, not on real signals: the Measure and
  Monitor panels (the alert fired and wrote its file). Not tried at all: the
  station scan, sound recording and replay by hand, and a real weather alert.
- On the simulated tinySA: every page opens and draws; the overload warning and
  guard act when its signals are made stronger (`TINYSA_DEMO_BOOST=45`); the self-test plays its
  test tone through the speakers.
- On a tinySA Ultra (macOS, Apple silicon): connecting, sweeps (450 points over
  0 to 800 MHz in 0.7 s), the live spectrum, the live remote screen, the Device
  page. The radio stream arrives (8228 samples a second measured over 12 s;
  playback follows the real rate) and plays through the speakers. Retuning,
  which stops and restarts the stream, works six times in a row and the link
  is in step afterwards. Presets sent with the `station` commands show on the
  tinySA's Radio screen with their names and are still there after a restart.
  The tinySA accepts every command the Generator page sends (tried with the
  output off) and the clock command.
- **Not judged by ear:** the radio was tried without an antenna, so whether a
  station is understandable through the speakers is not known.
- Not tried on the real tinySA: the generator with its output on, LNA.
- Not tried at all: clicking and dragging in the window (markers, zoom, tapping
  the remote screen, the buttons of the new pages: those were tried through the
  worker and the serial link, not by mouse), saving files, the basic
  tinySA (320x240), and Linux. Nothing in the code is specific to macOS, but
  nobody has built it on Linux.

## How it is put together

| File | What |
|---|---|
| `src/protocol.rs` | The serial protocol: commands, raw scans, screen capture |
| `src/sim.rs` | A simulated tinySA that speaks the same protocol |
| `src/worker.rs` | The thread that owns the device, so a slow sweep never freezes the window |
| `src/audio.rs` | From level samples to sound, and the sound output |
| `src/tips.rs` | The filter suggestions |
| `src/safety.rs` | Safe operation: attenuation needed, overload verdict |
| `src/settings.rs` | The settings file |
| `src/app.rs` | The window (egui) |
| `src/main.rs` | Command line |

GPL-3.0-or-later, like the firmware.
