# Task screens for the tinySA Ultra

A home menu and five task screens in front of the stock tinySA Ultra firmware:
pick a job, read the answer. Nothing of the stock firmware is removed. The full
analyzer, with every menu, calibration, self test, storage and PC command, is
one tap away.

| Home (on the unit) | Band Scan | Transmitter Check |
|---|---|---|
| ![Home](doc/taskscreens/unit-home.png) | ![Band Scan](doc/taskscreens/sim-band-scan-2m.png) | ![Transmitter Check](doc/taskscreens/sim-tx-pass.png) |

| Signal Hunt | Signal Generator | Radio |
|---|---|---|
| ![Signal Hunt](doc/taskscreens/sim-signal-hunt.png) | ![Signal Generator](doc/taskscreens/sim-generator-on.png) | ![Radio](doc/taskscreens/sim-radio-fm.png) |

The stock analyzer is still there, unchanged:

![Stock analyzer](doc/taskscreens/unit-stock-analyzer.png)

Built on the [tinySA firmware](https://github.com/erikkaashoek/tinySA) by Erik
Kaashoek (v1.4-345), which is based on NanoVNA by edy555. This is an
independent project and is not affiliated with or endorsed by tinySA.org;
tinySA is a trademark of its owner. The stock firmware's own README is kept as
[doc/README-tinySA.md](doc/README-tinySA.md).

## Status: experimental

- It runs on **one** tinySA Ultra (hardware V0.4.5.1.1). Every screen was
  opened on that unit and its owner confirmed that touch and the jog button
  work.
- **No reading has been checked against a known signal yet.** Transmitter
  Check in particular has only seen made-up signals in the simulator. Treat its
  pass or fail as a hint until you have compared it with the stock analyzer.
- **The Radio screen is barely tested by ear.** A first try without a proper
  antenna gave faint audio; the volume control was added after that and has
  not been listened to yet. How good it sounds, FM above all, is unknown.
- **The Decode screen has only read made-up signals in the simulator.** None
  of its four decoders has seen a real signal, and it has not run on the unit.
- The tinySA Ultra+ and the basic tinySA are untested. The screens are built
  for the Ultra's 480x320 display only.
- There is no ready-made binary yet; you build it yourself (below).

About the pictures: files named `unit-...` are screen captures from the real
unit, taken with nothing connected to the input, so they show only noise. Files
named `sim-...` come from the PC simulator, which runs the same screen code
against made-up signals.

## The screens

### Home

Seven tiles (Radio and Decode share the last place). Tap one, or move with the jog switch and press it. On any task
screen, tap **HOME** at the top left or hold the jog button in for a second.
**About** at the top left of the home screen shows the firmware version and
the battery voltage.

### Band Scan

![Band Scan, FM broadcast](doc/taskscreens/sim-band-scan-fm.png)
![Band Scan on the unit, no antenna](doc/taskscreens/unit-band-scan.png)

Pick a band with the arrow buttons or the jog switch. The screen shows the
spectrum of the band and lists the four strongest signals with frequency and
level in dBm, numbered on the plot. A signal counts when it is at least 10 dB
above the average level of the sweep.

29 presets: 160m to 23cm, CB, FM broadcast, airband, marine VHF, GMRS/FRS,
LoRa 868, 33cm/915, ADS-B 1090, GPS L1, 2.4 GHz, 5 GHz Wi-Fi, and three wide
ones (HF 1-30 MHz, VHF/UHF 30-800 MHz, 0.8-5.3 GHz). Bands above 800 MHz
appear only when Ultra mode is enabled.

Tap a signal in the list to open Signal Hunt on it.

The line at the bottom is advice. A signal of 0 dBm or more turns it red
("TOO STRONG"), one above -25 dBm yellow, and in a band above 800 MHz it says
what Ultra mode costs. Signal Hunt shows the same level warnings.

Tap the plot for **max hold**: a yellow mark stays at the highest level each
frequency reached, which catches signals that come and go. Tap again to switch
it off. On the 2.4 GHz and 5 GHz bands the Wi-Fi channel numbers are drawn
under the plot.

![Band Scan with max hold and Wi-Fi channels](doc/taskscreens/scan-max-hold.png)

#### Ultra mode and safe use

![Ultra mode](doc/taskscreens/ultra-mode.png)
![A band above 800 MHz](doc/taskscreens/scan-ultra.png)
![Safe use](doc/taskscreens/safe-use.png)

The button at the right of the band row says whether Ultra mode is on and
opens a page with its limits, as on the
[wiki](https://tinysa.org/wiki/pmwiki.php?n=TinySA4.Ultra): slower sweeps,
missed bursts, false signals from wide signals, oscillator leakage up to
-10 dBm, less sensitivity above 2.5 GHz. "I AGREE: ENABLE" there does what
CONFIG > MORE > ENABLE ULTRA with its unlock code does in the stock menu, and
saves it. SPUR OFF scans Ultra bands without mirror removal: fast, for use
with a band filter or a band antenna.

"Safety, About" on the home screen has a SAFE USE page with the rules of the
wiki's [Safe Operation](https://tinysa.org/wiki/pmwiki.php?n=Main.SafeOperation)
page. The generator screen reminds that its output is also the input, and
says so when the frequency is above 800 MHz, where the signal is not a clean
sine. No screen can protect the input: a warning comes after the signal
arrived.

### Transmitter Check

![Warning](doc/taskscreens/unit-tx-warning.png)
![Waiting for a carrier](doc/taskscreens/unit-tx-waiting.png)

![Pass](doc/taskscreens/sim-tx-pass.png)
![Fail](doc/taskscreens/sim-tx-fail.png)

**Never connect a transmitter directly to the tinySA.** Put an attenuator or a
sampler between them, rated for the transmit power, so that no more than 0 dBm
reaches the input. The screen starts with this warning every time.

Pick the band, set **ATTEN** to the attenuation in line (0 to 60 dB in steps
of 10) and key the transmitter with a plain carrier. The screen shows:

- the carrier frequency and its power in watts and dBm, corrected for the
  attenuator, and the level that actually reaches the tinySA,
- the 2nd to 5th harmonic in dB below the carrier, each with PASS or FAIL,
- one verdict for all of them.

When you unkey, the last result stays on the screen.

Limits used: 43 dB below the carrier under 30 MHz and 60 dB above. This is a
simplified reading of FCC 97.307 and not a compliance measurement.

Good to know:

- The sweep runs from half the band to past the 5th harmonic, so it is coarse.
  On 20 m one step is about 150 kHz, and the carrier frequency shown is only
  that exact. The levels are not affected.
- A harmonic that is not clear of the noise is shown with `<` in front. If
  such a value does not meet the limit the row says IN NOISE and the verdict is
  NOT SURE: use less attenuation.
- A harmonic above the top of the tinySA's range is shown as "out of range".

### Signal Hunt

![Signal Hunt on the unit](doc/taskscreens/unit-signal-hunt.png)

A level meter for one frequency: big reading, peak hold, bar, and a history
strip, about seven readings a second. It reports the strongest signal inside
a window around the frequency (30 kHz, 300 kHz or 3 MHz) and where it is, so
the signal does not have to be exactly on frequency.

- Tap the frequency to type one, or step it with the jog switch (**STEP**
  changes the step).
- **GO TO PEAK** retunes to the strongest signal in the window.
- A press of the jog button clears the peak hold.
- **LISTEN** opens the Radio screen on this frequency (in the mode of the
  radio band it lies in, else narrow FM).
- **window power** in the plot is all the power in the window added up, for
  signals wider than the filter.

![Signal Hunt with window power and LISTEN](doc/taskscreens/hunt-window-power.png)

### Signal Generator

![Generator, output off](doc/taskscreens/unit-generator.png)
![Typing a frequency](doc/taskscreens/sim-keypad.png)

Frequency and level in large figures, and one big button that shows whether
the RF output is on. It always starts with the output **off**, and leaving the
screen switches it off.

- Tap the frequency or the level to type a value.
- The jog switch steps the frequency, the jog button switches the output.
- **MODULATION, SWEEP, MORE ...** opens the stock generator form with
  everything else.

### Radio

![Radio on the unit, FM](doc/taskscreens/unit-radio-fm.png)
![Radio on the unit, AM](doc/taskscreens/unit-radio-am.png)

Tune to a station and listen on the audio output of the tinySA. There is no
loudspeaker: use headphones or an amplifier. **VOL** has five steps, each
twice as loud as the one before; the high ones distort on strong modulation.

The tinySA has no real AM or FM detector. This screen works like the stock LISTEN
function, which sends the level of the signal inside the filter to the audio
output. That is AM reception as it stands. FM is received by tuning the filter
so that the station sits on its edge, where a change of frequency becomes a
change of level (slope detection). The screen does that offset for you, but
expect AM-radio quality at best from an FM station, and nudge the tuning if it
sounds rough.

- Bands: AM broadcast, FM broadcast, shortwave, CB, airband, US weather radio.
  The arrow buttons change the band and set the matching mode and step.
- **MODE**: AM (10 kHz filter), FM (300 kHz filter, tuned 150 kHz off) or NFM
  (30 kHz filter, tuned 15 kHz off).
- **SEEK** steps through the band and stops on the middle of the next signal
  that stands 15 dB above the weakest level met on the way. Any touch stops it.
- Tap the frequency to type one, step with the jog switch, **STEP** switches
  between the band's step and a fine step (25 kHz on FM, 1 kHz otherwise).
- The signal level is measured each time you tune; tap the screen to measure
  again. The sound stops for a moment whenever the screen is touched.

#### Weather radio alerts

![Waiting for an alert, on the unit](doc/taskscreens/unit-radio-weather.png)
![A decoded alert, in the simulator](doc/taskscreens/sim-radio-alert.png)

On the **Weather (US)** band the screen also listens for the data burst that
NOAA weather radio sends before every alert and before the weekly test (SAME:
two tones, 521 bits per second). When one is received it shows the kind of
alert, who sent it, how long it is valid, when it was issued and the areas as
state and county numbers (FIPS). The end-of-message burst marks it as ended.

**This has never decoded a real broadcast.** The decoder passes with made-up
bursts in the simulator, with noise and with the sample clock up to 1.5% off,
and the unit keeps the sample rate it needs (8332 per second measured, 8333
wanted). Whether the audio the tinySA gets from a real weather station is
clean enough is not known. Do not rely on it for warnings.

Only one burst needs to be received whole; there is no voting between the
three. Alerts for more than about nine areas do not fit and are dropped.

### Full Analyzer and the way back

![Stock MODE menu with the new entry](doc/taskscreens/unit-stock-mode-menu.png)
![Stock generator form](doc/taskscreens/unit-stock-generator.png)

### Decode

![Home with the Decode tile](doc/taskscreens/home-decode.png)
![A thermometer read on 433.92 MHz](doc/taskscreens/decode-thermometer.png)
![Morse as text](doc/taskscreens/decode-morse.png)

Reads slow data out of the level of the signal, about 8300 readings a second.
The arrows choose what to look for, **NEXT FREQ** steps through common
frequencies, a tap on the frequency opens the keypad and the jog tunes.
**SIGNAL** sets how far above the noise something must be to count; the line
beside it shows the strongest level seen lately, so you can tell whether
anything arrives at all.

- **Sensors, remotes** (433.92, 315, 390, 868.3, 915 MHz): devices that switch
  a carrier on and off. Thermometers of the Nexus type are shown with
  temperature, humidity and channel; fixed-code remotes (EV1527 / PT2262) with
  code and button; anything else as bits. The bar picture is the start of the
  burst. A **steady burst** is FSK or fast data: tyre sensors (TPMS) and car
  keys show that way, and what they send cannot be read. Pulses shorter than
  about 0.3 ms cannot be told apart.
- **Pagers (POCSAG)**: tells that a transmitter sends and at which speed (512,
  1200 or 2400 baud). The messages are not read, on purpose. FLEX is not
  recognised.
- **Morse**: amateur radio Morse code as text, one signal at a time; the speed
  is followed.
- **APRS packet**: amateur radio packets at 1200 baud, shown when their
  checksum is right. Experimental: the tones are picked up on the edge of the
  filter, which needs a strong and clean signal.

ADS-B, the content of tyre sensors, SSB voice and FT8 are out of reach: the
receiver only reports strength, and far too slowly for those.

Sound goes to the audio output at the Radio screen's volume. Keep your own
transmitter metres away or use an attenuator.

**Full Analyzer** hands the screen to the stock firmware, unchanged. To come
back, open the stock menu, choose **MODE**, then **Home screen**. That entry is
the only thing added to the stock menus.

PC software keeps working: the USB commands are untouched. While a task screen
is shown the stock firmware draws nothing; `capture` returns the task screen.

## Before you install: your settings are reset when coming from older firmware

The stock firmware changed the layout of its saved configuration several
times. If your unit runs a version with a different layout (v1.4-156 from
February 2024 does), **any** current firmware, stock or this one, ignores the
saved configuration and starts from defaults. That resets the level
calibration offsets, the touch calibration and the Ultra mode switch.

So, before the first flash:

1. Save the whole flash of the unit, firmware and configuration together. With
   the unit in DFU mode:

       dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x40000 -U backup.bin

   Writing `backup.bin` back the same way as a firmware file returns the unit
   to exactly what it was.
2. Note the calibration values. In a serial terminal on the unit's USB port,
   `leveloffset` prints the level offsets and `correction low` (and `lna`,
   `ultra`, `ultra_lna`, `direct`, `direct_lna`, `harm`, `harm_lna`, `out`,
   `out_direct`, `out_adf`, `out_ultra`) print the correction tables.

After the flash, type the values back in (`leveloffset low -0.4` and so on),
then `saveconfig`. Or run the stock LEVEL CAL with a cable from CAL to RF. Redo
the touch calibration (CONFIG, TOUCH) if taps land beside the buttons, and
enable Ultra mode again if you use it.

## Build

Use **Arm GNU Toolchain 11.3.Rel1**, as the stock firmware requires: builds
with other gcc versions are known to show noise or fail the self test. See
[doc/README-tinySA.md](doc/README-tinySA.md) for where to get it.

    git clone --recursive https://github.com/roggrat/tinySA-Ultra-TaskScreens.git
    cd tinySA-Ultra-TaskScreens
    make TARGET=F303

The firmware is `build/tinySA4.bin`, about 225 KB of the 240 KB available.

## Install

Put the unit in DFU mode: hold the jog button in while switching on (the screen
stays dark), or send `reset dfu` over the serial port if the unit already runs
a current firmware. Then:

    dfu-util -d 0483:df11 -a 0 -s 0x08000000:leave -D build/tinySA4.bin

The unit restarts in the home screen.

## Going back to stock

Flash the stock firmware the same way, or write back the backup you made. A
unit that does not start after a failed flash still enters DFU mode with the
jog button held in at power on.

## How it is put together

- [`ez_ui.c`](ez_ui.c) holds all the screens. It is included at the end of
  `ui.c`, where a short piece of glue passes it the touch and jog events.
- While a task screen is shown, the stock drawing is switched off with the
  switch the stock firmware already has for its "ui off" mode (`UI_OFF` in
  `nanovna.h`), and the sweep thread in `main.c` calls `ez_run()` instead of
  the stock screen update. The sweep itself, the calibration and all
  measurement code are the stock ones.
- The screens use the fonts already in the firmware, so the whole addition is
  about 15 KB.

### Simulator

    make -C sim

compiles the same `ez_ui.c` on a PC against a frame buffer and a made-up
spectrum, plays a list of taps and jog moves, checks 45 things about the
result, and writes a picture of every screen to `sim/out`. It stops with an
error if anything is drawn outside the screen. Written on macOS, where the
pictures are converted to PNG; elsewhere they stay BMP.

## Companion program for macOS and Linux

[`companion/`](companion/) holds a desktop program in Rust: spectrum with
markers, hold, average, trace memories and waterfall, the signal generator, the
tinySA's screen live with the mouse as the finger, and a console. It suggests
which filter to attach for what you are doing. Those parts work with the stock
firmware too. With this firmware it also plays the radio through the computer's
speakers and fills the Radio screen's station presets. See
[companion/README.md](companion/README.md).

Four commands of this firmware serve it:

- `band`, `band clear`, `band add {start Hz} {stop Hz} {name}`, `band save`:
  up to four bands of your own at the end of the Band Scan list. `band save`
  writes `bands.ini` to the SD card, which is read at power-on.
- `ultra` without arguments answers `ultra on` or `ultra off` (the stock
  firmware only shows the usage text).
- `audio {Hz} [rbw kHz]` sends the level in the filter as 16-bit samples,
  8333 a second, until the next command or a touch.
- `station`, `station clear`, `station add {Hz} {am|fm|nfm} {name}`,
  `station save`: the presets of the Radio screen, shown there as the band
  "Presets" with their names. `station save` writes `stations.ini` to the SD
  card, which is read at power-on. (For this the stock option to run command
  files from the SD card is switched on; it also adds LOAD CONFIG.INI to the
  stock CONFIG menu.)

![Presets on the unit](doc/taskscreens/unit-radio-preset.png)

![Companion](doc/taskscreens/companion-spectrum.png)

## Credits and licence

- tinySA firmware: Erik Kaashoek, <https://github.com/erikkaashoek/tinySA>
- NanoVNA firmware it is based on: edy555 and contributors
- The idea of task screens on a pocket instrument: HamRadioDude's
  [DipStick](https://github.com/HamRadioDude/NanoVNA-DipStick) for the NanoVNA

The firmware is licensed under the GPL, as stated in the source files; the
additions here are under the same licence.
