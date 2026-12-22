//! Diagnostic firmware (`--features diag`): the radio as a receiver-side
//! sensor that logs over the programming cable (115200 baud, text lines).
//!
//! It never transmits and never writes flash: settings, channels and the
//! rest of the memory stay exactly as they were, and flashing the normal
//! firmware back picks up where the radio left off.
//!
//! Survey (the default at power-on): every scan channel in turn. Each visit
//! logs the receiver settling after the retune, and a channel with a carrier
//! is then followed every 10 ms until the carrier has been gone 0.4 s, so
//! tone decode, squelch flicker and tails are all in the log.
//!
//! Sweep (`S` command): any tunable range in fixed steps, independent of
//! the channel list, with the same settle line and carrier follow. The
//! chip tunes 16-560 MHz and 740-1120 MHz.
//!
//! Lines sent (all times in ms since power-on):
//!   I,<text>                        start-up / acknowledgements
//!   H,ms,ch,khz,tone,r@1,..,r@50,n@1,..,n@50,g@50,hz
//!                                   a visit: RSSI raw (dBm = raw - 170) and
//!                                   noise at 1,2,3,5,8,12,20,30,50 ms;
//!                                   ch 0 = a sweep step
//!   E0,ms,ch,khz,tone,hz            a carrier: following starts
//!   E,dt,rssi,noise,glitch,status,ctc   every 10 ms while followed (status =
//!                                   reg 0x0C, ctc = reg 0x68, raw hex)
//!   E1,ms,ch,dur,match_ms           following ended (match_ms = first tone
//!                                   match after E0, 65535 = never)
//!   B,ms,cv                         battery, centivolts, every 10 s
//!   R,aa,vvvv                       a register read
//!
//! Commands (a line each, hex numbers):
//!   A           survey all scan channels (default)
//!   C n         follow channel n (1-based, decimal) continuously
//!   S lo hi st [N] [AM]
//!               sweep lo..hi kHz in st Hz steps (decimal), repeating;
//!               wide FM unless N (narrow) / AM given. Example:
//!               S 462400 462800 6250 N
//!   P           pause / resume
//!   R aa        read chip register aa
//!   W aa vvvv   write chip register aa (until the next retune for most)
use super::{modes, App, ChVfoMode, MAX_CHANNEL_NUM};
use crate::hal::{uart, uptime};
use crate::ui::{put_dec, put_num, Sink, TextBuf};
use cortex_m::peripheral::SYST;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

/// Settle samples after a retune, in ms.
const SETTLE_MS: [u32; 9] = [1, 2, 3, 5, 8, 12, 20, 30, 50];
/// Noise at or below this is a carrier (the scan's own threshold), judged
/// at 20 and 30 ms: only then does it separate carriers from noise. With
/// no signal at all (a dummy load) the reading idles at 48-52 and its
/// 50 ms value dips under 45, which started 30 s follows of nothing.
const CARRIER_NOISE: u8 = 45;
/// ...and the level must be at least this (RSSI raw, -118 dBm): an empty
/// input reads -128 to -120 dBm.
const CARRIER_RSSI: u16 = 52;
/// ...and this far (dB) over the step's learned floor: where the floor is
/// itself high (VHF here sits at -87 dBm) noise passed the fixed level and
/// started 0.4 s follows.
const FLOOR_MARGIN: u16 = 6;
/// While following: noise at or above this (or the level under
/// CARRIER_RSSI) counts as the carrier gone...
const GONE_NOISE: u8 = 55;
/// ...once it has lasted this long (ms), so the tail is logged too.
const GONE_MS: u32 = 400;
/// Longest a survey follows one carrier (ms) before moving on.
const FOLLOW_MAX_MS: u32 = 30_000;
/// A channel whose carrier lasted the whole FOLLOW_MAX_MS is steady (a
/// constant weak carrier): later visits only log its settle line for this
/// long (ms), so the sweep keeps moving.
const STEADY_SKIP_MS: u32 = 600_000;

/// When each channel last ran a follow to FOLLOW_MAX_MS (ms, 0 = never).
static mut STEADY: [u32; MAX_CHANNEL_NUM as usize] = [0; MAX_CHANNEL_NUM as usize];

/// Each channel's / step's noise floor (RSSI raw, 0 = not learned yet),
/// learned from visits without a carrier.
static mut FLOOR: [u8; MAX_CHANNEL_NUM as usize] = [0; MAX_CHANNEL_NUM as usize];

fn floor(ch: u16) -> &'static mut u8 {
    unsafe { &mut (*core::ptr::addr_of_mut!(FLOOR))[ch as usize % MAX_CHANNEL_NUM as usize] }
}

fn steady(ch: u16) -> &'static mut u32 {
    unsafe { &mut (*core::ptr::addr_of_mut!(STEADY))[ch as usize % MAX_CHANNEL_NUM as usize] }
}

const T_MS: u32 = 10; // uptime ticks per ms

fn ms() -> u32 {
    uptime::now32() / T_MS
}

struct Line(TextBuf<160>);

impl Line {
    fn new(tag: &str) -> Self {
        let mut l = Line(TextBuf::new());
        l.0.write_str(tag).ok();
        l
    }
    fn n(&mut self, v: u32) -> &mut Self {
        self.0.write_str(",").ok();
        put_dec(&mut self.0, v);
        self
    }
    fn x(&mut self, v: u32, digits: u8) -> &mut Self {
        self.0.write_str(",").ok();
        put_num(&mut self.0, v, digits, b'0', 16);
        self
    }
    fn s(&mut self, t: &str) -> &mut Self {
        self.0.write_str(",").ok();
        self.0.write_str(t).ok();
        self
    }
    fn send(&mut self) {
        self.0.write_str("\n").ok();
        uart::write_bytes(self.0.as_str().as_bytes());
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Survey,
    Follow(u16),
    Sweep,
}

/// The sweep range and step (Hz), and how to receive.
struct Sweep {
    lo_hz: u32,
    hi_hz: u32,
    step_hz: u32,
    wide: bool,
    am: bool,
    /// The current step's index from lo.
    i: u32,
}

struct State {
    mode: Mode,
    paused: bool,
    cmd: TextBuf<40>,
    ch: u16,
    sweep: Sweep,
    tuned: bool,
    sweeps: u32,
    events: u32,
    battery_at: u32,
    shown_at: u32,
    /// Live readings for the screen, and what the radio is doing.
    live: Live,
    activity: &'static str,
    live_at: u32,
    /// Title bar state drawn: 0 idle, 1 signal with squelch shut, 2 receiving.
    lit: u8,
    /// While following: the level under which the carrier counts as gone.
    gone_rssi: u16,
}

#[derive(Clone, Copy, Default)]
struct Live {
    dbm: i32,
    noise: u8,
    sq: bool,
    tone: bool,
    carrier: bool,
}

/// The diagnostic main loop; never returns. `power_key` reads the power
/// switch, `power_off` drops the power latch.
pub fn run<D>(
    app: &mut App,
    syst: &mut SYST,
    lcd: &mut D,
    power_key: &dyn Fn() -> bool,
    power_off: &dyn Fn(),
) -> !
where
    D: DrawTarget<Color = Rgb565>,
{
    // Survey every scan channel, in RAM only (nothing is saved).
    app.chan_mode = 0;
    app.sides[app.master].vfo_chan = ChVfoMode::Channel;
    app.watching = app.master;
    let mut st = State {
        mode: Mode::Survey,
        paused: false,
        cmd: TextBuf::new(),
        ch: MAX_CHANNEL_NUM,
        sweep: Sweep { lo_hz: 0, hi_hz: 0, step_hz: 0, wide: true, am: false, i: 0 },
        tuned: false,
        sweeps: 0,
        events: 0,
        battery_at: 0,
        shown_at: 0,
        live: Live::default(),
        activity: "SURVEY: CHECKING CHANNELS",
        live_at: 0,
        lit: 255,
        gone_rssi: CARRIER_RSSI,
    };
    Line::new("I,UV-5RM diag 3,115200,dBm=raw-170").send();
    draw_frame(lcd);
    loop {
        if power_key() {
            app.radio.rf_off(syst);
            power_off();
            loop {}
        }
        housekeeping(app, &mut st, lcd);
        if st.paused {
            st.activity = "PAUSED (SEND P TO RESUME)";
        }
        poll_commands(app, syst, &mut st);
        if st.paused {
            continue;
        }
        match st.mode {
            Mode::Survey => {
                let Some(next) = modes::next_in_band(app, st.ch, true, true, 0, MAX_CHANNEL_NUM) else {
                    continue;
                };
                if next <= st.ch {
                    st.sweeps += 1;
                }
                st.ch = next;
                tune(app, syst, next);
                st.activity = "SURVEY: CHECKING CHANNELS";
                visit(app, syst, &mut st, power_key, lcd);
            }
            Mode::Sweep => {
                let w = &mut st.sweep;
                let mut hz = w.lo_hz + w.i * w.step_hz;
                if hz > w.hi_hz {
                    w.i = 0;
                    hz = w.lo_hz;
                    st.sweeps += 1;
                }
                let (wide, am) = (w.wide, w.am);
                w.i += 1;
                tune_hz(app, syst, hz, wide, am);
                st.activity = "SWEEP: CHECKING STEPS";
                visit(app, syst, &mut st, power_key, lcd);
            }
            Mode::Follow(ch) => {
                // Retune only when the channel changes: a retune restarts the
                // chip's tone decoder.
                if st.ch != ch || !st.tuned {
                    st.ch = ch;
                    st.tuned = true;
                    tune(app, syst, ch);
                }
                st.activity = "WATCHING ONE CHANNEL";
                st.gone_rssi = CARRIER_RSSI;
                follow(app, syst, &mut st, u32::MAX, power_key, lcd);
            }
        }
    }
}

fn tune(app: &mut App, syst: &mut SYST, ch: u16) {
    app.load_channel_num(ch);
    app.apply_watching_to_radio(syst);
}

fn tune_hz(app: &mut App, syst: &mut SYST, hz: u32, wide: bool, am: bool) {
    use crate::device::radio::{Modulation, SubAudio};
    let c = &mut app.sides[app.watching].cfg;
    c.freq_hz = hz;
    c.tx_freq_hz = hz;
    c.wide_band = wide;
    c.modulation = if am { Modulation::Am } else { Modulation::Fm };
    c.subaudio_rx = SubAudio::None;
    c.subaudio_tx = SubAudio::None;
    app.apply_watching_to_radio(syst);
}

/// The channel number logged: 1-based, 0 while sweeping.
fn label(st: &State) -> u32 {
    if st.mode == Mode::Sweep { 0 } else { st.ch as u32 + 1 }
}

/// The STEADY slot: the channel, or the sweep step.
fn slot(st: &State) -> u16 {
    if st.mode == Mode::Sweep { (st.sweep.i % MAX_CHANNEL_NUM as u32) as u16 } else { st.ch }
}

fn tone_code(app: &App) -> u32 {
    use crate::device::radio::SubAudio;
    match app.sides[app.watching].cfg.subaudio_rx {
        SubAudio::None => 0,
        SubAudio::Ctcss(t) => t as u32,
        SubAudio::Dcs { code, inverted } => 0x10000 | (inverted as u32) << 12 | code as u32,
    }
}

/// One visit, just after a retune: log the settle curve, follow a carrier.
fn visit<D>(app: &mut App, syst: &mut SYST, st: &mut State, power_key: &dyn Fn() -> bool, lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    let t0 = uptime::now32();
    let mut r = [0u16; 9];
    let mut n = [0u8; 9];
    let mut g = 0u8;
    let mut last = None;
    for (i, &at) in SETTLE_MS.iter().enumerate() {
        while uptime::now32().wrapping_sub(t0) < at * T_MS {}
        let s = app.radio.diag_sample(syst);
        r[i] = s.rssi;
        n[i] = s.noise;
        g = s.glitch;
        last = Some(s);
    }
    let mut l = Line::new("H");
    let hz = app.sides[app.watching].cfg.freq_hz;
    l.n(ms()).n(label(st)).n(hz / 1000).n(tone_code(app));
    for v in r {
        l.n(v as u32);
    }
    for v in n {
        l.n(v as u32);
    }
    l.n(g as u32).n(hz).send();
    let k = slot(st);
    let skip = *steady(k) != 0 && ms().wrapping_sub(*steady(k)) < STEADY_SKIP_MS;
    let f = floor(k);
    let need = if *f == 0 { CARRIER_RSSI } else { CARRIER_RSSI.max(*f as u16 + FLOOR_MARGIN) };
    let carrier = n[6] <= CARRIER_NOISE && n[7] <= CARRIER_NOISE && r[8] >= need;
    if !carrier {
        let v = r[8].min(255);
        *f = if *f == 0 { v as u8 } else { ((*f as u16 * 7 + v) / 8) as u8 };
    }
    if let Some(s) = last {
        set_live(st, &s, carrier && !skip);
        show_live(app, st, lcd, false);
    }
    if carrier && !skip {
        st.gone_rssi = need.saturating_sub(3);
        let was = st.activity;
        st.activity = if st.mode == Mode::Sweep { "SWEEP: LOGGING A SIGNAL" } else { "SURVEY: LOGGING A SIGNAL" };
        let dur = follow(app, syst, st, FOLLOW_MAX_MS, power_key, lcd);
        st.activity = was;
        st.live.carrier = false;
        show_live(app, st, lcd, true);
        if dur >= FOLLOW_MAX_MS {
            *steady(k) = ms().max(1);
        }
    }
}

/// Logs the tuned channel every 10 ms until the carrier has been gone
/// GONE_MS (or `max_ms`), then a summary line.
fn follow<D>(app: &mut App, syst: &mut SYST, st: &mut State, max_ms: u32, power_key: &dyn Fn() -> bool, lcd: &mut D) -> u32
where
    D: DrawTarget<Color = Rgb565>,
{
    st.events += 1;
    let start = ms();
    let mut l = Line::new("E0");
    let hz = app.sides[app.watching].cfg.freq_hz;
    l.n(start).n(label(st)).n(hz / 1000).n(tone_code(app)).n(hz).send();
    let mut matched: u32 = 65535;
    let mut gone_since: Option<u32> = None;
    let mut next = uptime::now32();
    loop {
        while (uptime::now32().wrapping_sub(next) as i32) < 0 {}
        next = next.wrapping_add(10 * T_MS);
        let now = ms();
        let dt = now.wrapping_sub(start);
        let s = app.radio.diag_sample(syst);
        let ctc = app.radio.diag_reg(syst, 0x68);
        if matched == 65535 && s.status & 0xC400 != 0 {
            matched = dt;
        }
        let mut l = Line::new("E");
        l.n(dt).n(s.rssi as u32).n(s.noise as u32).n(s.glitch as u32).x(s.status as u32, 4).x(ctc as u32, 4).send();
        // The screen: live rows four times a second, the rest each second.
        let gone = s.noise >= GONE_NOISE || s.rssi < st.gone_rssi;
        set_live(st, &s, !gone);
        if now.wrapping_sub(st.live_at) >= 250 {
            let full = now.wrapping_sub(st.shown_at) >= 1000;
            if full {
                st.shown_at = now;
            }
            show_live(app, st, lcd, full);
        }
        if gone {
            let g = *gone_since.get_or_insert(now);
            if now.wrapping_sub(g) >= GONE_MS {
                break;
            }
        } else {
            gone_since = None;
        }
        if dt >= max_ms || power_key() || uart_pending() {
            break;
        }
    }
    let dur = ms().wrapping_sub(start);
    let mut l = Line::new("E1");
    l.n(ms()).n(label(st)).n(dur).n(matched).send();
    dur
}

/// A command byte waiting: stop following so it is handled.
fn uart_pending() -> bool {
    uart::peek_byte()
}

fn poll_commands(app: &mut App, syst: &mut SYST, st: &mut State) {
    while let Some(b) = uart::take_byte() {
        if b != b'\n' && b != b'\r' {
            if st.cmd.as_str().len() < 39 {
                st.cmd.write_str(core::str::from_utf8(&[b]).unwrap_or("?")).ok();
            }
            continue;
        }
        let line: TextBuf<40> = core::mem::replace(&mut st.cmd, TextBuf::new());
        let mut it = line.as_str().split(' ').filter(|s| !s.is_empty());
        let (Some(c), a, b) = (it.next(), it.next(), it.next()) else { continue };
        let dec = |s: Option<&str>| s.and_then(|s| s.parse::<u32>().ok());
        let hex = |s: Option<&str>| s.and_then(|s| u32::from_str_radix(s, 16).ok());
        match c {
            "A" => {
                st.mode = Mode::Survey;
                Line::new("I,survey").send();
            }
            "C" => {
                if let Some(n) = a.and_then(|s| s.parse::<u16>().ok()).filter(|&n| (1..=MAX_CHANNEL_NUM).contains(&n)) {
                    st.mode = Mode::Follow(n - 1);
                    st.tuned = false;
                    Line::new("I,follow").n(n as u32).send();
                }
            }
            "S" => {
                let tunable = |hz: u32| (16_000_000..=560_000_000).contains(&hz) || (740_000_000..=1_120_000_000).contains(&hz);
                let (lo, hi, step) = (dec(a).map(|k| k * 1000), dec(b).map(|k| k * 1000), dec(it.next()));
                match (lo, hi, step) {
                    (Some(lo), Some(hi), Some(step)) if lo <= hi && step >= 1000 && tunable(lo) && tunable(hi) => {
                        let (mut wide, mut am) = (true, false);
                        for o in it {
                            match o {
                                "N" => wide = false,
                                "AM" => am = true,
                                _ => {}
                            }
                        }
                        st.sweep = Sweep { lo_hz: lo, hi_hz: hi, step_hz: step, wide, am, i: 0 };
                        st.mode = Mode::Sweep;
                        Line::new("I,sweep").n(lo / 1000).n(hi / 1000).n(step).s(if wide { "W" } else { "N" }).s(if am { "AM" } else { "FM" }).send();
                    }
                    _ => Line::new("I,bad sweep").send(),
                }
            }
            "P" => {
                st.paused = !st.paused;
                Line::new(if st.paused { "I,paused" } else { "I,running" }).send();
            }
            "R" => {
                if let Some(r) = hex(a) {
                    let v = app.radio.diag_reg(syst, r as u8);
                    Line::new("R").x(r, 2).x(v as u32, 4).send();
                }
            }
            "W" => {
                if let (Some(r), Some(v)) = (hex(a), hex(b)) {
                    app.radio.diag_reg_w(syst, r as u8, v as u16);
                    let v = app.radio.diag_reg(syst, r as u8);
                    Line::new("R").x(r, 2).x(v as u32, 4).send();
                }
            }
            _ => Line::new("I,unknown").s(c).send(),
        }
    }
}

fn housekeeping<D>(app: &mut App, st: &mut State, lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    // poll_battery counts calls as 10 ms ticks.
    app.poll_battery();
    let now = ms();
    if now.wrapping_sub(st.battery_at) >= 10_000 {
        st.battery_at = now;
        Line::new("B").n(now).n(app.battery_voltage_cv() as u32).send();
    }
    if now.wrapping_sub(st.shown_at) >= 1000 {
        st.shown_at = now;
        show_live(app, st, lcd, true);
    } else if now.wrapping_sub(st.live_at) >= 250 {
        show_live(app, st, lcd, false);
    }
}

fn set_live(st: &mut State, s: &crate::device::radio::DiagSample, carrier: bool) {
    st.live = Live {
        dbm: s.rssi as i32 - 170,
        noise: s.noise,
        sq: s.status & 0x0002 != 0,
        tone: s.status & 0xC400 != 0,
        carrier,
    };
}

/// Screen layout: a title bar that turns orange on a signal and green once
/// the squelch opens on it (readable from a distance), then rows of 6x10
/// text. `full` also redraws the slow rows (mode, channel, counters).
const ROW_Y: [i32; 7] = [33, 46, 59, 72, 85, 98, 111];

fn show_live<D>(app: &App, st: &mut State, lcd: &mut D, full: bool)
where
    D: DrawTarget<Color = Rgb565>,
{
    use crate::device::radio::{Modulation, SubAudio};
    st.live_at = ms();
    let l = st.live;
    let lit = if !l.carrier { 0 } else if l.sq { 2 } else { 1 };
    if lit != st.lit {
        st.lit = lit;
        let (bg, fg, t) = match lit {
            0 => (Rgb565::BLACK, Rgb565::YELLOW, "DIAGNOSTIC"),
            1 => (Rgb565::new(31, 40, 0), Rgb565::BLACK, "SIGNAL"),
            _ => (Rgb565::GREEN, Rgb565::BLACK, "RECEIVING"),
        };
        lcd.fill_solid(&Rectangle::new(Point::new(0, 0), Size::new(160, 22)), bg).ok();
        crate::ui::font::text(lcd, t, 4, 15, &crate::ui::font::FONT_9X18, fg, None);
    }
    if full {
        row(lcd, 0, st.activity, Rgb565::CSS_LIGHT_BLUE);
        let mut t: TextBuf<28> = TextBuf::new();
        if st.mode == Mode::Sweep {
            let w = &st.sweep;
            let steps = (w.hi_hz - w.lo_hz) / w.step_hz.max(1) + 1;
            t.write_str("STEP ").ok();
            put_dec(&mut t, (w.i.max(1) - 1) % steps + 1);
            t.write_str(" OF ").ok();
            put_dec(&mut t, steps);
            t.write_str("  PASS ").ok();
            put_dec(&mut t, st.sweeps + 1);
        } else {
            t.write_str("CH ").ok();
            put_dec(&mut t, st.ch as u32 + 1);
            t.write_str(" ").ok();
            t.write_str(app.side_name_str(app.watching)).ok();
        }
        row(lcd, 1, t.as_str(), Rgb565::WHITE);
        let c = &app.sides[app.watching].cfg;
        let mut t: TextBuf<28> = TextBuf::new();
        let k = c.freq_hz / 100;
        put_dec(&mut t, k / 10_000);
        t.write_str(".").ok();
        put_num(&mut t, k % 10_000, 4, b'0', 10);
        t.write_str(match c.modulation {
            Modulation::Am => " AM",
            Modulation::Usb => " USB",
            _ => " FM",
        })
        .ok();
        t.write_str(if c.wide_band { " W " } else { " N " }).ok();
        match c.subaudio_rx {
            SubAudio::None => {
                t.write_str("NO TONE").ok();
            }
            sa => {
                let mut v: TextBuf<8> = TextBuf::new();
                let kind = crate::ui::standby::put_tone(&mut v, sa);
                t.write_str(kind).ok();
                t.write_str(v.as_str()).ok();
            }
        }
        row(lcd, 2, t.as_str(), Rgb565::WHITE);
        let mut t: TextBuf<28> = TextBuf::new();
        t.write_str("SWP ").ok();
        put_dec(&mut t, st.sweeps);
        t.write_str(" SIG ").ok();
        put_dec(&mut t, st.events);
        t.write_str(" ").ok();
        let cv = app.battery_voltage_cv() as u32;
        put_dec(&mut t, cv / 100);
        t.write_str(".").ok();
        put_num(&mut t, cv % 100, 2, b'0', 10);
        t.write_str("V ").ok();
        put_dec(&mut t, ms() / 60_000);
        t.write_str("M").ok();
        row(lcd, 6, t.as_str(), Rgb565::CSS_GRAY);
    }
    // Level: dBm, S units (S9 = -93 dBm, 6 dB each), noise reading.
    let mut t: TextBuf<28> = TextBuf::new();
    if l.dbm < 0 {
        t.write_str("-").ok();
    }
    put_dec(&mut t, l.dbm.unsigned_abs());
    t.write_str(" DBM S").ok();
    if l.dbm > -93 {
        t.write_str("9+").ok();
        put_dec(&mut t, (l.dbm + 93) as u32);
    } else {
        put_dec(&mut t, ((l.dbm + 147).max(0) / 6) as u32);
    }
    t.write_str("  NOISE ").ok();
    put_dec(&mut t, l.noise as u32);
    row(lcd, 3, t.as_str(), Rgb565::WHITE);
    // Bar: -130 to -40 dBm across the screen.
    let y = ROW_Y[4] - 9;
    let w = ((l.dbm + 130).clamp(0, 90) * 152 / 90) as u32;
    let bar = match lit {
        0 => Rgb565::CSS_GRAY,
        1 => Rgb565::new(31, 40, 0),
        _ => Rgb565::GREEN,
    };
    lcd.fill_solid(&Rectangle::new(Point::new(4, y), Size::new(w, 10)), bar).ok();
    lcd.fill_solid(&Rectangle::new(Point::new(4 + w as i32, y), Size::new(152 - w, 10)), Rgb565::new(4, 8, 4)).ok();
    let mut t: TextBuf<28> = TextBuf::new();
    t.write_str(if l.sq { "SQUELCH OPEN" } else { "SQUELCH SHUT" }).ok();
    if app.sides[app.watching].cfg.subaudio_rx != SubAudio::None {
        t.write_str(if l.tone { "  TONE OK" } else { "  TONE --" }).ok();
    }
    row(lcd, 5, t.as_str(), if l.sq { Rgb565::GREEN } else { Rgb565::WHITE });
}

fn draw_frame<D>(lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    lcd.fill_solid(&Rectangle::new(Point::new(0, 0), Size::new(160, 128)), Rgb565::BLACK).ok();
    crate::ui::font::text(lcd, "LOGGING ON CABLE - NEVER TX", 4, 125, &crate::ui::font::FONT_6X10, Rgb565::CSS_GRAY, None);
}

fn row<D>(lcd: &mut D, i: usize, s: &str, fg: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let y = ROW_Y[i];
    lcd.fill_solid(&Rectangle::new(Point::new(0, y - 9), Size::new(160, 12)), Rgb565::BLACK).ok();
    crate::ui::font::text(lcd, s, 4, y, &crate::ui::font::FONT_6X10, fg, None);
}
