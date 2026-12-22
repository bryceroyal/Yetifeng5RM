# UV5-RM-MOD
This repo contains new firmware for Baofeng UV5-RM radios adding new apps including texting. CAUTION: CHIRP will no longer work so use the included apps to program channels and categories

Custom firmware and add-on apps for the Baofeng UV-5RM, built on the open-source
[bf-5rh-firmware-open](https://github.com/sophiel-meow/bf-5rh-firmware-open). The main addition
is `TEXT`: short text messages between two radios, with delivery confirmation and no phone,
internet or extra hardware.

> **Flashing can't be undone.** No copy of the factory firmware is known for this hardware, so
> there's no way back to stock, and CHIRP stops working with the radio. A bad flash could brick
> it. This has only been run on two radios, so use it at your own risk.

## What it adds

| Feature | What it does |
|---|---|
| **TEXT** | Sends messages up to 50 characters, retries until confirmed, saves them, and plays a tone when one arrives. Ten quick messages send without typing, and you can change them from the PC |
| **Bands** | Press Band to pick a set of channels to use and scan, like Weather, Air or your own. Make up to 16 on the PC, or type a custom range |
| **BAND SWEEP** | Sweeps a whole band for activity |
| **RPT FINDER** | Works out a repeater's input frequency and tone |
| **PAGER** | Receives POCSAG pager messages (512, 1200 or 2400 baud) on the main screen's frequency and lists them, numeric and text. `AUTO` finds the baud rate and the modem setting by itself, keeps the one that works and remembers it; see [PAGER](#pager). Installed in FOX HUNT's slot |
| **FOX HUNT** | Signal meter and rough distance estimate for finding a transmitter. Not installed by default (the radio has 9 app slots); `apps/foxhunt.app` can replace any app, see FLASHING.md |
| **SEARCH/QT SCAN** | Finds a nearby signal's frequency, or the tone on your channel; press 1 to switch |
| **CALL button** | Opens `TEXT`; press it again to go back to the radio |
| **Settings** | Split into `CURRENT CHANNEL` (saved to that channel) and `RADIO` (the whole radio), with adjustable mic gain |
| **Roger tones** | `ROGER`, `MDC1200`, plus `COIN`, `MORSE K` (Morse for "over") and `CHIRP` |
| **Main screen** | Everything sits on one 32 × 16 text grid with two type sizes: small 5×8 text, and large text drawn like the frequency digits. The selected side (A or B) is large: in VFO the frequency fills it, and on a channel the name is large with the frequency below it (or just one of them, per the channel display setting). Under that are the band and step, then the tones and offset. Power, bandwidth and tone mode are coloured tags beside `A 001`. The other side is one line: number, name and frequency. The mode (FM/AM) sits beside the last two digits |
| **Scan speeds** | While scanning, press **VFO/MR (orange key)** to switch between `SLOW` (about 10 channels a second, for weak signals), `MED` (about 30) and `FAST` (up to about 120, best on strong signals). The title bar shows the speed and the channels per second. Up/Down change direction |
| **Squelch tail cut** | The burst of noise after the other radio unkeys is cut about 0.1 s sooner on most transmissions, without needing a tone from the transmitter. Tuned on a night of police dispatch traffic; very weak mobiles may still have a tail. The chip's own squelch also closes sooner (about 50 ms after the carrier drops instead of 80), with no extra drop-outs on weak signals in testing |
| **Toned channels** | On a channel with a receive tone, others' traffic on the same frequency doesn't stop the scan or hold dual watch, and doesn't light the green LED or `RX`. A carrier gets half a second for its tone to be recognised first |
| **Battery and power** | The battery voltage reads once a second and holds steady; while transmitting it updates live, so you can see the sag under load. The processor sleeps between tasks, the screen's panel sleeps once the backlight is out, and `SAVE` ramps the receiver's naps up the longer it's quiet |
| **RX timer** | While receiving, the top-left corner counts how long the signal has lasted, where the TX timer shows while you transmit |
| **FM RADIO** | Themed, with a large frequency and the same signal meter as the main screen and scans |
| **Look and feel** | Skull start-up logo with snow falling over it, an old-CRT switch-off as the backlight times out, colour themes you pick in `SETTINGS` (thirteen come with it, from Colorblind and Phosphor Amber to Decemberween and Halloween, and making your own is a text file; see [Themes](#themes)) and a lower key beep. The radio starts silently. `apps/colors.app` (COLORS) shows colour swatches for trying colours on the radio |

Screenshots: see the `preview_*.png` files in `UV-5RM Custom Firmware` (from the simulator; `preview_main_scan.png` has the main, scan and FM screens).

## Before you start: check your radio

This firmware only fits one hardware version. Radios that look identical can have a different chip.

1. Turn the radio off, then hold **8** while turning it on.
2. Read the text on the screen, then turn the radio off without pressing anything else.

| Screen says | What to do |
|---|---|
| `5RHNRFB-YP07` | This is the right hardware, so carry on |
| Anything else, such as `...NRF` or `...BK` | **Don't flash it.** It may boot but not transmit or receive |

## What you need

- A Windows PC. The tools are Python, so other systems may work, but they're untested.
- [Python](https://www.python.org/downloads/), plus the serial library: `py -m pip install pyserial`
- A Baofeng programming cable. The commands below assume `COM3`, so change it to match your port.

Run these from the `UV-5RM Custom Firmware` folder.

## Install

**1. Back up the radio.** Flash mode can't read it, so do this first, with the radio on and on
its main screen. This only reads. It may not answer until the radio has been power-cycled, and
the folder has to exist.

```
mkdir my-backup
py source-changes\radio_read.py COM3 my-backup\factory_memory.img
```

**2. Enter flash mode.** Turn the radio off, hold **both side buttons** and turn it on. The screen
stays black. Check that it answers (this doesn't write anything):

```
py source-changes\bootloader_probe.py COM3
```

**3. Flash.** This is the point of no return. It takes under a minute, so don't touch the radio or
the cable. The long number is a checksum, and the tool refuses a file that doesn't match it.

```
py source-changes\flash_bf.py UV-5RM_Custom_Firmware.BF COM3 0e38ccb31e974350
```

**4. Install the logo and apps.** Wait for the radio to restart to its main screen. This reads
everything back to confirm it.

```
py source-changes\setup_radio.py COM3 skull_logo.rgb565 64 apps
```

**5. Install the themes** (optional; without them the radio uses its built-in Phosphor Amber colours):

```
py source-changes\install_themes.py COM3
```

**6. Turn on transmit.** It starts off as a safety step. Go to `SETTINGS` and set `TXINH` to off.

**7. Set up bands.** Your radio keeps the channels it already had, but it has no bands until you
write them from the PC. Until then, `Band` only offers `ALL` and `CUSTOM RANGE`. See
[Programming channels](#programming-channels).

## Programming channels

Open `UV-5RM_Channels.html` in Chrome or Edge. Other browsers can't reach the cable. With the radio on
its main screen, pick where to start:

| Start from | Use it to |
|---|---|
| **Read my radio** | Change the channels and bands already on it, exactly as they are. A radio with no bands yet reads with none: add channels with their band from **Add defaults**, or make your own bands with **New band** |
| **Use defaults** | 54 channels, **all receive only**, in 12 bands: weather WX1-WX11 (1-11, not scanned), GMRS/FRS 1-22 (12-33), MURS 1-5 (34-38) and PMR446 1-16 (39-54). See below |
| **Open a file** | Reopen a list you saved, or a backup made while writing |

The page lists your channels under each band. A **band** is a set of channels, like Weather or Air:
on the radio, press **Search (green key)** to open the Band menu and pick one, then hold **#** to scan
it, pressing **VFO/MR (orange key)** to change the scan speed. `ALL` is always there. A and B each
keep their own band: picking one changes the selected side's band, and **A/B** brings back the
other side's.

- **Make a band:** click **New band**, and give it a name for the Band menu and a short name for the
  main screen. The radio holds up to 16.
- **Add a channel:** click **Add channel** on a band's bar to add it to that band, or at the top.
- **Change a band:** **Edit** renames it. **Delete** removes it, and you choose whether its channels
  stay on the radio.
- **Edit a channel:** click it. Its band tickboxes put it in any number of bands. `TX tone` and
  `RX tone` work like the radio's own menus. **✕** deletes it, and **Undo** brings it back.
- **Choose what scans:** a band scans its channels that have **Scan** ticked. Tick a band's bar to tick
  all of them.
- **Write to radio:** shows what will change before anything is written. A backup of the radio's
  channels downloads first, and the radio restarts when it's done.
- **Save to file:** keeps your channels and bands to reopen later.

The radio then ends up with exactly the channels and bands in the list. Channels that are on the radio
but not in the list get removed, and the check before writing shows them.

**Quick messages:** click **Quick messages**, on the start screen or at the top of the page. **Read from
radio** shows the ones on your radio, and **Write to radio** saves your changes and checks them. Each
is up to 50 characters, and letters become capitals. **Use built-in messages** puts back the ones the
radio came with. Writing them doesn't touch your channels.

**The defaults:** every channel is receive only, so nothing transmits by accident. To transmit on one,
click it and change **Receive only** to **Same as receive**.

**Add defaults…**, in the list view next to **New band**, adds one set of default channels to the list
you're editing: **Weather (US/Canada)**, **GMRS/FRS**, **MURS**, **PMR446 (Europe)**, or **All of
these**. Pick more sets one after another. Each set goes on the lowest free channel numbers, in its own
band, which is made if the list doesn't have it yet. Channels already in the list are skipped, and
**Undo** takes back the last set. **Replace the list with the defaults** swaps in the whole default list.
After **Read my radio**, **Write to radio** then puts the result on that radio.

Weather is the 7 US and Canadian weather channels (WX1-WX7, 162.400-162.550 MHz), plus 161.650 and
161.775 (Canadian marine weather), 163.275 (a former US weather channel, rarely used) and 161.750 (the
Canadian Coast Guard's Great Lakes marine broadcast). They aren't on the scan list, since a weather
station transmits all the time and would stop every scan; tick the WEATHER bar to scan them. Europe
has no equivalent public weather radio network, so there's no European weather set.

The 12 bands are WEATHER, POLICE FIRE EMS, FED & GOV, UTILITIES, RAILROAD, AIR TRAFFIC, REPEATERS, FRS,
GMRS, MURS, FRS GMRS MURS and PMR446. Weather, GMRS/FRS, MURS and PMR446 channels are in their own bands;
GMRS channels are also in FRS and FRS GMRS MURS, and MURS channels in FRS GMRS MURS. The rest start
empty, ready for your own channels.

Each channel's width and power follow its service's rules, as far as the radio allows. The radio has
High (about 8 W), Mid (about 5 W) and Low (about 1 W), plus VLow, a very low level for close-range
testing (unmeasured; well below Low). Menus and the power key go weakest first: VLow, Low, Mid, High.
VLow is stored as power value 3, which stock firmware may treat as High, so don't leave VLow channels
in a radio you return to stock. GMRS 1-7 are on Mid, for their 5 W limit, and
GMRS 15-22 on High; GMRS 8-14, MURS and PMR446 are on Low. GMRS 8-14 and PMR446 allow only 0.5 W,
below the radio's lowest setting. GMRS needs an FCC licence, and PMR446 is licence-free in Europe but
not in the US. This radio isn't type-accepted for GMRS, MURS or PMR446, so check what's legal where you
are before you transmit.

**Themes:** click **Themes**, on the start screen or at the top of the page. It starts with the themes
from `themes/`; **Read from radio** shows the ones on your radio instead. **✕** or **Cancel** (or Esc)
closes it and undoes any changes since you opened it. Pick a theme to change each
colour with a colour picker, or type the radio's 4-digit code. Colours snap to the ones the radio's
screen can show, and two mock-ups show a menu and the main screen as you go. **Copy**, **Delete** and the
arrows add, remove and reorder themes. **Save theme to file** and **Open theme files** use the same
`.txt` files as `themes/`. **Write to radio** replaces every theme on the radio and checks them; your
channels and everything else stay as they are.

## PAGER

Set a paging frequency on the main screen, then open `PAGER`. It listens with the speaker muted
and lists pages newest first: the pager address, then the message. Menu shows a page in full; a
`!` after the address means some of it couldn't be corrected.

- **Title row:** baud rate, modem setting (`S1` to `S8`), `W`/`N`, squelch (`Q0` to `Q9`), and
  `AUTO` while searching or `LOCK` once a setting decodes. `MON` shows while monitoring.
- **Counters:** `SY` syncs, `CW` codewords, `OK` good codewords, `FX` corrected.
- **Keys:** `1` baud rate (and manual from then on), `2` steps `AUTO`, `S1` to `S8` by hand, then
  `AUTO` again, `3` wide/narrow, `#` squelch for this session, `0` monitor, `5` reset the
  counters. The backlight stays on while `PAGER` is open.
- **`AUTO`:** tries one setting per transmission (or per 30 s of a carrier that stays up) until one
  decodes, then holds it. The setting is saved, by `AUTO` or by hand, so later searches start
  there and only try its two polarities at each baud rate. A held setting is given up only after
  10 minutes without a page, since on a busy channel carrying other modes POCSAG pages can be far
  apart.
- **Text pages:** pages marked numeric that read as text are shown as text (`F0 TXT`). FLEX, used
  for much text paging, is 4-level FSK at its common speeds, which this radio's modem can't
  receive.
- **Squelch:** `AUTO` tells transmissions from static by the squelch, so set it (`#`) to stay
  closed between transmissions.
- **Privacy:** in the US, receiving paging signals is legal, but the content of display pages is
  private under the ECPA (tone-only pages are exempt). Keep what you see to yourself.

The saved setting is a 4-byte record in the app data area at 0x196000, clear of the quick
messages (0x194000-0x1953FF), the themes (0x1E0000) and TEXT's log (0x1F0000).

## Settings

`SETTINGS` splits the stock radio menu in two, so it's clear what a change affects:

| Menu | What's in it | Saved where |
|---|---|---|
| `CURRENT CHANNEL` | `W/N`, `PWR`, `RX TONE`, `TX TONE`, `SHIFT`, `OFFSET`, `RX SCRAMBLE`, `BUSY LOCK`, `SCAN` | On the channel you're on, when you press Menu to confirm |
| `RADIO` | `SQL`, `MIC GAIN`, `STEP`, `TOT`, `TDR`, `WATCH PRIORITY`, `SAVE`, `TXINH`, `SCANMD`, `RIT`, `CH DISP` | One value for the whole radio |

- **Confirm to save:** scrolling through values only previews them. Menu saves, and Exit puts the old
  value back.
- **Receive-only channels:** these keep their blank transmit frequency, so `SHIFT` and `OFFSET` don't
  change them.
- **`SCAN`:** shows `N/A` in frequency mode.
- **`MIC GAIN`:** `DEFAULT` is the louder level we settled on by ear. The numbers 0 to 127 don't work
  like a volume knob, so if you change it, check how you sound on another radio. Pressing 0 while
  editing returns to `DEFAULT`. The deviation at `DEFAULT` hasn't been measured, so ask someone how
  you sound before relying on it.
- **`WATCH PRIORITY`:** the channel to keep an eye on; type its number. To turn it off, press
  Menu to edit (it shows `MENU=OFF`) and press Menu again before typing a digit, or type 000. While
  it's set, the status bar shows `WP` (`DWP` with dual watch, the two sharing their W). On the
  main screen, with the squelch closed, the radio checks it for about 30 ms every second. Only a
  real carrier switches the selected side to it (band noise above the squelch doesn't), and on a
  channel with a receive tone, only once that tone decodes. After 5 s of quiet it goes back; a key
  press keeps you on it. It works with dual watch too, so three channels are watched; the check happens while
  the selected side is being listened to. A channel scan visits it every 2 s, whatever band is
  being scanned.
- **`ID`** (under `ANI`): this radio's 3-digit ANI ID, sent after the separator when `ANI-TX` is
  on. Until it's set it shows `---` and 000 is sent. Copying settings to another radio copies the
  ID too, so give each radio its own.
- **`RX DE-EMPH`** (under `AUDIO`): `ON`, the default, gives smoother received audio with less hiss.
  `OFF` gives brighter, punchier audio for weak or muffled stations. It takes effect when you
  leave `SETTINGS`.
- **`SAVE`:** power save for the receiver, `OFF` or the longest sleep between checks, `100MS` to
  `1.6S`. After 10 s without a key press or signal, the receiver naps between quick checks, and the
  naps lengthen up to the chosen time by the time the backlight goes out. Each check takes about
  30 ms, staying up longer only if something is near the squelch. A key press or signal brings it
  straight back.
- **`SQL`:** squelch, 0 to 9 or `AUTO`. `AUTO` measures the typical noise on the frequency you're
  on and opens 8 dB above it (closing at 5 dB), following the noise as it changes. A signal doesn't
  move it unless it lasts a minute. While scanning, each channel keeps its own noise reading until
  power-off, learned over the first few passes.
- **`ABR`** (under `DISPLAY`): how long the backlight stays on, `5S` to `120S` (5, 10, 15, 20, 30,
  60, 90 or 120 s), or `OFF` to keep it on.
- **`BRIGHT`** (under `DISPLAY`): backlight brightness, 1 to 8. 8, the default, is full brightness.
  The light timer still turns it off, and it comes back at the level you chose.
- **`CONTRAST`** (under `DISPLAY`): 1 to 4, darkest to lightest. 1 to 3 give deeper blacks and warmer
  colours, closer to an old phosphor screen. 4, the default, is the original look, with the logo
  clearly visible behind the menus. Both take effect when you leave `SETTINGS`.
- **Listening while in `SETTINGS`:** received audio keeps playing while you change settings, with a
  short gap when you move between some groups.
- **`RX SCRAMBLE`:** this only unscrambles received audio, from radios using standard voice-inversion
  scramble groups 1 to 8. This chip doesn't scramble what it transmits, so it gives you no privacy.
- **CALL button:** set to `TEXT` under `KEYS` → `S1-SH`. If yours doesn't open `TEXT` after flashing,
  set it there.
- **Search (green key):** `KEYS` → `SRCH-SH` and `SRCH-LG` set what a short and a long press do. The
  default short press, `BANDS`, opens the Band menu. If you give it something else, set `BANDS` on
  another key, or the radio has no way to change band.

## Themes

`SETTINGS` → `DISP` → `THEME` picks the colours for the whole radio, apps included. While editing it,
up and down switch the screen to each theme straight away; Menu keeps it and Exit goes back.

The themes that come with it, in the order the radio lists them: COLORBLIND (blue and orange, for
red/green colour blindness), CYBERPUNK, DARK TACTICOOL, DECEMBERWEEN, GRAYSCALE, HALLOWEEN, LCARS,
LIGHT, MLP (pastels), PHOSPHOR (amber, green and red mixed), PHOSPHOR AMBER, PHOSPHOR GREEN and
PHOSPHOR RED. Installing them moves your saved choice to whichever theme is now in its place, so
pick yours again after installing.

Each theme is a text file in `UV-5RM Custom Firmware/themes/`: a `name` (up to 16 characters) and a
colour per role, as `RRGGBB` or as the radio's own 4-digit RGB565 (the codes COLORS shows). Lines
starting with `#` are comments. The files are installed in name order, up to 50:

| Setting | What it colours | If left out |
|---|---|---|
| `background`, `text`, `bright`, `dim`, `line`, `alert`, `green` | Screen, normal text, highlights, hints, rules and grids, transmit and warnings, battery | Required |
| `list_text` | Unselected menu rows | `text` |
| `second` | The other side's frequency on the main screen | `dim` |
| `red` | Apps' transmit indicators | `alert` |
| `gray` | Battery voltage | `dim` |
| `select_bg`, `select_text` | Selected rows and the selected A/B side | `bright`, `background` |
| `title_bg`, `title_text` | Title bars | `background`, `bright` |
| `backdrop` | The logo's tint behind menus, at its brightest | `line` |
| `meter_low`, `meter_high`, `meter_top` | Signal meter: 10 steps low to high, then 3 to top | `line`, `bright`, `green` |
| `meter` | Or all 13 meter segments, weakest first | |

```
py source-changes\install_themes.py --check                 checks the files
py source-changes\install_themes.py --preview previews       draws each theme on the real screens
py source-changes\install_themes.py COM3                    installs them all
```

Installing replaces every installed theme and reads them back to check; nothing else on the radio
changes. `UV-5RM_Channels.html` can also edit and install themes, with a colour picker and previews. The boot logo and snow keep their own colours, as do SPECTRUM's waterfall and BAND SWEEP's
graph.

## Using TEXT

Both radios need `TEXT` open, on the same simplex frequency. It uses the frequency the radio was on
when you opened it. Don't use a repeater. Press **CALL** to open it from the main screen, and press
**CALL** again to go straight back to the radio.

An incoming message plays a low then a high note (`boo BEE`). When the other radio confirms one of
yours, you hear the reverse (`BEE boo`). Messages never get a roger tone.

| Key | Action |
|---|---|
| Number keys | Type, flip-phone style; the letters are shown at the top of the screen |
| **Menu** | Send |
| **Exit** | Delete a letter; stops retries while sending; closes the app when nothing is typed |
| Hold **Exit** | Close the app |
| **Up / Down** | Scroll saved messages |
| **VFO/MR (orange key)** | Open the quick messages (see below) |
| **Search (green key)** | Send a numbered test ping |
| Hold **\*** | Lock or unlock the keys, as on the main screen |
| **A/B (blue key)** | Switch between low (default) and high power |
| Hold **#** twice | Erase all saved messages |

**Quick messages:** press **VFO/MR (orange key)** for a list of ten ready-made messages. Pick one with **Up/Down**
or its number key (**0** is the tenth), then press **Menu** to send it. **#** copies it into the
typing box instead, so you can add to it first, and **Exit** or **VFO/MR** closes the list. The radio
comes with these, which you can change from the PC (see [Programming channels](#programming-channels)):

`COPY THAT`, `YES`, `NO`, `ARE YOU OK?`, `ALL OK HERE`, `ON MY WAY`, `ARRIVED SAFE`, `WHERE ARE YOU?`,
`STAY PUT, I'M COMING TO YOU`, `EMERGENCY! NEED HELP NOW`

**Key lock:** while the keys are locked, the bottom line says so and only holding **\*** does
anything. Messages still arrive and are still confirmed, and **CALL** still goes back to the radio.

| Mark | Meaning |
|---|---|
| `>` | Sent, waiting for a reply |
| `+` | The other radio confirmed it |
| `!` | Never confirmed. It may still have arrived, since only the reply may have been lost |
| `<` | Received |

**Limits:**
- A radio only receives while `TEXT` is open.
- It's built for two radios; with more, the automatic replies would collide.
- Messages have **no encryption**, and they're stored unencrypted on the radio. Scrambling isn't
  security, so any radio with this app can read them.
- Range and long messages have barely been tested. Most testing was short pings a few feet apart.

## Legal

You're responsible for what you transmit.

- **`TEXT` transmits on its own.** With the app open, the radio sends a reply automatically to any
  message it receives, so stay on a frequency you're licensed for.
- **Ham bands:** you need a license and must identify with your callsign. `TEXT` doesn't send one,
  so you'd have to identify by voice. Encrypting messages isn't allowed.
- **FRS, GMRS and MURS:** this radio isn't type-accepted for them, so treat those channels as
  receive-only. Rules also vary by country.
- **Power:** output hasn't been measured, and the radio's actual power may differ from its label.

## Diagnostic firmware

`UV-5RM_Diagnostic_Firmware.BF` turns a radio into a receive-only test instrument that logs over
the programming cable (115200 baud, one text line per reading). It never transmits and never writes
flash, so flashing the normal firmware back picks up with your settings and channels as they were.
By default it surveys your scan channels; over the cable it can sweep any tunable range in fixed
steps, follow one channel, or read and write the RF chip's registers. The screen shows what it's
doing, the frequency, mode and tone, and the signal level in dBm with a bar, and the title bar turns
orange on a signal and green once the squelch opens, so it can be read from a distance.

```
py source-changes\diag_log.py COM3 survey.log 2
py source-changes\diag_log.py COM3 sweep.log 0.5 --cmd "S 144000 148000 12500"
```

The second argument is the log file and the third the hours to run. `diag.rs` in
`firmware-source/src/app` lists the commands and the log line formats. Build it with
`cargo build --release --features diag`.

## Building from source

`firmware-source` is the complete source of the firmware and apps. It needs
[Rust](https://rustup.rs); build from inside `firmware-source`, because that is where
`rust-toolchain.toml` adds the ARM target (from anywhere else the build fails with "can't find crate
for `core`"). Use a short `--target-dir`, because long paths break linking on Windows.

```
cd firmware-source
cargo build --release --target-dir C:/t/fw
py ../source-changes/elf2bin.py C:/t/fw/thumbv7em-none-eabi/release/bf5rh-fw ../fw.bin
cd ..
py source-changes/wrap_bf.py fw.bin my_build.BF FACTORY_FOLDER
```

`wrap_bf.py` checks its encryption against factory images before wrapping: `FACTORY_FOLDER` is a copy
of the `factory_firmware` folder from
[amoxu/Baofeng-UV-5RM-5RH-RE](https://github.com/amoxu/Baofeng-UV-5RM-5RH-RE). Those images are only
for that check; never flash them. A build won't match a released `.BF` byte for byte unless it uses
the same compiler: rebuilds with Rust 1.98 to 1.100 all came out different.

To fit the new features, the firmware turns seven app calls that none of the included apps use into
stubs: RF gain read and adjust, mic level, monitor, tone off, and the satellite apps' clock. They're
marked in `src/app/overlay.rs`. `firmware-source/apps/scramblelab` is a test bench for the RF chip's
scramble registers, kept for reference and not installed.

Bands are stored on the radio in the spare channel slots 1000 to 1015, and each channel's bands are a
16-bit mask in its record's bytes 17-18. `src/app/modes.rs` describes the format.

Quick messages are ten 64-byte records at the start of the app data area (0x194000): `Q`, a length,
then the text. A record without the `Q` reads as the built-in message in `textapp`. The page writes
them with the programming port's satellite-table command and reads them back with its raw flash read,
so they need no firmware change. To fit them in its 8 KB, `textapp` uses its own small byte-copy
routines in place of the library's faster but much larger ones.

`source-changes` holds the PC tools. `py source-changes\build_channels_page.py .` (from the repo root)
rebuilds `UV-5RM_Channels.html` from `channels_template.html` and the defaults in
`channels_builtin.csv`, taking its tone lists from the firmware and its themes and theme rules from
`themes/` and `install_themes.py`. Adding `--test` also writes `channels_test.html`, which runs the
page's tests against a simulated radio when opened in Chrome.

The theme previews, in the page and from `install_themes.py --preview`, are the radio's own main
screen (transmitting) and menu: the simulator runs the firmware's screen code and records which
theme colour each pixel is drawn in, kept in `source-changes/theme_screens.json`. After changing
the main screen, the menus, the fonts or the logo, run `py source-changes\theme_screens.py make`
(it needs Rust); building the page or a preview stops with a reminder until you do.

`source-changes/simulator` runs
the apps against a simulated radio, with no hardware needed:

```
cargo build --release --manifest-path source-changes/simulator/Cargo.toml --target x86_64-pc-windows-msvc --target-dir C:/t/sim
C:/t/sim/x86_64-pc-windows-msvc/release/sim.exe out-folder skull_logo.rgb565
```

The output folder has to exist. The simulator only checks logic, so it can't prove how a real radio
behaves on the air.

## Credits and license

- Firmware base: [bf-5rh-firmware-open](https://github.com/sophiel-meow/bf-5rh-firmware-open)
- Modem settings researched from the UV-K5 community's
  [messenger firmware](https://github.com/kamilsss655/uv-k5-firmware-custom)
- Licensed under GPL-3.0, the same as the firmware it's built on. See `LICENSE`.

Provided as is, with no warranty.
