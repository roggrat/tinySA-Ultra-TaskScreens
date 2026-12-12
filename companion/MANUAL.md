# tinySA companion: user manual

This manual explains every part of the companion program in plain language.
You do not need a radio background to follow it. Technical words are explained
the first time they appear, and there is a word list at the end.

- [1. What this program is](#1-what-this-program-is)
- [2. Before you connect anything: keeping the tinySA alive](#2-before-you-connect-anything-keeping-the-tinysa-alive)
- [3. Starting and connecting](#3-starting-and-connecting)
- [4. A tour of the window](#4-a-tour-of-the-window)
- [5. Spectrum tab](#5-spectrum-tab)
- [6. Ultra mode: above 800 MHz](#6-ultra-mode-above-800-mhz)
- [7. Wi-Fi view](#7-wi-fi-view)
- [8. Generator tab](#8-generator-tab)
- [9. Radio tab](#9-radio-tab)
- [10. Decode tab](#10-decode-tab)
- [11. Remote screen tab](#11-remote-screen-tab)
- [12. Console tab](#12-console-tab)
- [13. Device tab](#13-device-tab)
- [14. Where your files and settings go](#14-where-your-files-and-settings-go)
- [15. How to: common jobs step by step](#15-how-to-common-jobs-step-by-step)
- [16. When something goes wrong](#16-when-something-goes-wrong)
- [17. Word list](#17-word-list)

---

## 1. What this program is

The tinySA is a pocket-sized **spectrum analyzer**: an instrument that shows
which radio frequencies are in use around it and how strong each one is. Think
of a radio dial stretched out along the bottom of a graph, with a bar over
every spot on the dial showing how loud that spot is. A radio station, a
walkie-talkie, a Wi-Fi router or a garage door remote each show up as a bump.

The tinySA has a small touch screen. This program puts the same measurements
on your computer's big screen and adds things the small screen cannot do
well: saving, comparing, naming stations, listening through your speakers.

It can do five things:

| Tab | In one sentence |
|---|---|
| **Spectrum** | Draws the graph of signal strength against frequency, live. |
| **Generator** | Turns the tinySA around: it *makes* a test signal instead of measuring one. |
| **Radio** | Lets you listen to a frequency through the computer's speakers. |
| **Remote screen** | Shows the tinySA's own screen and lets you tap it with the mouse. |
| **Console** | Lets you type commands straight to the tinySA. |
| **Device** | Shows what the tinySA is, its battery, and the safety rules. |

Some features need the **task-screen firmware** from this repository on the
tinySA (the Radio tab, sending station names to the tinySA, and reading
whether Ultra mode is on). Everything else works with the stock firmware.

---

## 2. Before you connect anything: keeping the tinySA alive

Read this once. It is the most important chapter.

The tinySA's input is built to hear very faint signals. That makes it easy to
damage with strong ones, and **no program can prevent that**. The program only
learns about a signal after it has already reached the tinySA.

**The rules**

1. **Signal strength.** Best below −25 dBm. Never more than 0 dBm.
   +6 dBm can destroy the input.
   *What that means:* dBm is the unit for signal power. 0 dBm is one
   thousandth of a watt. Every 10 dB is ten times more or less. A handheld
   radio transmits +37 dBm (5 W), which is thousands of times too much.
2. **Never connect a transmitter directly.** Put an **attenuator** in between:
   a small part that weakens the signal by a fixed amount. You need at least
   40 dB for 1 W, 50 dB for 10 W, 60 dB for 100 W, and the attenuator must be
   rated for that power or it burns.
3. **No DC voltage above 5 V.** Some antenna cables carry power for an
   amplifier. Use a **DC blocker** (a part that passes radio signals but stops
   DC), then at least 3 dB of attenuation.
4. **Static electricity.** A long wire or a telescopic antenna plugged
   straight into the input can collect a static charge that kills it. No
   outdoor antenna in a thunderstorm.
5. **The LNA** (an extra amplifier for weak signals, on the tinySA Ultra)
   switches the tinySA's built-in attenuator off. With it on, strong signals
   overload the tinySA at once.

**What the program does to help**

- The first time you start it, it shows these rules and asks you to confirm
  you read them.
- It checks every sweep. Above −25 dBm it shows a yellow note on the graph.
  Above 0 dBm it shows a red **TOO MUCH SIGNAL** warning, switches the LNA
  off and sets the built-in attenuator to its maximum (31 dB). That setting
  stays until you change it back.
- The **Safe operation** box on the Spectrum tab works out how much
  attenuation a transmitter needs: type its power in watts.

Treat these as a smoke alarm, not a sprinkler. By the time the warning
appears, the signal is already in.

---

## 3. Starting and connecting

**Start the program**

```
cd companion
cargo run --release
```

(You need Rust installed, see the [README](README.md) for building and for
the extra packages Linux needs.)

**Connect**

1. Plug the tinySA into the computer with its USB cable and switch it on.
2. At the top right of the window, pick the port. On a Mac it is called
   something like `/dev/cu.usbmodem…`, on Linux `/dev/ttyACM0`. If the list is
   empty, press **Refresh**.
3. Press **Connect**. The tinySA's firmware version appears next to the port
   name and the Spectrum tab starts drawing.

**No tinySA at hand?** Press **Demo device**. The program then talks to a
made-up tinySA with a handful of made-up signals (FM stations, a 2.4 GHz
Wi-Fi network and so on). Everything works, nothing is real. It is the safe
way to learn the program.

**Only one program can use the tinySA at a time.** If another program has the
port open, connecting fails. Close the other one first.

**Disconnect** frees the port. If the generator's output was on, the program
switches it off when you leave the Generator tab or close the window.

Start-up options, for those who use a terminal:

| Option | What it does |
|---|---|
| `--demo` | Opens the window already connected to the demo device |
| `--port NAME` | Opens the window and connects to that port |
| `--tab NAME` | Starts on that tab: `spectrum`, `generator`, `radio`, `screen`, `console`, `device` |
| `--list` | Prints the serial ports and exits |
| `--selftest [NAME]` | No window: connects, sweeps, fetches the screen, plays 3 s of radio, reports |

---

## 4. A tour of the window

- **Top bar.** The program name, the six tabs, and on the right the port, the
  tinySA's version and the Connect / Disconnect button.
- **Middle.** The page of the tab you chose.
- **Status bar** at the bottom. On the left, a sentence about the last thing
  that happened ("Connected to…", "Saved…", an error). On the right, small
  coloured labels with live facts: frequency step, number of sweeps, speed,
  battery voltage, and reminders such as *Ultra mode*, *Recording*,
  *Generator: RF ON* or *Radio playing*.

**Colours mean something.** Teal is normal. Yellow text is advice worth
reading. Red means stop and look.

**Changing a number.** Most numbers can be changed two ways: drag left or
right on the number with the mouse, or click it once and type.

**Hover for help.** Many buttons show a short explanation when you rest the
mouse on them.

---

## 5. Spectrum tab

This is the main page: a graph on the right, controls on the left, a marker
table underneath.

### Reading the graph

- **Left to right is frequency** in MHz, like a radio dial.
- **Bottom to top is strength** in dBm. Higher is stronger. The numbers are
  negative because the signals are tiny: −40 dBm is a strong signal, −100 dBm
  is barely there.
- The ragged line near the bottom is the **noise floor**: the hiss the
  tinySA hears when nothing is there. Anything that stands clearly above it
  is a signal.
- Each pass from left to right is one **sweep**.

**Moving around with the mouse and keys**

| Do this | To get this |
|---|---|
| Scroll over the graph | Zoom in or out around the mouse |
| Drag the graph | Move left or right |
| Page Up / Page Down | Halve / double the width shown |
| Click the graph | Put a marker there |
| Click a marker | Select it |
| Left / Right arrow | Nudge the selected marker one point |
| Delete or Backspace | Remove the selected marker |
| Esc | Stop sweeping |

### Sweep box: what to look at

- **Start** and **Stop**: the left and right edge of the graph, in MHz.
- **Centre** and **Span**: the same thing said differently, the middle and
  the width. Change whichever pair is easier.
- **Points**: how many measurements make one sweep, 51 to 30000. More points
  show finer detail but take longer. 450 is a good everyday value.
- **Bands**: a menu of ready-made ranges (FM radio, airband, 2 m, 70 cm,
  Wi-Fi and so on). Ranges above 800 MHz need Ultra mode, see chapter 6.
  At the bottom of that menu are **your own bands**: "Keep this range as a
  band" stores the current range under a name (up to four), and "Send them to
  the tinySA" adds them to the Band Scan screen of the task-screen firmware,
  where they stay if an SD card is in it.
- **From tinySA**: copies the range currently set on the tinySA itself.
- **Run / Stop**: sweeps again and again, or stops.
- **Once**: one single sweep, then stops. Useful for a slow, careful
  measurement.

### Receiver box: how to look

- **RBW** (resolution bandwidth): how narrow the tinySA's "ear" is at each
  step. A narrow ear tells apart two signals that sit close together and
  hears fainter ones, but each sweep takes much longer. Leave it on **auto**
  unless you have a reason.
- **Attenuation**: the tinySA's built-in volume-down, 0 to 31 dB. **auto**
  lets the tinySA choose. Turn it up when signals are strong.
- **LNA** (tinySA Ultra only): an extra amplifier for weak signals. Use it
  only when everything on the graph is faint (see rule 5 in chapter 2).

### Ultra mode and Wi-Fi boxes

These appear when they apply. See chapters 6 and 7.

### Trace box: what gets drawn

A **trace** is one line on the graph.

- **Live**: the current sweep.
- **Max hold**: remembers the highest level ever seen at each frequency. It
  catches signals that come and go, such as someone pressing a walkie-talkie
  for a second.
- **Min hold**: remembers the lowest level. Shows what is always there.
- **Average**: the average of the last 2 to 64 sweeps. It smooths the noise
  so steady, weak signals stand out.
- **Restart**: starts max hold, min hold and average again from nothing.
- **Memory M1, M2, M3**: three snapshots you can keep on screen to compare
  with. Click one for its menu:
  - *Show / Hide*
  - *Store live trace*: take the snapshot now
  - *Load CSV…*: bring in a saved sweep from a file
  - *Save CSV*: write the snapshot to a file
  - *Clear*

  Memories are remembered between runs of the program.
- **Normalize**: makes the current trace the zero line and shows everything
  after that as a difference in dB. *Example:* measure a cable alone,
  tick Normalize, add a filter, and the graph shows what the filter does.
- **Waterfall**: the coloured strip under the graph. Each sweep adds a line
  at the top and pushes the older ones down, so you see how the band changed
  over the last minutes. Bright means strong.
- **Scale**: the top and bottom of the graph in dBm. **Auto** fits them to
  what is on screen.

### Save box

- **Name**: optional text that is written into the files you save, so you
  know later what they were ("attic antenna, evening").
- **Sweep as CSV**: saves the current sweep as a table (frequency in Hz,
  level in dBm) that any spreadsheet opens.
- **Picture**: saves the whole window as a PNG image.
- **Record**: saves *every* sweep as its own CSV file in a new folder until
  you press it again. The status bar shows "Recording".

### Safe operation and Filter advice boxes

- **Safe operation**: type a transmitter's power in watts and read how many
  dB of attenuation it needs. The rules of chapter 2 are repeated below it.
- **Filter advice** appears when a filter would help with what you are doing,
  for example a low-pass filter when measuring shortwave with an antenna
  (strong FM stations would otherwise overload the input), or how to tell a
  real harmonic from one the tinySA made up itself. A **filter** is a part
  that lets some frequencies through and blocks others.

### Markers panel (under the graph)

A **marker** is a pin on the graph that reads out the exact frequency and
level at that spot.

- **Add** puts a marker on the strongest signal. Clicking the graph puts one
  where you clicked. Up to eight.
- **To peak** moves the selected marker to the strongest signal.
- **Delta** shows the selected marker *relative to marker 1*: how many MHz
  away and how many dB stronger or weaker. Handy for "how far below the main
  signal is that second one?"
- **Delete** / **Clear all**.
- **Follow the strongest signal** shows a white diamond that always sits on
  the peak and reads its frequency more finely than the sweep's steps.
- The table lists every marker: frequency, level, and the difference from
  marker 1 for delta markers.
- **Strongest signals** on the right lists the five strongest bumps of the
  current sweep, each with a guess at what lives on that frequency ("FM
  broadcast", "2 m amateur", "Wi-Fi 2.4 GHz"). The guess comes from a table of
  US frequency use; it says what is *usually* there, not what the signal is.
  The tinySA's own signal at 0 Hz is left out.

### Measure panel (under the graph)

![The Measure panel](../doc/taskscreens/companion-measure.png)

Next to **Markers** are two more panels. **Measure** turns the sweep into
numbers.

- **Channel power**: how much power there is in a stretch of the graph *in
  total*, not just at its highest point. A wide signal such as Wi-Fi or
  digital TV has no single peak; its strength is the sum of everything under
  the curve. Put two markers around the signal and the number covers what is
  between them; with fewer markers it covers the whole sweep. It needs a
  fixed RBW (Receiver box), not "auto", and is good to a dB or two.
- **99 % of it lies in ...**: how wide the signal is (its "occupied
  bandwidth"). Noise counts too, so keep the markers close around the
  signal.
- **Harmonics**: every transmitter also sends a little on 2, 3, 4 and 5 times
  its frequency. The table shows how far below the main signal each one is,
  in dBc ("dB below the carrier"), and whether that passes the US amateur
  rule. Sweep from below the transmitter's frequency to past 5 times it; the
  carrier is marker 1, or the strongest signal. "<" means the harmonic is
  lost in the noise and is at least that far down. **Caution:** the tinySA
  makes harmonics of its own when the signal is strong. Add 10 dB of
  attenuation: a real harmonic drops 10 dB, one made inside the tinySA drops
  much more. And a transmitter must never be connected without the
  attenuator from chapter 2.
- **Limit line**: a red line at a level you choose. The panel and a red chip
  in the status bar say when anything crosses it.

### Monitor panel (under the graph)

![The Monitor panel](../doc/taskscreens/companion-monitor.png)

**Monitor** is for leaving the program running and looking later.

- **Alert**: "tell me when anything between these two frequencies rises above
  this level". Each time a signal comes up, it is written in the panel, in
  the status bar and in `alerts.csv` in the captures folder, and the computer
  beeps. **This sweep** sets the range to what is on screen. The limit of
  every sweeping receiver applies: a signal shorter than a sweep that falls
  between two visits is not seen. A narrow range and few points sweep
  fastest.
- **How busy**: counts, for every point of the sweep, in how many sweeps it
  was above the alert level. After a while it shows which frequencies are in
  use and for what share of the time. Changing the range starts the count
  again.
- **Replay a recording**: opens a folder made with **Record** (Save box) and
  steps through its sweeps with a slider, on the same graph with the same
  markers and measurements. Sweeping stops while you look.

### The green Listen button

Next to a marker or a strongest signal you may see **Listen**. It appears
when the frequency lies in a band that normally carries sound:

| Band | Frequencies | Listening mode |
|---|---|---|
| AM broadcast | 0.52 – 1.71 MHz | AM |
| Shortwave | 2.3 – 26.1 MHz | AM |
| CB | 26.96 – 27.41 MHz | AM |
| FM broadcast | 87.5 – 108 MHz | FM |
| Airband | 118 – 137 MHz | AM |
| 2 m amateur | 144 – 148 MHz | narrow FM |
| Marine VHF | 156 – 162.3 MHz | narrow FM |
| Weather radio | 162.3 – 162.6 MHz | narrow FM |
| 70 cm amateur | 420 – 450 MHz | narrow FM |
| FRS/GMRS | 462.5 – 467.75 MHz | narrow FM |

Pressing it jumps to the Radio tab, tunes to the nearest channel and starts
playing. The button goes by frequency only: it cannot know whether the bump
really is a voice.

---

## 6. Ultra mode: above 800 MHz

*tinySA Ultra only.*

**What it is.** Up to 800 MHz the tinySA has a filter at its input that keeps
its picture honest. To measure higher (Wi-Fi, GPS, aircraft transponders) it
has to bypass that filter. That is Ultra mode. It reaches 6 GHz with
calibrated levels and 12 GHz without.

**What it costs.** Without the filter, the tinySA sees "ghosts": copies of
real signals at wrong frequencies. It removes most of them by measuring every
point several times with different settings and keeping only what stays put.
That trick has consequences:

- **Slower.** A sweep from 0 to 6 GHz takes about 10 to 14 seconds.
- **Short signals are missed.** A burst that is gone before the second
  measurement is thrown away as a ghost.
- **Wide signals confuse it.** Anything wider than about 600 kHz (Wi-Fi,
  mobile phone signals, digital TV) can show at the wrong place or leave
  false bumps.
- **Less sensitive higher up.** About 10 dB worse above 2.5 GHz and 25 dB
  worse above 5.3 GHz. Above 6 GHz the levels are not calibrated: trust the
  frequency, not the height.
- **It leaks.** The tinySA's own internal oscillator comes out of the
  connector, up to −10 dBm. An antenna radiates it and a sensitive circuit
  receives it.

Below 800 MHz nothing changes, so there is no reason to switch Ultra mode off
again once it is on.

**The Ultra mode box**

- A label shows **Enabled**, **Disabled** or **State unknown** (stock firmware
  does not tell the program; it then allows everything).
- **Enable…** first shows the list above and asks you to agree. Your choice
  is saved on the tinySA. While disabled, sweeps stop at 800 MHz.
- **Spur removal** is the ghost-removing trick:
  - **auto**: on above 800 MHz, off below. The normal choice.
  - **off**: fast and catches short bursts, but ghosts show. Use it only with
    a band-pass filter or an antenna made for the band on the input, which
    keeps out the signals that cause ghosts.
  - **on**: also below 800 MHz. Slower, cleans up the tinySA's own small
    false signals there.
- Yellow lines of advice follow the range you sweep.

**On the graph**, a dashed line at 800 MHz marks where Ultra mode starts and
one at 6 GHz where calibration ends. The status bar shows **Ultra mode**.

**How to tell a ghost from a real signal:** change the span or switch spur
removal. A real signal stays at its frequency. A ghost moves or disappears.

---

## 7. Wi-Fi view

When your sweep touches the Wi-Fi bands (2.4 GHz or 5 GHz) a **Wi-Fi** box
appears.

**What the tinySA can and cannot do here.** It can show *that* something is
transmitting on a channel and how strongly. It **cannot read network names**.
A name is data inside the signal, and the tinySA only measures power. Reading
names needs a Wi-Fi radio, and your computer has one.

- **Channel marks on the graph**: small ticks and numbers along the top show
  where each Wi-Fi channel sits (1 to 13 at 2.4 GHz, 36 to 177 at 5 GHz).
- **Find networks**: asks *this computer's own Wi-Fi card* which networks it
  hears. Each one is drawn as a bar across the part of the graph it occupies,
  with its name, and listed in the box with channel, width and strength *at
  the computer*.
- **Clear** removes them.

**"name hidden".** On macOS, the system gives network names only to programs
with Location permission, which this program cannot ask for. You still get
channel and width. On Linux the names appear.

**Tips for seeing Wi-Fi at all.** Wi-Fi sends short, wide bursts, exactly what
Ultra mode handles worst:

1. Put a 2.4 GHz antenna on the tinySA.
2. Tick **Max hold** so bursts add up over time.
3. Set **Spur removal** to **off** (the antenna keeps other bands out).
4. Wait a minute. A busy network fills in a flat-topped block about 20 MHz
   wide. An idle one may show nothing.

---

## 8. Generator tab

Here the tinySA stops listening and **sends** a signal out of the same
connector. This is for testing: checking that a receiver hears a known
frequency, measuring what a filter lets through, and so on.

Press **Switch the tinySA to signal generator** to begin. The output always
starts **off**.

- **Frequency**: the big number, in MHz. Drag it or click and type.
- **RF ON / RF OFF**: the big button. Grey is off, red is on. The first time
  you switch it on after connecting, the program shows a short checklist
  (below). **Esc** switches it off at any time.
- **Level**: how strong, from −115 dBm (extremely faint) to −19 dBm. Use the
  slider or the −10 / −1 / +1 / +10 buttons.
- **Output**:
  - **Accurate**: the level is most exact (within about 2 dB up to 800 MHz).
    Reaches 5.4 GHz.
  - **Cleanest**: the purest signal at low frequencies. Reaches 4.4 GHz, and
    above 800 MHz it becomes a square wave with strong harmonics.
- **Signal**:
  - **CW**: a plain, steady tone.
  - **AM**: the strength wobbles. *Rate* is how fast, *Depth* how much.
  - **FM**: the frequency wobbles. *Rate* is how fast, *Deviation* how far.
- **Back to analyzer**: output off, tinySA measures again.

**The checklist before RF on**

- The output is the same connector as the input. Nothing may send power back
  into it: no transmitter, no amplifier output, no cable with more than 5 V
  DC on it.
- With an antenna attached, you are transmitting. Do that only where and on
  frequencies you are allowed to.
- Feeding a receiver or amplifier: start low (−60 dBm or less).
- Above 800 MHz the signal is not clean, and the level is less exact.

While the tinySA is a generator, the Spectrum and Radio tabs cannot measure.
The output is switched off when you leave the page or close the program.

A **harmonic** is an unwanted copy of a signal at 2, 3, 4… times its
frequency. The Filter advice box says which filter removes them for the
frequency you chose.

---

## 9. Radio tab

*Needs the task-screen firmware.*

This plays a frequency through your computer's speakers.

**Be realistic about the sound.** The tinySA is a measuring instrument, not a
radio. The program turns "how strong is the signal right now", measured about
8000 times a second, into sound. AM comes through as it is. FM is heard by
tuning slightly to the side of the station, and sounds like AM radio at best.
If FM is rough, tune 25 or 50 kHz up or down.

**Tuner**

- The big number is the frequency in MHz. Drag it or click and type.
- **< Down** / **Up >**: one channel down or up. The step fits the band (for
  example 0.1 MHz in the FM broadcast band).
- **AM / FM / NFM**: the kind of signal. AM for broadcast AM, shortwave,
  aircraft. FM for broadcast FM. NFM (narrow FM) for walkie-talkies, amateur
  and marine radio, weather radio.
- **Marker 1**: tunes to marker 1 of the Spectrum tab.
- **Listen / Stop**: the big green button.

**Sound**

- **Volume**.
- **Level**: a moving bar showing how loud the incoming sound is. No movement
  means no signal or the wrong mode.
- **Record the sound**: writes what you hear to a WAV file in the captures
  folder until you press it again or stop listening. Any player opens it.
  Recording what others say on the radio may be restricted where you live.

**Weather radio alerts**

On the US weather radio channels (162.400 to 162.550 MHz, NFM) the program
also listens for the short data burst that starts an official alert, the
same burst that makes a weather radio sound its alarm. When it hears one it
shows what kind of alert it is, for how long, the area codes and the
station. The National Weather Service sends a test most Wednesdays around
noon. It needs a clear signal, and it only works while you are listening on
that channel. **Do not rely on it for your safety**; it is a demonstration,
not an alarm.

**Stations**

A list of your favourites with names.

- **Add the tuned frequency**: type a name, press it.
- **Tune** jumps to a station. **Remove** deletes it. Click a name to change
  it.
- **Scan the list** plays each station for a few seconds (the number beside
  it), one after the other, round and round. Press it again to stay on the
  one you are hearing.
- **Send to tinySA** copies the list (up to 16, names of up to 14 plain
  characters) into the tinySA's own Radio screen, where they appear as the
  band "Presets". If an SD card is in the tinySA they are saved on it and
  come back at every power-on; without a card they last until it is switched
  off.

**Antennas.** A telescopic or long wire antenna straight on the input can
kill it with static (chapter 2). Above 800 MHz the tinySA listens in Ultra
mode, so a "station" can be a ghost, and its oscillator leaks out of the
antenna.

Leaving the Radio tab stops the sound.

---

## 10. Decode tab

*Needs the task-screen firmware.*

Many small gadgets send data by radio: weather sensors, remotes, pagers,
amateur radio stations. This tab parks the tinySA on one frequency and tries
to read what goes by.

**How it can work at all, and where it stops.** The tinySA only measures how
strong a signal is. It tells the computer that strength 8228 times a second.
If a gadget sends its data by switching its transmitter on and off slowly
enough, the on and off show up in those numbers and can be read. Anything
that changes faster than about 3000 times a second is a blur. A 30 dollar
"RTL-SDR" stick with the free program rtl_433 reads far more than this tab
ever will; this tab shows what the tinySA can do.

**Look for** chooses the kind of signal, the frequency (buttons give common
ones) and starts it with the green **Watch** button.

- **Signal is ... dB above the noise**: how strong something must be to
  count. The dashed line in the top graph shows it. Lower it for weak
  signals, raise it if noise sets it off.
- **Sound**: also plays the signal through the speakers.

The top graph is the strength over the last three seconds. **Found** lists
what was recognised, newest first; **Save** writes the list to a file.

### Bursts and pulses

For gadgets that switch a transmitter on and off: wireless thermometers and
rain gauges, doorbells, remote-controlled sockets, older garage remotes.
Most live on 433.92 MHz (315 MHz for US remotes).

- **The last burst** shows the catch, magnified. Scroll to zoom in until you
  see the single pulses.
- Two formats are understood: **Nexus-type temperature and humidity
  sensors** (shown as temperature, humidity, channel) and **fixed-code
  remotes** of the EV1527 / PT2262 kind (shown as code and button).
- Anything else is shown as pulse lengths and, when a pattern is found, as
  bits in hexadecimal. Search the web for the pulse lengths and bit count to
  find out what it is.
- A **steady burst** with no pattern is data sent by shifting the frequency
  (FSK), not by switching on and off. A strength meter cannot see that.

**Tyre pressure sensors (TPMS)** are of that last kind, and ten times too
fast as well. You will see *that* a sensor sent something (a steady burst of
5 to 50 ms on 315 MHz in the US, 433.92 MHz in Europe, about once a minute
while the car is moving), but not what.

**Remotes.** Modern garage and car remotes send a different code with every
press, so what you see cannot be used again. A fixed code *can* be copied by
anyone nearby; if your own gate remote shows up as fixed-code, that is worth
knowing.

### Pagers (POCSAG)

Tells you that a pager transmitter is sending, at which speed (512, 1200 or
2400 baud) and for how long. **It does not show the messages**: reading
other people's pages is against the law in the US and many other countries.
FLEX, the system most US paging uses now, is not recognised. Find the
frequency on the Spectrum tab first.

### Morse (CW)

Amateur radio Morse code as text. Tune to within a kilohertz of the signal
(the lower ends of the shortwave amateur bands: 3.5, 7.0, 10.1, 14.0, 21.0
MHz). The speed is followed automatically. It reads one signal; on a busy
band with several in the filter it produces nonsense. An underscore means a
sign that is not a letter.

Voice (SSB) and the popular FT8 cannot be received: for those a receiver
must know more about the signal than its strength.

### APRS / packet

Amateur radio stations send their position and short messages as "packets"
on 144.390 MHz (North America) or 144.800 MHz (Europe). **This one is
experimental.** The tinySA has no FM detector, so the tones are picked up on
the edge of its filter, which only works with a strong, clean signal such as
a nearby station or digipeater. A packet is only shown when its checksum is
right. If nothing appears although the top graph shows transmissions, try 3
to 6 kHz up or down.

**If you test with your own handheld radio:** keep it several metres away or
use an attenuator. 5 W into an antenna right beside the tinySA's can destroy
the input (chapter 2).

### What has and has not been tried

Every decoder reads its signal from the simulated tinySA, with noise. **None
has been tried on a real signal yet.** Real signals are messier, so expect to
adjust the "Signal is" level, and expect APRS in particular to be hit and
miss.

---

## 11. Remote screen tab

Shows the tinySA's own screen, enlarged, and lets you use it from the
computer.

- **Live**: keeps refreshing. Untick it and use **Capture** for single
  pictures.
- **The mouse is your finger**: click to tap, hold and drag to drag.
- **Invert colours**: a light background, better for printing.
- **Save as PNG**: saves the picture.

Use this for anything the other tabs do not cover: calibration, the tinySA's
measurement modes, its settings menus.

**Mind this:** what you change here is changed on the real tinySA, exactly as
if you touched it, including the generator output and the calibration and
CONFIG menus. The other tabs do not notice those changes.

---

## 12. Console tab

For people who want to talk to the tinySA directly. You type a command, the
tinySA answers.

- Type in the **Command** line and press Enter or **Send**.
- **Up** and **Down** arrows bring back earlier commands.
- **Clear** empties the list of answers. **Save** writes it to a text file.
- **Macros**: four buttons that each send a prepared list of commands.
  Click one to run it. Right-click one to change its name and commands (one
  per line; lines starting with `#` or `;` are comments).
- Type `help` to see every command the tinySA knows.

**Commands act at once and nothing checks them.**

| Command | Why to be careful |
|---|---|
| `output on` | Starts transmitting |
| `clearconfig`, `leveloffset`, `correction` | Change or erase the calibration |
| `reset dfu` | Puts the tinySA into firmware-update mode; it looks dead until restarted |

Commands that send raw data instead of text (`capture`, `scanraw`, `audio`)
are not meant for this box.

---

## 13. Device tab

- **This tinySA**: its firmware version and what it reports about itself.
- **Set its clock to this computer's time**: the tinySA uses its clock for
  file names on its SD card.
- **Save config**: stores the tinySA's current configuration (calibration,
  level offsets, touch calibration) in its permanent memory.
- **Safe use and limits**: the rules of chapter 2 again, whether Ultra mode
  is on, and the tinySA's built-in limits: its narrowest filter is 200 Hz,
  it is less sensitive below 100 kHz, and its own processor shows up as a
  small signal at 48 MHz and multiples of that.
- **Battery**: the voltage now and a graph since you connected. About 4.2 V
  is full, 3.3 V is empty. It is read every 6 seconds, but not while the
  radio plays.

---

## 14. Where your files and settings go

**Things you save** go into the folder `tinySA-captures` in your home folder.
Each file is named with the date and time (in UTC):

| File | From |
|---|---|
| `sweep_….csv` | Sweep as CSV |
| `window_….png` | Picture |
| `record_…/sweep_00001.csv` … | Record |
| `M1_….csv` | A memory's Save CSV |
| `screen_….png` | Remote screen, Save as PNG |
| `console_….txt` | Console, Save |

A CSV file has two columns, `frequency_hz` and `dbm`, and opens in any
spreadsheet. If you typed a Name, it is the first line, starting with `#`.

**Settings** are remembered automatically in `~/.config/tinysa-companion`:
your last range, traces, markers, stations, macros, the three memories, and
that you have read the safety rules. Delete that folder to start fresh.

---

## 15. How to: common jobs step by step

**See which FM stations are strong where you are**
1. Connect a short antenna (mind chapter 2).
2. Spectrum tab → **Bands** → *FM radio 87.5 – 108*.
3. Read the **Strongest signals** list. Press **Listen** on one.

**Find out what frequency a remote control uses**
1. **Bands** → *ISM 433* (or *0 – 800 MHz* if you have no idea).
2. Tick **Max hold**.
3. Hold the remote near the antenna and press its button a few times.
4. Press **Add** in the Markers panel: the marker sits on the bump.

**Check a transmitter for harmonics** *(never connect it directly)*
1. Type the transmitter's power into **Safe operation** and fit at least that
   much attenuation, rated for the power.
2. Set Start to half the transmit frequency and Stop to a bit more than five
   times it.
3. Transmit a plain carrier briefly. Put marker 1 on the main signal.
4. Put markers on the bumps at 2×, 3×, 4× the frequency and press **Delta**
   on each: the table shows how many dB below the main signal they are.
5. If a harmonic drops by *more* than 10 dB when you add 10 dB of
   attenuation, the tinySA made it itself. It is not really there.

**Measure what a filter does**

One tinySA cannot send and measure at the same time, so you need a separate
signal source that covers the range: a second tinySA as generator, or a noise
source.
1. Connect the source straight to the tinySA with a cable (mind the level,
   chapter 2) and sweep the range.
2. Tick **Normalize**. The line goes flat at 0 dB.
3. Put the filter in between. The graph now shows what the filter does, in dB.

**Compare before and after**
1. Take a sweep, **Memory** → **M1** → *Store live trace*.
2. Change what you wanted to change.
3. The stored trace stays on screen in another colour under the live one.

**See how busy the Wi-Fi channels are**
Follow the four tips at the end of chapter 7, then press **Find networks** to
see which network sits on which block.

**Put your favourite stations on the tinySA**
1. Radio tab: tune, type a name, **Add the tuned frequency**. Repeat.
2. Press **Send to tinySA**.
3. On the tinySA: Radio → band *Presets*.

**Keep a record over an evening**
1. Type a **Name**.
2. Press **Record**. Press it again when done. The status bar says how many
   sweeps were saved and where.

---

## 16. When something goes wrong

| What you see | Likely cause and what to do |
|---|---|
| No port in the list | Cable not plugged in, tinySA off, or a charge-only cable. Press **Refresh**. On Linux your user must be in the `dialout` group. |
| Connecting fails | Another program has the port open. Close it. |
| "Disconnected" in the middle of work | The link got out of step (cable moved, tinySA touched). Press **Connect** again. |
| The graph hardly moves | A narrow RBW over a wide range is very slow. Set RBW to **auto** or use fewer points. Sweeps above 800 MHz are slower anyway. |
| Only noise above 800 MHz | Ultra mode is off. Enable it in the Ultra mode box. |
| Sweeps stop at 800 MHz | Same. |
| Red **TOO MUCH SIGNAL** | Disconnect the source or add attenuation *now*. Afterwards set Attenuation back to **auto**; the program left it at 31 dB. |
| A bump that moves when you zoom | A ghost made inside the tinySA (chapter 6), not a real signal. |
| A big signal at exactly 0 MHz | The tinySA's own. It is always there; ignore it. |
| A small signal at 48, 96, 144 MHz… | The tinySA's own processor, mostly with an antenna close by. |
| Radio tab is silent | Needs the task-screen firmware. Check mode (AM/FM/NFM), volume, and that the Level bar moves. |
| FM radio sounds rough | Normal for this method. Tune 25 or 50 kHz up or down. |
| Wi-Fi bars say "name hidden" | macOS does not give the names to this program (chapter 7). |
| "Find networks" finds nothing | The computer's Wi-Fi is switched off. |
| Spectrum says the tinySA is a signal generator | Go to the Generator tab and press **Back to analyzer**. |
| The tinySA's screen shows something else than the program | Someone changed things on the tinySA or through Remote screen. The program does not follow those; set the range again here. |

---

## 17. Word list

| Word | Plain meaning |
|---|---|
| **AM / FM / NFM** | Ways of putting sound onto a radio signal: by changing its strength (AM) or its frequency (FM). NFM is a narrow kind of FM used for two-way radio. |
| **Attenuator** | A part that weakens a signal by a fixed number of dB. Protects the input. |
| **Band** | A stretch of frequencies set aside for one use, such as FM broadcast. |
| **Band-pass / low-pass / band-stop filter** | Lets through only one band / only what is below a frequency / everything except one band. |
| **Carrier** | A plain, steady radio signal with no sound on it. |
| **CSV** | A simple table file every spreadsheet opens. |
| **dB** | A step of comparison. +10 dB is ten times the power, −10 dB a tenth, +3 dB about double. |
| **dBm** | Signal power. 0 dBm is one milliwatt. −30 dBm is a thousandth of that. |
| **DC blocker** | A part that passes radio signals and stops steady voltage. |
| **Firmware** | The software inside the tinySA. |
| **Frequency** | How fast a radio wave swings, in Hz. kHz is a thousand, MHz a million, GHz a thousand million. The "position on the dial". |
| **Harmonic** | An unwanted copy of a signal at 2, 3, 4… times its frequency. |
| **LNA** | Low noise amplifier: makes faint signals stronger before measuring. |
| **Marker** | A pin on the graph that reads frequency and level at that point. |
| **Mirror / spur / ghost** | A signal on the graph that is not really there, made inside the instrument. |
| **Noise floor** | The background hiss; the weakest level the instrument can show. |
| **Port** | The name the computer gives the tinySA's USB connection. |
| **RBW** | Resolution bandwidth: how narrow a slice of frequencies is measured at each step. |
| **RF** | Radio frequency: the signal itself. "RF on" means transmitting. |
| **Span** | The width of the graph in MHz. |
| **Spectrum** | The picture of signal strength across frequencies. |
| **Sweep** | One pass across the range from start to stop. |
| **Trace** | One line on the graph. |
| **Ultra mode** | The tinySA Ultra measuring above 800 MHz without its input filter. |
| **Waterfall** | A picture of many sweeps stacked in time, strength shown as colour. |
