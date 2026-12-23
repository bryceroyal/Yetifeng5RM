//! Fox Hunt: a large signal meter that says whether a transmitter is getting
//! stronger, plus a rough distance range once calibrated at a known distance.
//!
//! Receive-only. Never call `api.tone_on`: it maps to `Radio::rtone_on`, which
//! keys the transmitter, so it can't be used for a local signal-strength tone.

use bf5rh_abi::{
    Api, AppEvent, AppResult, FreqEntry, MeterCache, ENTRY_CANCEL, ENTRY_DONE, METER_LAST,
    METER_NO_SIGNAL, METER_RULE,
};

const KIND_SINGLE: u8 = 2;
const KEY_MENU: u8 = 12;
const KEY_EXIT: u8 = 13;

/// The colour scheme, shared with the firmware and the other apps.
#[path = "../../../theme.rs"]
mod theme;

const BLACK: u16 = theme::BLACK;
const WHITE: u16 = theme::TEXT;
const GRAY: u16 = theme::DIM;
const GRID: u16 = theme::LINE;
const BAR: u16 = theme::TEXT;
const PEAK: u16 = theme::BRIGHT;
const YELLOW: u16 = theme::BRIGHT;
const GREEN: u16 = theme::BRIGHT;
const RED: u16 = theme::RED;

/// The text grid and the receive meter, shared with the other apps.
#[path = "../../../grid.rs"]
mod grid;
#[path = "../../../rx_meter.rs"]
mod rx_meter;

const SCREEN_W: u16 = 160;
const SCREEN_H: u16 = 128;

const RSSI_DBM_BASE: i32 = 170;
const WINDOW_100US: u32 = 2_000;
/// A long segment is cut here, so a steady signal still shows a live trend.
const SEGMENT_100US: u32 = 50_000;

/// Above this the noise floor stops following, so a transmitter that never
/// unkeys (a beacon, NOAA Weather) doesn't end up counted as noise.
const FLOOR_CAP: u16 = 75; // -95 dBm
const FLOOR_RISE_100US: u32 = 100_000;
const SIGNAL_ABOVE_FLOOR: u16 = 8;
const LOST_ABOVE_FLOOR: u16 = 4;
const TREND_DB: i32 = 3;
const STRONG_RAW: u16 = 140; // -30 dBm: expect the reading to stop rising

const BAR_RAW_MIN: u32 = 40; // -130 dBm
const BAR_RAW_SPAN: u32 = 100; // up to -30 dBm

const AM_LOW_HZ: u32 = 108_000_000;
const AM_HIGH_HZ: u32 = 136_000_000;
const RX_MIN_HZ: u32 = 16_000_000;
const RX_MAX_HZ: u32 = 560_000_000;

const FREQ_DIGITS: usize = 6;
const DIST_DIGITS: usize = 4;
/// The meter's strip, under a rule at `METER_TOP - 2` (as on the main screen).
const METER_TOP: i16 = rx_meter::TOP as i16;
/// Text-grid rows: level (2x), bar, trend (2x), distance, peak, key hints.
const LEVEL_ROW: i16 = 2;
const BAR_ROW: i16 = 4;
const TREND_ROW: i16 = 6;
const DIST_ROW: i16 = 9;
const PEAK_ROW: i16 = 10;
const HINT_ROW: i16 = 12;
const DIST_MAX_TENTHS: u64 = 99_999;

/// `10^(x/20)` times 1000, for x in 0..20 dB.
const DB_TO_RATIO: [u16; 20] = [
    1000, 1122, 1259, 1413, 1585, 1778, 1995, 2239, 2512, 2818, 3162, 3548,
    3981, 4467, 5012, 5623, 6310, 7079, 7943, 8913,
];

#[derive(Clone, Copy, PartialEq)]
enum View {
    Meter,
    InputFreq,
    InputDist,
}

struct State {
    view: View,
    hz: u32,
    wide: bool,
    audio: bool,

    window_100us: u32,
    window_sum: u32,
    window_n: u32,
    floor: u16,
    floor_known: bool,
    floor_timer_100us: u32,

    present: bool,
    has_reading: bool,
    level: u16,
    peak: u16,

    seg_sum: u32,
    seg_n: u32,
    seg_100us: u32,
    skip_window: bool,
    reference: u16,
    has_reference: bool,

    cal_level: u16,
    cal_tenths: u32,
    has_cal: bool,

    input: FreqEntry,
    meter: MeterCache,
    /// 0 none, 1 needs a signal, 2 bad value
    notice: u8,

    dirty: bool,
    full: bool,
}

static mut STATE: State = State {
    view: View::Meter,
    hz: 0,
    wide: true,
    audio: true,
    window_100us: 0,
    window_sum: 0,
    window_n: 0,
    floor: FLOOR_CAP,
    floor_known: false,
    floor_timer_100us: 0,
    present: false,
    has_reading: false,
    level: 0,
    peak: 0,
    seg_sum: 0,
    seg_n: 0,
    seg_100us: 0,
    skip_window: false,
    reference: 0,
    has_reference: false,
    cal_level: 0,
    cal_tenths: 0,
    has_cal: false,
    input: FreqEntry::new(FREQ_DIGITS as u8, 3),
    meter: MeterCache::new(),
    notice: 0,
    dirty: true,
    full: true,
};

fn state() -> &'static mut State {
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}

pub fn entry(api: &Api, ev: AppEvent) -> AppResult {
    match ev {
        AppEvent::Enter => enter(api),
        AppEvent::Key { id, kind } => key(api, id, kind),
        AppEvent::Tick { dt_100us } => tick(api, dt_100us),
        AppEvent::Draw => draw(api),
        AppEvent::Leave => leave(api),
    }
}

/// Readings and calibration only mean something for one frequency.
fn reset_readings(st: &mut State) {
    st.window_100us = 0;
    st.window_sum = 0;
    st.window_n = 0;
    st.floor = FLOOR_CAP;
    st.floor_known = false;
    st.floor_timer_100us = 0;
    st.present = false;
    st.has_reading = false;
    st.level = 0;
    st.peak = 0;
    st.seg_sum = 0;
    st.seg_n = 0;
    st.seg_100us = 0;
    st.has_reference = false;
    st.has_cal = false;
}

fn tune(api: &Api, st: &State) {
    let am = (AM_LOW_HZ..=AM_HIGH_HZ).contains(&st.hz);
    (api.set_modulation)(if am { 1 } else { 0 });
    (api.set_rx_freq)(st.hz);
    (api.set_bandwidth)(st.wide);
    (api.set_subaudio_rx)(0);
    (api.set_sql_level)((api.settings_get)(0) as u8);
    (api.enter_rx)();
    if !st.audio {
        mute(api);
    }
}

/// `enter_rx` hands squelch and audio to the firmware; taking that back mutes.
fn mute(api: &Api) {
    (api.set_holds_rx)(false);
    (api.set_af_out)(false);
}

fn enter(api: &Api) -> AppResult {
    let st = state();
    st.view = View::Meter;
    st.hz = (api.get_master_freq)();
    st.wide = (api.get_master_wide)();
    st.audio = true;
    st.input.clear();
    st.notice = 0;
    st.dirty = true;
    st.full = true;
    reset_readings(st);
    (api.set_agc_fix)(-1);
    (api.set_backlight_hold)(true);
    tune(api, st);
    AppResult::Continue
}

fn leave(api: &Api) -> AppResult {
    (api.set_af_out)(false);
    (api.set_backlight_hold)(false);
    AppResult::Continue
}

fn close_segment(st: &mut State) {
    if st.seg_n > 0 {
        st.reference = (st.seg_sum / st.seg_n) as u16;
        st.has_reference = true;
    }
    st.seg_sum = 0;
    st.seg_n = 0;
    st.seg_100us = 0;
}

fn update_floor(st: &mut State, avg: u16) {
    if !st.floor_known || avg < st.floor {
        st.floor = avg.min(FLOOR_CAP);
        st.floor_known = true;
        st.floor_timer_100us = 0;
    } else if st.floor < FLOOR_CAP
        && st.floor_timer_100us >= FLOOR_RISE_100US
    {
        st.floor += 1;
        st.floor_timer_100us = 0;
    }
}

fn finish_window(st: &mut State) {
    let avg = (st.window_sum / st.window_n.max(1)) as u16;
    let elapsed = st.window_100us;
    st.window_100us = 0;
    st.window_sum = 0;
    st.window_n = 0;
    st.floor_timer_100us = st.floor_timer_100us.saturating_add(elapsed);
    update_floor(st, avg);

    let on = if st.present {
        avg >= st.floor + LOST_ABOVE_FLOOR
    } else {
        avg >= st.floor + SIGNAL_ABOVE_FLOOR
    };
    if on != st.present {
        st.present = on;
        st.dirty = true;
        if on {
            st.skip_window = true;
        } else {
            close_segment(st);
        }
    }
    if !on {
        return;
    }

    // The trend and distance move with the running average, not just the level.
    st.dirty = true;
    st.level = avg;
    st.has_reading = true;
    st.peak = st.peak.max(avg);
    if st.skip_window {
        st.skip_window = false;
        return;
    }
    st.seg_sum += avg as u32;
    st.seg_n += 1;
    st.seg_100us = st.seg_100us.saturating_add(elapsed);
    if st.seg_100us >= SEGMENT_100US {
        close_segment(st);
    }
}

fn tick(api: &Api, dt: u32) -> AppResult {
    let st = state();
    if st.view == View::Meter {
        st.window_sum += (api.read_rssi)() as u32;
        st.window_n += 1;
        st.window_100us = st.window_100us.saturating_add(dt);
        if st.window_100us >= WINDOW_100US {
            finish_window(st);
        }
    }
    AppResult::Continue
}

/// The segment in progress, or the last finished one between transmissions.
fn current_level(st: &State) -> u16 {
    if st.seg_n > 0 {
        (st.seg_sum / st.seg_n) as u16
    } else if st.has_reference {
        st.reference
    } else {
        st.level
    }
}

fn commit_freq(api: &Api, st: &mut State) {
    let typed = !st.input.is_empty();
    let hz = st.input.hz(0);
    st.input.clear();
    st.view = View::Meter;
    if !typed {
        return;
    }
    if (RX_MIN_HZ..=RX_MAX_HZ).contains(&hz) {
        st.hz = hz;
        st.notice = 0;
        reset_readings(st);
        st.full = true;
        tune(api, st);
    } else {
        st.notice = 2;
    }
}

fn commit_dist(st: &mut State) {
    let tenths = st.input.entered_value();
    st.input.clear();
    st.view = View::Meter;
    if tenths == 0 {
        st.notice = 2;
        return;
    }
    st.notice = 0;
    st.cal_tenths = tenths;
    st.cal_level = current_level(st);
    st.has_cal = true;
}

fn key(api: &Api, id: u8, kind: u8) -> AppResult {
    if kind != KIND_SINGLE {
        return AppResult::Continue;
    }
    let st = state();
    st.dirty = true;

    if st.view != View::Meter {
        let done = match st.input.key(id) {
            ENTRY_DONE => true,
            ENTRY_CANCEL => {
                st.view = View::Meter;
                false
            }
            // MENU with nothing typed: back, or "not a valid value".
            _ => id == KEY_MENU,
        };
        if done && st.view == View::InputFreq {
            commit_freq(api, st);
        } else if done {
            commit_dist(st);
        }
        return AppResult::Continue;
    }

    match id {
        KEY_EXIT => return AppResult::Exit,
        KEY_MENU => {
            if st.has_reading {
                st.notice = 0;
                st.input = FreqEntry::new(DIST_DIGITS as u8, DIST_DIGITS as u8);
                st.view = View::InputDist;
            } else {
                st.notice = 1;
            }
        }
        1 => {
            st.audio = !st.audio;
            if st.audio {
                tune(api, st);
            } else {
                mute(api);
            }
        }
        5 => {
            st.notice = 0;
            st.input = FreqEntry::new(FREQ_DIGITS as u8, 3);
            st.view = View::InputFreq;
        }
        0 => {
            st.has_cal = false;
            st.peak = st.level;
            st.has_reference = false;
            st.notice = 0;
        }
        _ => {}
    }
    AppResult::Continue
}

// distance

/// `10^(db/divisor)`, in thousandths; `divisor` is 20 or 40.
fn ratio_milli(db: u32, divisor: u32) -> u64 {
    // In steps of 20 dB after scaling, so one table covers both slopes.
    let scaled = db * 20 / divisor;
    let mut out = DB_TO_RATIO[(scaled % 20) as usize] as u64;
    for _ in 0..scaled / 20 {
        out = out.saturating_mul(10);
    }
    out
}

/// Tenths of a mile at `db_weaker` from the calibration point.
fn scale_tenths(tenths: u32, db_weaker: i32, divisor: u32) -> u64 {
    let r = ratio_milli(db_weaker.unsigned_abs(), divisor);
    let t = tenths as u64;
    if db_weaker >= 0 {
        t.saturating_mul(r) / 1000
    } else {
        t.saturating_mul(1000) / r
    }
}

/// `(low, high)` in tenths of a mile. Open ground loses 20 dB per tenfold
/// distance and cluttered ground about 40, so those bound the estimate.
fn distance_range(st: &State) -> (u64, u64) {
    let db_weaker = st.cal_level as i32 - current_level(st) as i32;
    let open = scale_tenths(st.cal_tenths, db_weaker, 20);
    let cluttered = scale_tenths(st.cal_tenths, db_weaker, 40);
    (open.min(cluttered), open.max(cluttered))
}

// ui

struct Buf {
    b: [u8; 34],
    n: usize,
}

impl Buf {
    fn new() -> Buf {
        Buf { b: [0; 34], n: 0 }
    }

    fn ch(&mut self, c: u8) {
        if self.n < self.b.len() {
            self.b[self.n] = c;
            self.n += 1;
        }
    }

    fn s(&mut self, text: &[u8]) {
        for &c in text {
            self.ch(c);
        }
    }

    fn u(&mut self, api: &Api, v: u32) {
        let mut tmp = [0u8; 12];
        let n = (api.fmt_u32)(v, tmp.as_mut_ptr()) as usize;
        self.s(&tmp[..n.min(tmp.len())]);
    }

    fn i(&mut self, api: &Api, v: i32) {
        if v < 0 {
            self.ch(b'-');
            self.u(api, (-v) as u32);
        } else {
            self.u(api, v as u32);
        }
    }

    fn tenths(&mut self, api: &Api, t: u64) {
        let t = t.min(DIST_MAX_TENTHS) as u32;
        self.u(api, t / 10);
        self.ch(b'.');
        self.u(api, t % 10);
    }

    fn freq(&mut self, api: &Api, hz: u32) {
        let mut tmp = [0u8; 16];
        let n = (api.fmt_freq)(hz, tmp.as_mut_ptr()) as usize;
        self.s(&tmp[..n.min(tmp.len())]);
    }

    fn as_slice(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

/// A whole-width line of text with its top in `row`, cleared to the right.
fn line(api: &Api, row: i16, s: &[u8], fg: u16, font: u8) {
    let rows = if font == grid::SMALL { 1 } else { 2 };
    grid::clear_rows(api, row, rows);
    grid::at(api, 0, row, s, fg, font);
}

fn raw_to_x(raw: u16) -> u16 {
    let v = (raw as u32).saturating_sub(BAR_RAW_MIN).min(BAR_RAW_SPAN);
    (v * (SCREEN_W as u32 - 2) / BAR_RAW_SPAN) as u16
}

/// The level bar, framed, in rows 4-5.
fn draw_bar(api: &Api, st: &State) {
    let (y, h) = (BAR_ROW * grid::RH + 1, 2 * grid::RH as u16 - 2);
    (api.fill_rect)(0, y, SCREEN_W, 1, GRID);
    (api.fill_rect)(0, y + h as i16 - 1, SCREEN_W, 1, GRID);
    (api.fill_rect)(0, y, 1, h, GRID);
    (api.fill_rect)(SCREEN_W as i16 - 1, y, 1, h, GRID);
    let inner = SCREEN_W - 2;
    let w = if st.has_reading { raw_to_x(st.level).min(inner) } else { 0 };
    let color = if st.present { BAR } else { GRAY };
    (api.fill_rect)(1, y + 1, w, h - 2, color);
    (api.fill_rect)(1 + w as i16, y + 1, inner - w, h - 2, BLACK);
    if st.has_reading {
        let p = raw_to_x(st.peak).min(inner - 1);
        (api.fill_rect)(1 + p as i16, y + 1, 1, h - 2, PEAK);
    }
}

fn draw_level(api: &Api, st: &State) {
    let mut b = Buf::new();
    if st.present {
        b.i(api, st.level as i32 - RSSI_DBM_BASE);
        b.s(b" DBM");
        line(api, LEVEL_ROW, b.as_slice(), WHITE, grid::BIG);
    } else {
        line(api, LEVEL_ROW, b"NO SIGNAL", GRAY, grid::BIG);
    }
}

fn draw_trend(api: &Api, st: &State) {
    let mut b = Buf::new();
    let mut color = WHITE;
    if st.level >= STRONG_RAW && st.present {
        b.s(b"TOO STRONG");
        color = YELLOW;
    } else if st.present && st.has_reference {
        let diff = current_level(st) as i32 - st.reference as i32;
        if diff >= TREND_DB {
            b.s(b"CLOSER +");
            b.u(api, diff as u32);
            color = GREEN;
        } else if diff <= -TREND_DB {
            b.s(b"FARTHER -");
            b.u(api, (-diff) as u32);
            color = RED;
        } else {
            b.s(b"SAME");
        }
    } else if st.present {
        b.s(b"MEASURING");
    } else if st.has_reading {
        b.s(b"LAST ");
        b.i(api, st.level as i32 - RSSI_DBM_BASE);
        b.s(b" DBM");
        color = GRAY;
    }
    line(api, TREND_ROW, b.as_slice(), color, grid::BIG);
}

fn draw_distance(api: &Api, st: &State) {
    let mut b = Buf::new();
    if st.has_cal && st.has_reading {
        let (low, high) = distance_range(st);
        if high == 0 {
            b.s(b"UNDER 0.1 MI");
        } else {
            b.s(b"ABOUT ");
            b.tenths(api, low);
            b.ch(b'-');
            b.tenths(api, high);
            b.s(b" MI");
        }
        line(api, DIST_ROW, b.as_slice(), YELLOW, grid::SMALL);
    } else if st.has_reading {
        line(api, DIST_ROW, b"MENU: SET DISTANCE", GRAY, grid::SMALL);
    } else {
        line(api, DIST_ROW, b"WAITING FOR SIGNAL", GRAY, grid::SMALL);
    }

    let mut p = Buf::new();
    if st.has_reading {
        p.s(b"PEAK ");
        p.i(api, st.peak as i32 - RSSI_DBM_BASE);
    }
    if !st.audio {
        if st.has_reading {
            p.s(b"  ");
        }
        p.s(b"MUTED");
    }
    line(api, PEAK_ROW, p.as_slice(), GRAY, grid::SMALL);
}

fn draw_input(api: &Api, st: &State) {
    let mut b = Buf::new();
    if st.view == View::InputFreq {
        grid::clear_rows(api, TREND_ROW, 2);
        let right = (api.entry_draw)(&st.input, 0, TREND_ROW * grid::RH, 2, 0, YELLOW, BLACK);
        grid::text(api, right + grid::CW, (TREND_ROW + 1) * grid::RH, b"MHZ", GRAY, BLACK, grid::SMALL);
        line(api, DIST_ROW, b"TYPE FREQUENCY, MHZ", GRAY, grid::SMALL);
    } else {
        // Typed digits fill from the right, with one decimal: 1 0 reads 1.0.
        b.tenths(api, st.input.entered_value() as u64);
        b.s(b" MI");
        line(api, TREND_ROW, b.as_slice(), YELLOW, grid::BIG);
        line(api, DIST_ROW, b"TYPE 1 0 FOR 1.0 MILE", GRAY, grid::SMALL);
    }
    grid::clear_rows(api, PEAK_ROW, 1);
    grid::hint(api, HINT_ROW, b"MENU OK  EXIT BACK");
}

fn draw(api: &Api) -> AppResult {
    let st = state();
    if !st.dirty && !st.full {
        return AppResult::Continue;
    }
    if st.full {
        (api.fill_rect)(0, 0, SCREEN_W, SCREEN_H, BLACK);
        st.meter.drawn = false;
        grid::title(api, b"FOX HUNT");
        let mut f = Buf::new();
        f.freq(api, st.hz);
        grid::title_note(api, f.as_slice(), WHITE, 12);
        st.full = false;
    }

    draw_level(api, st);
    draw_bar(api, st);
    // The main screen's meter, as on every screen.
    let (dbm, flags) = if st.present {
        (st.level as i16 - RSSI_DBM_BASE as i16, 0)
    } else if st.has_reading {
        (st.level as i16 - RSSI_DBM_BASE as i16, METER_LAST)
    } else {
        (METER_NO_SIGNAL, 0)
    };
    (api.draw_meter)(&mut st.meter, METER_TOP, dbm, flags | METER_RULE);
    if st.view != View::Meter {
        draw_input(api, st);
    } else {
        draw_trend(api, st);
        draw_distance(api, st);
        // A notice takes the peak line's place until the next key.
        match st.notice {
            1 => line(api, PEAK_ROW, b"NEEDS A SIGNAL FIRST", YELLOW, grid::SMALL),
            2 => line(api, PEAK_ROW, b"NOT A VALID VALUE", YELLOW, grid::SMALL),
            _ => {}
        }
        grid::hint(api, HINT_ROW, b"1 AUDIO 5 FREQ 0 RESET MENU CAL");
    }
    st.dirty = false;
    AppResult::Continue
}

// Read-only views for the PC simulator; not part of the radio build.
#[cfg(not(target_os = "none"))]
pub fn debug_force_redraw() {
    state().full = true;
}

#[cfg(not(target_os = "none"))]
pub fn debug_range() -> (u64, u64) {
    distance_range(state())
}

#[cfg(not(target_os = "none"))]
pub fn debug_trend() -> i32 {
    let st = state();
    current_level(st) as i32 - st.reference as i32
}

#[cfg(not(target_os = "none"))]
pub fn debug_present() -> bool {
    state().present
}

#[cfg(not(target_os = "none"))]
pub fn debug_level() -> u16 {
    state().level
}

#[cfg(not(target_os = "none"))]
pub fn debug_has_cal() -> bool {
    state().has_cal
}

#[cfg(not(target_os = "none"))]
pub fn debug_hz() -> u32 {
    state().hz
}

#[cfg(not(target_os = "none"))]
pub fn debug_notice() -> u8 {
    state().notice
}

#[cfg(not(target_os = "none"))]
pub fn debug_has_reference() -> bool {
    state().has_reference
}
