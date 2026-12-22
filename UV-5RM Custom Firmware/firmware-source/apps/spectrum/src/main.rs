#![no_std]
#![no_main]

use bf5rh_abi::{Api, AppEvent, AppResult, FreqEntry, MeterCache, ENTRY_CANCEL, ENTRY_DONE, ENTRY_IGNORED};

const KIND_SINGLE: u8 = 2;
const KIND_REPEAT: u8 = 4;
const KEY_ASTERISK: u8 = 10;
const KEY_POUND: u8 = 11;
const KEY_MENU: u8 = 12;
const KEY_EXIT: u8 = 13;
const KEY_UP: u8 = 14;
const KEY_DOWN: u8 = 15;
const KEY_SIDE1: u8 = 19;
const KEY_SIDE2: u8 = 20;

const F5: u8 = 0; // 5x8

/// The colour scheme, shared with the firmware and the other apps.
#[path = "../../../theme.rs"]
mod theme;

const BLACK: u16 = theme::BLACK;
const WHITE: u16 = theme::TEXT;
const GRAY: u16 = theme::DIM;
const GRID: u16 = theme::LINE;
const TRACE: u16 = theme::TEXT; // bright green
const PEAKLINE: u16 = theme::DIM; // dim yellow
const TRIGLINE: u16 = theme::RED; // red
const MARKER: u16 = theme::BRIGHT; // yellow
const CYAN: u16 = theme::TEXT;

const SCREEN_W: usize = 160;
// On the text grid (rows of 8): the span in row 0, the graph in rows 1-8
// (a pixel's gap above the waterfall), the waterfall in rows 9-12, and two
// status lines in rows 14 and 15.
const HEADER_Y: i16 = 0;
const GRAPH_TOP: i16 = 8;
const GRAPH_BOTTOM: i16 = 70;
const WF_TOP: i16 = 72;
const WF_H: usize = 32;
const LINE1_Y: i16 = 112;
const LINE2_Y: i16 = 120;

const WF_POOL: usize = 1024;

const WF_FLOOR_HEADROOM_DB: u16 = 6;

/// Waterfall levels: black for the noise, the grid colour, then the theme's
/// 13 signal meter colours, so the waterfall matches the meter in every theme.
const M: u16 = theme::METER_KEY;
const WF_PALETTE: [u16; 16] = [
    BLACK, BLACK, GRID, M, M + 1, M + 2, M + 3, M + 4, M + 5, M + 6, M + 7, M + 8, M + 9,
    M + 10, M + 11, M + 12,
];
/// Sweeps per waterfall row: each row shows the strongest of this many, so
/// the waterfall holds twice the history and keeps brief signals.
const WF_SWEEPS_PER_ROW: u8 = 2;
/// A bin whose step is a multiple of this holds several channels: it is
/// measured midway between them, and auto-listen picks the strongest with
/// the narrow filter.
const CHANNEL_HZ: u32 = 12_500;

const MAX_BINS: usize = 128;
const HIST: usize = 160;

const SCAN_STEPS_HZ: [u32; 15] = [
    10, 100, 500, 1_000, 2_500, 5_000, 6_250, 8_330, 10_000, 12_500, 15_000,
    20_000, 25_000, 50_000, 100_000,
];
const DEFAULT_SCAN_STEP_INDEX: u8 = 12; // 25 kHz: 64 bins cover 1.6 MHz

const STEPS_COUNT_TABLE: [u16; 4] = [128, 64, 32, 16];
const DEFAULT_STEPS_INDEX: u8 = 1; // 64 bins

const PAN_STEP_MIN_HZ: u32 = 100_000;
const PAN_STEP_MAX_HZ: u32 = 2_000_000;
const DEFAULT_PAN_STEP_HZ: u32 = 800_000;

const RSSI_CEILING_MIN: i16 = -120;
const RSSI_CEILING_MAX: i16 = -20;
const RSSI_CEILING_STEP: i16 = 4;
const DEFAULT_RSSI_CEILING: i16 = -60;

const DEFAULT_TRIGGER_MARGIN_DB: i16 = 16;
const FLOOR_PERCENT: u32 = 50;
const NOISE_TOP_PERCENT: u32 = 95;
const TRIGGER_MARGIN_MIN_DB: i16 = 2;
const TRIGGER_MARGIN_MAX_DB: i16 = 40;
const TRIGGER_MARGIN_STEP_DB: i16 = 2;
const INITIAL_FLOOR_DBM: i16 = -100;

const BLACKLIST_SENTINEL: u16 = u16::MAX;
const PEAK_HOLD_STEPS: u16 = 1024;
const LISTEN_HANG_100US: u32 = 3000;
const LISTEN_DROP_DB: u16 = 10;
const DEFAULT_AGC_RANK: i8 = 0;
const AGC_RANK_MAX: i8 = 7;
const LISTEN_REFRESH_100US: u32 = 90_000;

const RSSI_DBM_BASE: i32 = 170;
const DBM_FLOOR: i32 = -141;

const DEFAULT_DWELL_100US: u16 = 30;
const DWELL_MIN_100US: u16 = 2;
const DWELL_MAX_100US: u16 = 120;

const TICK_BUDGET_100US: u32 = 500;

const FREQ_INPUT_DIGITS: usize = 6;

struct State {
    window_start_hz: u32,
    scan_step_index: u8,
    steps_index: u8,
    pan_step_hz: u32,
    dwell_100us: u16,

    scan_pos: u16,
    rssi_bins: [u16; MAX_BINS],

    rssi_ceiling: i16,
    trigger_level: u16,
    release_level: u16,
    trigger_margin_db: i16,

    /// Readings per raw level, for the noise floor. Raw 159 is -11 dBm, above
    /// the graph's highest ceiling (-20 dBm), so stronger readings share the top.
    hist: [u8; HIST],
    sweep_samples: u16,
    sweep_max: u16,
    sweep_max_bin: u16,
    floor_raw: u16,
    noise_top_raw: u16,
    noise_max_raw: u16,
    parked_floor_raw: u16,
    agc_rank: i8,

    peak_bin: u16,
    peak_valid: bool,
    peak_rssi: u16,
    peak_age: u16,

    auto_listen: bool,
    listening: bool,
    listen_bin: u16,
    listen_hz: u32,
    listen_max_raw: u16,
    listen_above_100us: u32,
    listen_rssi: u16,
    listen_start_100us: u32,
    listen_inhibit: bool,

    entering_freq: bool,
    input: FreqEntry,
    meter: MeterCache,
    /// What the bottom block shows: 0 the two status lines, 1 the meter
    /// (listening), 2 the frequency being typed.
    bottom: u8,

    trace_y: [u8; SCREEN_W],
    peak_y: [u8; SCREEN_W],

    wf_head: u8,
    wf_fill: u8,
    /// Sweeps already in the newest waterfall row.
    wf_merged: u8,
    /// Waterfall rows to redraw, from the newest: all after a new row, one
    /// after a sweep folded into the newest, none when it hasn't changed.
    wf_redraw: u8,
    /// Columns with a programmed channel under them, one bit each.
    marks: [u8; SCREEN_W / 8],
    marks_dirty: bool,

    dirty: bool,
    status_dirty: bool,
    full_redraw: bool,
    sweep_start_100us: u32,
}

static mut STATE: State = State {
    window_start_hz: 0,
    scan_step_index: DEFAULT_SCAN_STEP_INDEX,
    steps_index: DEFAULT_STEPS_INDEX,
    pan_step_hz: DEFAULT_PAN_STEP_HZ,
    dwell_100us: DEFAULT_DWELL_100US,
    scan_pos: 0,
    rssi_bins: [0; MAX_BINS],
    rssi_ceiling: DEFAULT_RSSI_CEILING,
    trigger_level: 0,
    release_level: 0,
    trigger_margin_db: DEFAULT_TRIGGER_MARGIN_DB,
    hist: [0; HIST],
    sweep_samples: 0,
    sweep_max: 0,
    sweep_max_bin: 0,
    floor_raw: 0,
    noise_top_raw: 0,
    noise_max_raw: 0,
    parked_floor_raw: 0,
    agc_rank: DEFAULT_AGC_RANK,
    peak_bin: 0,
    peak_valid: false,
    peak_rssi: 0,
    peak_age: 0,
    auto_listen: false,
    listening: false,
    listen_bin: 0,
    listen_hz: 0,
    listen_max_raw: 0,
    listen_above_100us: 0,
    listen_rssi: 0,
    listen_start_100us: 0,
    listen_inhibit: false,
    entering_freq: false,
    input: FreqEntry::new(FREQ_INPUT_DIGITS as u8, 3),
    meter: MeterCache::new(),
    bottom: 0,
    trace_y: [GRAPH_BOTTOM as u8; SCREEN_W],
    peak_y: [GRAPH_BOTTOM as u8; SCREEN_W],
    wf_head: 0,
    wf_fill: 0,
    wf_merged: 0,
    wf_redraw: WF_H as u8,
    marks: [0; SCREEN_W / 8],
    marks_dirty: true,
    dirty: true,
    status_dirty: false,
    full_redraw: true,
    sweep_start_100us: 0,
};

static mut ROW: [u16; SCREEN_W] = [0; SCREEN_W];

static mut WF: [u8; WF_POOL] = [0; WF_POOL];

fn wf() -> &'static mut [u8; WF_POOL] {
    unsafe { &mut *core::ptr::addr_of_mut!(WF) }
}

static mut API_PTR: *const Api = core::ptr::null();

/// Fills `a` with `v`. Volatile writes keep the compiler from turning this
/// back into a call to the runtime's memset/memclr, which cost 390 bytes.
#[inline(never)]
fn fill<T: Copy>(a: &mut [T], v: T) {
    for e in a.iter_mut() {
        unsafe { core::ptr::write_volatile(e, v) };
    }
}

fn state() -> &'static mut State {
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}

fn rssi_to_dbm(raw: u16) -> i32 {
    raw as i32 - RSSI_DBM_BASE
}

fn dbm_to_rssi(dbm: i16) -> u16 {
    (dbm as i32 + RSSI_DBM_BASE).clamp(0, u16::MAX as i32) as u16
}

fn max_trigger_for(ceiling_dbm: i16) -> u16 {
    dbm_to_rssi(ceiling_dbm)
}

fn rssi_to_y(rssi: u16, ceiling_dbm: i16) -> i16 {
    let ceiling = (ceiling_dbm as i32).max(DBM_FLOOR + 1);
    let dbm = rssi_to_dbm(rssi).clamp(DBM_FLOOR, ceiling);
    let height = (GRAPH_BOTTOM - GRAPH_TOP) as i32;
    let span = ceiling - DBM_FLOOR;
    (GRAPH_BOTTOM as i32 - (dbm - DBM_FLOOR) * height / span) as i16
}

impl State {
    fn scan_step_hz(&self) -> u32 {
        SCAN_STEPS_HZ[self.scan_step_index as usize]
    }

    fn bins(&self) -> u16 {
        STEPS_COUNT_TABLE[self.steps_index as usize]
    }

    fn span_hz(&self) -> u32 {
        self.bins() as u32 * self.scan_step_hz()
    }

    fn freq_at(&self, pos: u16) -> u32 {
        self.window_start_hz + pos as u32 * self.scan_step_hz()
    }

    /// How many `CHANNEL_HZ` channels a bin holds.
    fn sub_channels(&self) -> u32 {
        let step = self.scan_step_hz();
        if step > CHANNEL_HZ && step % CHANNEL_HZ == 0 { step / CHANNEL_HZ } else { 1 }
    }

    /// Where bin `pos` is measured: midway between its channels, so with
    /// the wide filter each sits as near the centre as it can.
    fn probe_freq_at(&self, pos: u16) -> u32 {
        self.freq_at(pos) + (self.sub_channels() - 1) * CHANNEL_HZ / 2
    }

    fn centre_window(&mut self, centre_hz: u32) {
        let half = (self.bins() as u32 / 2) * self.scan_step_hz();
        self.window_start_hz = centre_hz.saturating_sub(half);
    }

    fn relaunch(&mut self) {
        fill(&mut self.rssi_bins, 0);
        self.scan_pos = 0;
        self.peak_valid = false;
        self.peak_rssi = 0;
        self.peak_age = 0;
        fill(&mut self.peak_y, GRAPH_BOTTOM as u8);
        self.noise_max_raw = 0;
        self.parked_floor_raw = 0;
        self.wf_head = 0;
        self.wf_fill = 0;
        self.wf_merged = 0;
        self.wf_redraw = WF_H as u8;
        self.marks_dirty = true;
        self.reset_histogram();
        self.dirty = true;
    }

    fn wf_stride(&self) -> usize {
        (self.bins() as usize) / 2
    }

    fn wf_rows(&self) -> usize {
        (WF_POOL / self.wf_stride()).min(WF_H).max(1)
    }

    fn wf_row_h(&self) -> i16 {
        (WF_H / self.wf_rows()) as i16
    }

    fn wf_push(&mut self) {
        let bins = self.bins() as usize;
        let rows = self.wf_rows();
        let stride = self.wf_stride();
        // A new row, or this sweep folded into the newest one (stronger wins).
        let merge = self.wf_merged > 0 && self.wf_merged < WF_SWEEPS_PER_ROW;
        if merge {
            self.wf_merged += 1;
            self.wf_redraw = self.wf_redraw.max(1);
        } else {
            self.wf_merged = 1;
            self.wf_redraw = WF_H as u8;
            self.wf_head = ((self.wf_head as usize + 1) % rows) as u8;
            if (self.wf_fill as usize) < rows {
                self.wf_fill += 1;
            }
        }
        let base = self.wf_head as usize * stride;
        let wf = wf();
        let lo = self.floor_raw.saturating_sub(WF_FLOOR_HEADROOM_DB);
        let hi = dbm_to_rssi(self.rssi_ceiling).max(lo + 1);
        let span = (hi - lo) as u32;
        for i in 0..bins {
            let v = self.bin_value(i);
            let idx = if v <= lo {
                0u8
            } else {
                (((v - lo) as u32 * 15 / span).min(15)) as u8
            };
            let b = &mut wf[base + i / 2];
            let old = if i & 1 == 0 { *b & 0x0F } else { *b >> 4 };
            let idx = if merge { idx.max(old) } else { idx };
            *b = if i & 1 == 0 {
                (*b & 0xF0) | idx
            } else {
                (*b & 0x0F) | (idx << 4)
            };
        }
    }

    fn reset_histogram(&mut self) {
        fill(&mut self.hist, 0);
        self.sweep_samples = 0;
        self.sweep_max = 0;
        self.sweep_max_bin = 0;
    }

    fn percentile(&self, pct: u32, fallback: u16) -> u16 {
        if self.sweep_samples == 0 {
            return fallback;
        }
        let target = (self.sweep_samples as u32 * pct / 100).max(1);
        let mut acc: u32 = 0;
        for (v, &count) in self.hist.iter().enumerate() {
            acc += count as u32;
            if acc >= target {
                return v as u16;
            }
        }
        fallback
    }

    fn latch_ref(&self) -> u16 {
        self.noise_top_raw.max(self.noise_max_raw)
    }

    fn apply_trigger(&mut self) {
        let cap = max_trigger_for(self.rssi_ceiling) as i32;
        let margin = self.trigger_margin_db as i32;
        let latch = self.latch_ref() as i32 + margin;
        self.trigger_level = latch.clamp(0, cap) as u16;
        let floor = self.floor_raw.max(self.parked_floor_raw);
        let release = floor as i32 + margin / 2;
        self.release_level = release.clamp(0, cap) as u16;
    }

    fn bin_value(&self, i: usize) -> u16 {
        let v = self.rssi_bins[i];
        if v == BLACKLIST_SENTINEL {
            0
        } else {
            v
        }
    }

    fn column_value(&self, x: usize) -> u16 {
        let bins = self.bins() as usize;
        if bins <= 1 {
            return self.bin_value(0);
        }
        let num = x * (bins - 1) * 256 / (SCREEN_W - 1);
        let i = num >> 8;
        let f = (num & 0xFF) as u32;
        let a = self.bin_value(i.min(bins - 1)) as u32;
        let b = self.bin_value((i + 1).min(bins - 1)) as u32;
        ((a * (256 - f) + b * f) >> 8) as u16
    }
}

#[no_mangle]
pub extern "C" fn app_entry(api: &Api, ev: AppEvent) -> AppResult {
    unsafe {
        API_PTR = api as *const Api;
    }
    match ev {
        AppEvent::Enter => enter(api),
        AppEvent::Key { id, kind } => key(api, id, kind),
        AppEvent::Tick { dt_100us } => tick(api, dt_100us),
        AppEvent::Draw => draw(api),
        AppEvent::Leave => leave(api),
    }
}

fn enter(api: &Api) -> AppResult {
    let st = state();
    let centre = (api.get_master_freq)();

    st.scan_step_index = DEFAULT_SCAN_STEP_INDEX;
    st.steps_index = DEFAULT_STEPS_INDEX;
    st.pan_step_hz = DEFAULT_PAN_STEP_HZ;
    st.dwell_100us = DEFAULT_DWELL_100US;
    st.rssi_ceiling = DEFAULT_RSSI_CEILING;
    st.trigger_margin_db = DEFAULT_TRIGGER_MARGIN_DB;
    st.floor_raw = dbm_to_rssi(INITIAL_FLOOR_DBM);
    st.noise_top_raw = st.floor_raw;
    st.noise_max_raw = st.floor_raw;
    st.apply_trigger();
    st.auto_listen = false;
    st.listening = false;
    st.listen_inhibit = false;
    st.entering_freq = false;
    st.input.clear();
    fill(&mut st.trace_y, GRAPH_BOTTOM as u8);
    st.centre_window(centre);
    st.relaunch();
    st.full_redraw = true;
    st.sweep_start_100us = (api.uptime_100us)();

    (api.set_modulation)(0); // FM
    (api.set_bandwidth)(true);
    (api.enter_rx)();
    (api.set_holds_rx)(false);
    (api.set_af_out)(false);
    (api.set_agc_fix)(st.agc_rank);
    (api.set_backlight_hold)(true);
    AppResult::Continue
}

fn leave(api: &Api) -> AppResult {
    (api.set_af_out)(false);
    (api.set_agc_fix)(-1);
    (api.set_backlight_hold)(false);
    AppResult::Continue
}

fn dwell(api: &Api, units: u16) {
    let t0 = (api.uptime_100us)();
    while (api.uptime_100us)().wrapping_sub(t0) < units as u32 {}
}

fn tick(api: &Api, _dt_100us: u32) -> AppResult {
    let st = state();
    if st.entering_freq {
        return AppResult::Continue;
    }
    if st.listening {
        poll_listen(api, st);
        return AppResult::Continue;
    }
    if st.marks_dirty {
        find_marks(api, st);
        st.dirty = true;
    }

    let t0 = (api.uptime_100us)();
    let mut swept = false;
    loop {
        step_scan(api, st);
        if st.scan_pos == 0 {
            swept = true;
            break;
        }
        if (api.uptime_100us)().wrapping_sub(t0) >= TICK_BUDGET_100US {
            break;
        }
    }

    let now = (api.uptime_100us)();
    if swept {
        st.sweep_start_100us = now;
        st.floor_raw = st.percentile(FLOOR_PERCENT, st.floor_raw);
        st.noise_top_raw = st.percentile(NOISE_TOP_PERCENT, st.noise_top_raw);
        st.apply_trigger();
        st.wf_push();
        st.dirty = true;

        let over = st.sweep_max >= st.trigger_level;
        let latch = st.auto_listen && !st.listen_inhibit && over;
        st.listen_inhibit = false;
        if over {
        } else {
            st.noise_max_raw =
                st.sweep_max.max(st.noise_max_raw.saturating_sub(1));
        }
        if latch {
            let bin = st.sweep_max_bin;
            let (freq, wide) = pick_channel(api, st, bin);
            start_listening(api, st, bin, freq, wide);
        }
        st.reset_histogram();
    }
    AppResult::Continue
}

/// The channel to listen on in bin `bin`, and whether to use the wide
/// filter: a bin of several channels is measured channel by channel with
/// the narrow filter, and the strongest wins.
fn pick_channel(api: &Api, st: &State, bin: u16) -> (u32, bool) {
    let n = st.sub_channels();
    if n == 1 {
        return (st.freq_at(bin), true);
    }
    let mut best = (st.freq_at(bin), 0u16);
    for k in 0..n {
        let freq = st.freq_at(bin) + k * CHANNEL_HZ;
        (api.retune_rx)(freq, false);
        dwell(api, st.dwell_100us);
        let rssi = (api.read_rssi)();
        if k == 0 || rssi > best.1 {
            best = (freq, rssi);
        }
    }
    (best.0, false)
}

/// Marks the columns that have a programmed channel under them.
fn find_marks(api: &Api, st: &mut State) {
    fill(&mut st.marks, 0);
    let lo = st.window_start_hz;
    // Bin b's column is b * (W - 1) / (bins - 1); a channel inside a bin is
    // placed between columns by how far into the window it is.
    let width = (st.bins() as u32 - 1).max(1) * st.scan_step_hz();
    let span = st.span_hz();
    // Filled by every successful read; left uninitialised so making it
    // isn't a call to the runtime's memclr.
    let mut raw = [core::mem::MaybeUninit::<u8>::uninit(); 32];
    for num in 0..1000u16 {
        if !(api.chan_read)(num, raw.as_mut_ptr() as *mut u8, 32) {
            continue;
        }
        let ch = unsafe { &*(raw.as_ptr() as *const [u8; 32]) };
        let bcd = |b: u8| ((b >> 4) * 10 + (b & 0x0F)) as u32;
        let hz = (bcd(ch[3]) * 1_000_000 + bcd(ch[2]) * 10_000 + bcd(ch[1]) * 100 + bcd(ch[0])) * 10;
        if hz < lo || hz - lo >= span {
            continue;
        }
        // Under 12.8 MHz times 159: fits in 32 bits.
        let x = (((hz - lo) * (SCREEN_W as u32 - 1) / width) as usize).min(SCREEN_W - 1);
        st.marks[x / 8] |= 1 << (x % 8);
    }
    st.marks_dirty = false;
}

fn step_scan(api: &Api, st: &mut State) {
    let pos = st.scan_pos;
    let freq = st.probe_freq_at(pos);

    if st.rssi_bins[pos as usize] != BLACKLIST_SENTINEL {
        (api.retune_rx)(freq, true);
        dwell(api, st.dwell_100us);
        let rssi = (api.read_rssi)();
        st.rssi_bins[pos as usize] = rssi;
        let bucket = (rssi as usize).min(HIST - 1);
        st.hist[bucket] = st.hist[bucket].saturating_add(1);
        st.sweep_samples = st.sweep_samples.saturating_add(1);
        if st.sweep_samples == 1 || rssi > st.sweep_max {
            st.sweep_max = rssi;
            st.sweep_max_bin = pos;
        }

        if !st.peak_valid
            || rssi > st.peak_rssi
            || st.peak_age >= PEAK_HOLD_STEPS
        {
            st.peak_valid = true;
            st.peak_bin = pos;
            st.peak_rssi = rssi;
            st.peak_age = 0;
        } else {
            st.peak_age = st.peak_age.saturating_add(1);
        }
    }

    st.scan_pos += 1;
    if st.scan_pos >= st.bins() {
        st.scan_pos = 0;
    }
}

fn start_listening(api: &Api, st: &mut State, bin: u16, freq: u32, wide: bool) {
    let now = (api.uptime_100us)();
    st.listening = true;
    st.listen_bin = bin;
    st.listen_hz = freq;
    st.listen_max_raw = 0;
    st.listen_above_100us = now;
    st.listen_start_100us = now;
    st.status_dirty = true;
    (api.retune_rx)(freq, wide);
    (api.set_af_out)(true);
}

fn stop_listening(api: &Api, st: &mut State) {
    st.listening = false;
    let held = (api.uptime_100us)().wrapping_sub(st.listen_start_100us);
    st.sweep_start_100us = st.sweep_start_100us.wrapping_add(held);
    st.status_dirty = true;
    (api.set_af_out)(false);
}

fn poll_listen(api: &Api, st: &mut State) {
    let now = (api.uptime_100us)();
    let pos = st.listen_bin as usize;
    let rssi = (api.read_rssi)();
    st.listen_rssi = rssi;
    st.status_dirty = true;
    if st.rssi_bins[pos] != BLACKLIST_SENTINEL {
        st.rssi_bins[pos] = rssi;
    }

    if now.wrapping_sub(st.listen_start_100us) >= LISTEN_REFRESH_100US {
        st.listen_inhibit = true;
        stop_listening(api, st);
        return;
    }

    st.listen_max_raw = st.listen_max_raw.max(rssi);
    let above_floor = rssi >= st.release_level;
    let near_peak = rssi + LISTEN_DROP_DB >= st.listen_max_raw;
    if above_floor && near_peak {
        st.listen_above_100us = now;
    } else if now.wrapping_sub(st.listen_above_100us) >= LISTEN_HANG_100US {
        st.parked_floor_raw = rssi;
        st.apply_trigger();
        stop_listening(api, st);
    }
}

fn key(api: &Api, id: u8, kind: u8) -> AppResult {
    let st = state();

    if st.entering_freq {
        return freq_input_key(api, st, id, kind);
    }
    if kind == KIND_SINGLE && id == KEY_EXIT {
        return AppResult::Exit;
    }
    if st.listening && kind == KIND_SINGLE {
        st.listen_inhibit = true;
        stop_listening(api, st);
    }
    if kind != KIND_SINGLE && kind != KIND_REPEAT {
        return AppResult::Continue;
    }
    let repeatable = matches!(id, KEY_UP | KEY_DOWN);
    if kind == KIND_REPEAT && !repeatable {
        return AppResult::Continue;
    }

    match id {
        KEY_UP => pan(st, true),
        KEY_DOWN => pan(st, false),
        1 => change_scan_step(st, true),
        7 => change_scan_step(st, false),
        2 => change_pan_step(st, true),
        8 => change_pan_step(st, false),
        3 => change_ceiling(st, true),
        9 => change_ceiling(st, false),
        KEY_ASTERISK => change_trigger(st, true),
        KEY_POUND => change_trigger(st, false),
        4 => {
            st.steps_index =
                (st.steps_index + 1) % STEPS_COUNT_TABLE.len() as u8;
            st.relaunch();
        }
        5 => {
            st.entering_freq = true;
            st.input.clear();
            st.dirty = true;
        }
        0 => change_dwell(st, true),
        6 => change_dwell(st, false),
        KEY_MENU => {
            st.auto_listen = !st.auto_listen;
            if st.auto_listen {
                st.listen_inhibit = false;
            }
            if !st.auto_listen && st.listening {
                stop_listening(api, st);
            }
            st.dirty = true;
        }
        KEY_SIDE1 => blacklist_peak(st),
        KEY_SIDE2 => {
            st.agc_rank = if st.agc_rank < 0 {
                0
            } else if st.agc_rank >= AGC_RANK_MAX {
                -1
            } else {
                st.agc_rank + 1
            };
            (api.set_agc_fix)(st.agc_rank);
            st.relaunch();
        }
        _ => return AppResult::Continue,
    }
    AppResult::Continue
}

fn pan(st: &mut State, up: bool) {
    let step = st.pan_step_hz;
    st.window_start_hz = if up {
        st.window_start_hz.saturating_add(step)
    } else {
        st.window_start_hz.saturating_sub(step)
    };
    st.relaunch();
}

fn change_scan_step(st: &mut State, up: bool) {
    let len = SCAN_STEPS_HZ.len() as u8;
    st.scan_step_index = if up {
        (st.scan_step_index + 1) % len
    } else {
        (st.scan_step_index + len - 1) % len
    };
    st.relaunch();
}

fn change_pan_step(st: &mut State, up: bool) {
    st.pan_step_hz = if up {
        (st.pan_step_hz * 2).min(PAN_STEP_MAX_HZ)
    } else {
        (st.pan_step_hz / 2).max(PAN_STEP_MIN_HZ)
    };
    st.dirty = true;
}

fn change_ceiling(st: &mut State, up: bool) {
    st.rssi_ceiling = if up {
        (st.rssi_ceiling + RSSI_CEILING_STEP).min(RSSI_CEILING_MAX)
    } else {
        (st.rssi_ceiling - RSSI_CEILING_STEP).max(RSSI_CEILING_MIN)
    };
    st.apply_trigger();
    fill(&mut st.peak_y, GRAPH_BOTTOM as u8);
    st.dirty = true;
}

fn change_trigger(st: &mut State, up: bool) {
    st.trigger_margin_db = if up {
        (st.trigger_margin_db + TRIGGER_MARGIN_STEP_DB)
            .min(TRIGGER_MARGIN_MAX_DB)
    } else {
        (st.trigger_margin_db - TRIGGER_MARGIN_STEP_DB)
            .max(TRIGGER_MARGIN_MIN_DB)
    };
    st.apply_trigger();
    st.dirty = true;
}

fn change_dwell(st: &mut State, up: bool) {
    st.dwell_100us = if up {
        (st.dwell_100us + 2).min(DWELL_MAX_100US)
    } else {
        st.dwell_100us.saturating_sub(2).max(DWELL_MIN_100US)
    };
    st.dirty = true;
}

fn blacklist_peak(st: &mut State) {
    if st.peak_valid {
        st.rssi_bins[st.peak_bin as usize] = BLACKLIST_SENTINEL;
        st.peak_valid = false;
        st.peak_rssi = 0;
        st.dirty = true;
    }
}

fn freq_input_key(api: &Api, st: &mut State, id: u8, kind: u8) -> AppResult {
    if kind != KIND_SINGLE {
        return AppResult::Continue;
    }
    match st.input.key(id) {
        ENTRY_DONE => commit_freq(api, st),
        ENTRY_CANCEL => {
            st.entering_freq = false;
            st.dirty = true;
        }
        ENTRY_IGNORED if id == KEY_MENU => commit_freq(api, st),
        ENTRY_IGNORED => {}
        _ => st.dirty = true,
    }
    AppResult::Continue
}

fn commit_freq(api: &Api, st: &mut State) {
    if !st.input.is_empty() {
        st.centre_window(st.input.hz(0));
    }
    st.input.clear();
    st.entering_freq = false;
    st.relaunch();
    st.full_redraw = true;
    st.sweep_start_100us = (api.uptime_100us)();
}

/// A line of text: 32 characters is the screen's width in the 5x8 font.
/// Left uninitialised (only the `n` bytes written are ever read), so making
/// one costs nothing rather than a call to the runtime's memclr.
struct Buf {
    b: [core::mem::MaybeUninit<u8>; 32],
    n: usize,
}

impl Buf {
    fn new() -> Buf {
        Buf { b: [core::mem::MaybeUninit::uninit(); 32], n: 0 }
    }

    fn ch(&mut self, c: u8) {
        if self.n < self.b.len() {
            self.b[self.n] = core::mem::MaybeUninit::new(c);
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

    fn freq(&mut self, api: &Api, hz: u32) {
        let mut tmp = [0u8; 16];
        let n = (api.fmt_freq)(hz, tmp.as_mut_ptr()) as usize;
        self.s(&tmp[..n.min(tmp.len())]);
    }

    fn as_slice(&self) -> &[u8] {
        // The first `n` bytes have all been written by `ch`.
        unsafe { core::slice::from_raw_parts(self.b.as_ptr() as *const u8, self.n) }
    }
}

fn text(api: &Api, x: i16, y: i16, buf: &Buf, fg: u16) {
    let s = buf.as_slice();
    (api.draw_text)(x, y, s.as_ptr(), s.len() as u16, fg, BLACK, F5);
}

fn text_line(api: &Api, y: i16, buf: &Buf, fg: u16) {
    (api.fill_rect)(0, y, SCREEN_W as u16, 8, BLACK);
    text(api, 0, y, buf, fg);
}

/// Under the trace: the theme's meter colours, rising with height.
fn fill_color(y: i16) -> u16 {
    let h = (GRAPH_BOTTOM - GRAPH_TOP) as i32;
    let t = (GRAPH_BOTTOM - y) as i32; // 0 at the bottom, h at the top
    M + (t * 12 / h) as u16
}

fn recompute_trace(st: &mut State) {
    for x in 0..SCREEN_W {
        let y = rssi_to_y(st.column_value(x), st.rssi_ceiling);
        st.trace_y[x] = y as u8;
        if y <= st.peak_y[x] as i16 {
            st.peak_y[x] = y as u8;
        } else if st.peak_y[x] < GRAPH_BOTTOM as u8 {
            st.peak_y[x] += 1;
        }
    }
}

fn render_graph(api: &Api, st: &State) {
    let row = unsafe { &mut *core::ptr::addr_of_mut!(ROW) };
    let trig_y = rssi_to_y(st.trigger_level, st.rssi_ceiling);
    let marker_x = if st.peak_valid {
        bin_to_column(st, st.peak_bin) as i32
    } else {
        -1
    };

    // One row past the graph: its rule, where the channel ticks also go.
    for y in GRAPH_TOP..=GRAPH_BOTTOM + 1 {
        let fill = fill_color(y);
        let grid_row = (y - GRAPH_TOP) % 22 == 0 || y == GRAPH_BOTTOM;
        for x in 0..SCREEN_W {
            let ty = st.trace_y[x] as i16;
            row[x] = if y >= GRAPH_BOTTOM - 1 && st.marks[x / 8] & (1 << (x % 8)) != 0 {
                // A tick for each programmed channel in the window.
                MARKER
            } else if y > GRAPH_BOTTOM {
                GRID
            } else if y == ty {
                TRACE
            } else if y > ty {
                fill
            } else if y == st.peak_y[x] as i16 {
                PEAKLINE
            } else if y == trig_y {
                if x % 4 < 2 {
                    TRIGLINE
                } else {
                    BLACK
                }
            } else if x as i32 == marker_x {
                MARKER
            } else if grid_row || x % 32 == 0 {
                GRID
            } else {
                BLACK
            };
        }
        (api.blit)(0, y, SCREEN_W as u16, 1, row.as_ptr());
    }
}

fn render_waterfall(api: &Api, st: &State) {
    let row = unsafe { &mut *core::ptr::addr_of_mut!(ROW) };
    let wf = wf();
    let rows = st.wf_rows();
    let rh = st.wf_row_h();
    let stride = st.wf_stride();
    let bins = st.bins() as usize;
    let mut y = WF_TOP;

    for i in 0..rows.min(st.wf_redraw as usize) {
        if i < st.wf_fill as usize {
            let r = (st.wf_head as usize + rows - i) % rows;
            let base = r * stride;
            for x in 0..SCREEN_W {
                let b = if bins <= 1 {
                    0
                } else {
                    x * (bins - 1) / (SCREEN_W - 1)
                };
                let byte = wf[base + b / 2];
                let idx = if b & 1 == 0 { byte & 0x0F } else { byte >> 4 };
                row[x] = WF_PALETTE[idx as usize];
            }
        } else {
            fill(row, BLACK);
        }
        for _ in 0..rh {
            (api.blit)(0, y, SCREEN_W as u16, 1, row.as_ptr());
            y += 1;
        }
    }
}

fn bin_to_column(st: &State, bin: u16) -> usize {
    let bins = st.bins() as usize;
    if bins <= 1 {
        return 0;
    }
    (bin as usize * (SCREEN_W - 1) / (bins - 1)).min(SCREEN_W - 1)
}

fn draw(api: &Api) -> AppResult {
    let st = state();
    if !st.dirty && !st.full_redraw {
        if st.status_dirty {
            draw_status(api, st);
            st.status_dirty = false;
        }
        return AppResult::Continue;
    }

    if st.full_redraw {
        (api.fill_rect)(0, 0, SCREEN_W as u16, 128, BLACK);
        st.full_redraw = false;
        st.wf_redraw = WF_H as u8;
        st.bottom = 0;
    }

    recompute_trace(st);
    render_graph(api, st);
    render_waterfall(api, st);
    st.wf_redraw = 0;
    draw_header(api, st);
    draw_status(api, st);

    st.dirty = false;
    st.status_dirty = false;
    AppResult::Continue
}

fn draw_header(api: &Api, st: &State) {
    (api.fill_rect)(0, HEADER_Y, SCREEN_W as u16, 8, BLACK);

    let mut left = Buf::new();
    left.freq(api, st.window_start_hz);
    text(api, 0, HEADER_Y, &left, WHITE);

    let mut right = Buf::new();
    right.freq(api, st.window_start_hz + st.span_hz());
    let w = right.as_slice().len() as i16 * 5;
    text(api, SCREEN_W as i16 - w, HEADER_Y, &right, WHITE);
}

/// The bottom block under the waterfall: two status lines, or the meter
/// with one line, or the frequency being typed.
const BOTTOM_Y: i16 = WF_TOP + WF_H as i16;

fn draw_status(api: &Api, st: &mut State) {
    let mode = if st.entering_freq { 2 } else if st.listening { 1 } else { 0 };
    let fresh = mode != st.bottom;
    if fresh {
        (api.fill_rect)(0, BOTTOM_Y, SCREEN_W as u16, 128 - BOTTOM_Y as u16, BLACK);
        st.bottom = mode;
        st.meter.drawn = false;
    }
    let mut line1 = Buf::new();
    if st.entering_freq {
        (api.fill_rect)(0, LINE1_Y, SCREEN_W as u16, 128 - LINE1_Y as u16, BLACK);
        // "FREQ", the typed frequency in 10x16 digits, "MHZ".
        (api.draw_text)(0, LINE2_Y, b"FREQ".as_ptr(), 4, MARKER, BLACK, F5);
        let right = (api.entry_draw)(&st.input, 25, LINE1_Y, 2, 0, MARKER, BLACK);
        (api.draw_text)(right + 5, LINE2_Y, b"MHZ".as_ptr(), 3, GRAY, BLACK, F5);
        return;
    } else if st.listening {
        // The main screen's meter, and the frequency below it.
        let dbm = rssi_to_dbm(st.listen_rssi) as i16;
        (api.draw_meter)(&mut st.meter, BOTTOM_Y, dbm, 0);
        // Once per listen: the meter redraws only what changes.
        if fresh {
            line1.s(b"RX ");
            line1.freq(api, st.listen_hz);
            text_line(api, LINE2_Y, &line1, TRACE);
        }
        return;
    } else if st.peak_valid {
        line1.s(b"P ");
        line1.freq(api, st.freq_at(st.peak_bin));
        line1.ch(b' ');
        line1.i(api, rssi_to_dbm(st.peak_rssi));
        line1.s(b"dBm");
        text_line(api, LINE1_Y, &line1, CYAN);
    } else {
        line1.s(b"PAN ");
        line1.u(api, st.pan_step_hz / 1000);
        line1.ch(b'k');
        text_line(api, LINE1_Y, &line1, GRAY);
    }

    let mut line2 = Buf::new();
    line2.s(b"ST");
    let step = st.scan_step_hz();
    if step >= 1000 {
        line2.u(api, step / 1000);
        line2.ch(b'k');
    } else {
        line2.u(api, step);
    }
    line2.s(b" B");
    line2.u(api, st.bins() as u32);
    line2.s(b" D");
    line2.u(api, st.dwell_100us as u32 / 10);
    line2.ch(b'.');
    line2.u(api, st.dwell_100us as u32 % 10);
    line2.s(b" T+");
    line2.u(api, st.trigger_margin_db as u32);
    line2.s(b" C");
    line2.i(api, st.rssi_ceiling as i32);
    line2.s(b" G");
    if st.agc_rank < 0 {
        line2.ch(b'A');
    } else {
        line2.u(api, st.agc_rank as u32);
    }
    if st.auto_listen {
        line2.s(b" A");
    }
    if st.listen_inhibit {
        line2.ch(b'!');
    }
    text_line(api, LINE2_Y, &line2, GRAY);
}

/// Small memory routines in place of the library's large ones.
#[path = "../../../tinymem.rs"]
mod tinymem;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        let ptr = API_PTR;
        if !ptr.is_null() {
            ((*ptr).app_fault)(0);
        }
    }
    loop {}
}
