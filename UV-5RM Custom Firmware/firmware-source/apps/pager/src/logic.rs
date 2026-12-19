//! PAGER: receives POCSAG pager messages with the RF chip's FSK modem.
//!
//! Tunes to the main screen's selected frequency. The chip's sync detector
//! watches for POCSAG's frame sync codeword; after it, the app reads the
//! batch's 16 codewords from the chip's FIFO, checks and corrects each one
//! (BCH(31,21) plus parity, up to two bit errors), and builds pages: the
//! pager address, then numeric or alphanumeric text. A message that runs on
//! is followed batch to batch for as long as a sync codeword follows each.
//!
//! Settings are found automatically: AUTO tries each baud rate and sync
//! register layout in turn (eight layouts: byte order, bit order, polarity),
//! one per transmission (or 30 s of a carrier that stays up). A setting
//! that decodes, or the saved one, is held: on a busy channel carrying
//! other modes, POCSAG pages are sporadic, so quiet stretches say nothing
//! about the setting. Only 10 minutes without a decode starts a new search. The layout's byte and bit order
//! belong to the chip, so once one is found it's saved in flash and later
//! searches only try the two polarities at each baud rate. Key 2 also steps
//! through the layouts by hand. The codewords themselves are tried in each byte and bit
//! order, and the one that checks out wins. Polarity can't be found that way
//! (the inverse of a valid codeword is valid too), so it follows the sync
//! setting the chip triggered on.
//!
//! Receiving a signal is legal, but in the US the content of display pages is
//! private under the ECPA; tone-only pages are exempt. Keep what you see to
//! yourself.

use bf5rh_abi::{Api, AppEvent, AppResult, MeterCache};

#[cfg(target_os = "none")]
mod bus {
    use core::ptr::{read_volatile, write_volatile};

    const A: usize = 0x4800_0000;
    const C: usize = 0x4800_0800;
    const CFGR: usize = 0x00;
    const PULL: usize = 0x0C;
    const IDT: usize = 0x10;
    const SCR: usize = 0x18;
    const CLR: usize = 0x28;
    const LE: u32 = 1 << 13; // PC13
    const SCK: u32 = 1 << 2; // PA2
    const SDA: u32 = 1 << 3; // PA3
    const SDA_FIELD: u32 = 3 << 6;

    fn set(port: usize, bit: u32, high: bool) {
        let reg = port + if high { SCR } else { CLR };
        unsafe { write_volatile(reg as *mut u32, bit) };
    }

    /// At least the driver's 1 us at 120 MHz.
    fn pause() {
        for _ in 0..40 {
            unsafe { core::arch::asm!("nop") };
        }
    }

    fn bits(byte: u8) {
        let mut mask = 0x80u8;
        while mask != 0 {
            set(A, SCK, false);
            set(A, SDA, byte & mask != 0);
            pause();
            set(A, SCK, true);
            pause();
            mask >>= 1;
        }
    }

    fn sda_output(output: bool) {
        unsafe {
            let cfg = read_volatile((A + CFGR) as *const u32) & !SDA_FIELD;
            write_volatile((A + CFGR) as *mut u32, cfg | if output { 1 << 6 } else { 0 });
            let pull = read_volatile((A + PULL) as *const u32) & !SDA_FIELD;
            write_volatile((A + PULL) as *mut u32, pull | if output { 0 } else { 1 << 6 });
        }
    }

    pub fn write(addr: u8, value: u16) {
        set(C, LE, false);
        pause();
        bits(addr & 0x7F);
        bits((value >> 8) as u8);
        bits(value as u8);
        set(C, LE, true);
        pause();
        set(A, SCK, false);
    }

    pub fn read(addr: u8) -> u16 {
        set(C, LE, false);
        pause();
        bits(addr | 0x80);
        set(A, SCK, false);
        pause();
        sda_output(false);
        pause();
        let mut data = 0u16;
        for _ in 0..16 {
            data <<= 1;
            set(A, SCK, true);
            if unsafe { read_volatile((A + IDT) as *const u32) } & SDA != 0 {
                data |= 1;
            }
            pause();
            set(A, SCK, false);
            pause();
        }
        sda_output(true);
        set(C, LE, true);
        pause();
        set(A, SDA, false);
        set(A, SCK, false);
        data
    }
}

#[cfg(not(target_os = "none"))]
mod bus {
    pub fn write(addr: u8, value: u16) {
        let _ = (addr, value);
    }
    pub fn read(addr: u8) -> u16 {
        let _ = addr;
        0
    }
}


const KIND_SINGLE: u8 = 2;
const KIND_REPEAT: u8 = 4;
const KEY_MENU: u8 = 12;
const KEY_EXIT: u8 = 13;
const KEY_POUND: u8 = 11;
const KEY_UP: u8 = 14;
const KEY_DOWN: u8 = 15;

#[path = "../../../theme.rs"]
mod theme;
#[path = "../../../rx_meter.rs"]
mod rx_meter;

const BLACK: u16 = theme::BLACK;
const TEXT: u16 = theme::TEXT;
const BRIGHT: u16 = theme::BRIGHT;
const DIM: u16 = theme::DIM;
const LINE: u16 = theme::LINE;
const ALERT: u16 = theme::ALERT;
const TITLE_BG: u16 = theme::TITLE_BG;
const TITLE_FG: u16 = theme::TITLE_TEXT;
const SELECT_BG: u16 = theme::SELECT_BG;
const SELECT_TEXT: u16 = theme::SELECT_TEXT;

const F5: u8 = 0; // 5x8
const F6: u8 = 1; // 6x10
const SCREEN_W: i16 = 160;
const SCREEN_H: i16 = 128;
const MARGIN: i16 = rx_meter::MARGIN as i16;

// Title row: PAGER on the left, MON in the middle, baud, sync and AUTO on
// the right. Under it the frequency, with the counters to its right.
const TITLE_H: i16 = 14;
const MON_X: i16 = 54;
const INFO_Y: i16 = 18;
const LIST_Y: i16 = 29;
const ROW_H: i16 = 9;
const LIST_ROWS: usize = 7;
/// Counters show up to this; key 5 resets them.
const COUNT_CAP: u16 = 999;
const HINT_Y: i16 = 95;
const LIST_COLS: usize = 30;
const VIEW_COLS: usize = 26;

// Chip registers, as TEXT uses them.
const R_INT: u8 = 0x02;
const R_STATUS: u8 = 0x0C;
const R_FILTER: u8 = 0x2B;
const R_IRQ_EN: u8 = 0x3F;
const R_FSK: u8 = 0x58;
const R_CTRL: u8 = 0x59;
const R_SYNC1: u8 = 0x5A;
const R_SYNC2: u8 = 0x5B;
const R_CRC: u8 = 0x5C;
const R_SIZE: u8 = 0x5D;
const R_THRESH: u8 = 0x5E;
const R_FIFO: u8 = 0x5F;
const R_GAIN: u8 = 0x70;
const R_BAUD: u8 = 0x72;

const IRQ_RX_DONE: u16 = 1 << 13;
const IRQ_WORD: u16 = 1 << 12;
const IRQ_SYNC: u16 = 1 << 1;
const CTRL_CLEAR: u16 = (1 << 15) | (1 << 14);
const CTRL_RX_ON: u16 = 1 << 12;
const CTRL_RX: u16 = 1 << 3; // 4-byte sync
const SAVED_REGS: [u8; 10] = [
    R_FSK, R_CTRL, R_SYNC1, R_SYNC2, R_CRC, R_SIZE, R_THRESH, R_GAIN, R_BAUD, R_FILTER,
];
/// Direct FM, as TEXT found works on this chip.
const FSK: u16 = 0x0301;
const RX_FILTER_DATA: u16 = 0x0300;
/// Register 0x72 is about 10.32 x the baud rate (TEXT: 450 baud = 4646).
const BAUDS: [(u16, &[u8]); 3] = [(512, b"512"), (1200, b"1200"), (2400, b"2400")];

const SYNC: u32 = 0x7CD2_15D8;
const IDLE: u32 = 0x7A89_C197;
/// BCH(31,21) generator: x^10+x^9+x^8+x^6+x^5+x^3+1.
const BCH_POLY: u32 = 0x769;

const MSGS: usize = 10;
const TEXT_MAX: usize = 80;
const BITS_MAX: usize = TEXT_MAX * 7;
/// How long one burst may hold the app, in 2 ms steps (about 12 s).
const BURST_MAX_STEPS: u16 = 6000;
/// No word for this long (2 ms steps) ends a burst.
const WORD_WAIT_STEPS: u16 = 100;
const METER_100US: u32 = 2_000;

/// A burst with at least this many codewords valid as received (not
/// corrected: about a quarter of random words are within two bits of a
/// codeword, so noise "corrects" into codewords) counts as decoding.
const LOCK_CODEWORDS: u16 = 3;
/// Clean codewords a burst needs before correction is tried and before its
/// pages are kept: a single one turns up on noise now and then.
const TRUST_CODEWORDS: u16 = 2;
/// With a saved setting, AUTO tries only its six relatives; after this many
/// moves without a decode it forgets it (in RAM) and tries all 24 again.
const SAVED_GIVE_UP_MOVES: u8 = 12;
/// How often AUTO checks the squelch (the radio's, at the SQL setting).
const RSSI_100US: u32 = 200;
/// The squelch has to stay open this long for a transmission to start, and
/// closed this long for it to end, so static flicker doesn't count.
const DEBOUNCE_100US: u32 = 3_000;
/// Shorter than any POCSAG transmission (preamble and one batch): ignored
/// rather than counted as a miss.
const MIN_TX_100US: u32 = 8_000;
/// While searching, a transmission longer than this is judged in windows of
/// this length, so a carrier that stays up still lets AUTO move on.
const WINDOW_100US: u32 = 300_000;
/// A held setting is given up after this long without a decode.
const HOLD_100US: u32 = 6_000_000;
/// Where the found setting is kept, in the app data area: clear of the
/// programming port's 5 KB table at its start (TEXT's quick messages), the
/// themes (0x1E0000) and TEXT's log (0x1F0000). 4-byte records, appended;
/// the last valid one counts.
const SAVE_ADDR: u32 = 0x19_6000;
const SAVE_SECTOR: u32 = 4096;
const SAVE_MAGIC: u8 = 0x50;

#[derive(Clone, Copy)]
struct Msg {
    addr: u32,
    func: u8,
    len: u8,
    /// Some codewords couldn't be corrected.
    damaged: bool,
    text: [u8; TEXT_MAX],
}

const NO_MSG: Msg = Msg { addr: 0, func: 0, len: 0, damaged: false, text: [0; TEXT_MAX] };

struct State {
    saved: [u16; SAVED_REGS.len()],
    armed: bool,
    baud: u8,
    /// Which of the eight sync register layouts is in use.
    sync_mode: u8,
    wide: bool,
    monitor: bool,
    /// Squelch level for this session (starts at the radio's SQL; # steps
    /// it 0-9 and back to 0; the radio's setting isn't changed).
    sql: u8,
    hz: u32,
    /// AUTO: stepping through settings until one decodes, then locked.
    auto: bool,
    locked: bool,
    auto_i: u8,
    /// Transmission tracking for AUTO: the squelch's state as last read and
    /// for how long, whether a transmission is on, and for how long.
    rssi_100us: u32,
    sq_open: bool,
    sq_100us: u32,
    carrier: bool,
    carrier_100us: u32,
    window_100us: u32,
    /// The current transmission decoded.
    tx_ok: bool,
    /// AUTO moves since the last decode.
    moves: u8,
    /// Time since the last decode, for giving up a held setting.
    since_decode_100us: u32,
    /// Codewords in this burst valid as received.
    burst_clean: u16,
    /// The saved setting (baud, sync mode), if any.
    saved_set: Option<(u8, u8)>,
    save_at: u32,
    // Counters.
    n_sync: u16,
    n_cw: u16,
    n_ok: u16,
    n_fixed: u16,
    n_bad: u16,
    /// The codeword layout (bit 0 swap bytes, 1 reverse bits, 2 invert) that
    /// last checked out; tried first.
    layout: u8,
    // The page being received.
    cur_addr: Option<u32>,
    cur_func: u8,
    cur_bits: [u8; BITS_MAX / 8],
    cur_nbits: u16,
    cur_damaged: bool,
    // Received pages, newest at `head - 1`.
    msgs: [Msg; MSGS],
    head: u8,
    count: u8,
    sel: u8,
    view: bool,
    meter: MeterCache,
    meter_100us: u32,
    dbm: i16,
    redraw_all: bool,
    redraw_info: bool,
    redraw_counts: bool,
    redraw_list: bool,
}

static mut ST: State = State {
    saved: [0; SAVED_REGS.len()],
    armed: false,
    baud: 1,
    sync_mode: 0,
    wide: true,
    monitor: false,
    sql: 0,
    hz: 0,
    auto: true,
    locked: false,
    auto_i: 0,
    rssi_100us: 0,
    sq_open: false,
    sq_100us: 0,
    carrier: false,
    carrier_100us: 0,
    window_100us: 0,
    tx_ok: false,
    moves: 0,
    since_decode_100us: 0,
    burst_clean: 0,
    saved_set: None,
    save_at: 0,
    n_sync: 0,
    n_cw: 0,
    n_ok: 0,
    n_fixed: 0,
    n_bad: 0,
    layout: 0,
    cur_addr: None,
    cur_func: 0,
    cur_bits: [0; BITS_MAX / 8],
    cur_nbits: 0,
    cur_damaged: false,
    msgs: [NO_MSG; MSGS],
    head: 0,
    count: 0,
    sel: 0,
    view: false,
    meter: MeterCache::new(),
    meter_100us: 0,
    dbm: bf5rh_abi::METER_NO_SIGNAL,
    redraw_all: true,
    redraw_info: false,
    redraw_counts: false,
    redraw_list: false,
};

fn st() -> &'static mut State {
    unsafe { &mut *core::ptr::addr_of_mut!(ST) }
}

pub fn entry(api: &Api, ev: AppEvent) -> AppResult {
    match ev {
        AppEvent::Enter => enter(api),
        AppEvent::Key { id, kind } => key(api, id, kind),
        AppEvent::Tick { dt_100us } => tick(api, dt_100us),
        AppEvent::Draw => draw(api),
        AppEvent::Leave => {
            modem_off(st());
            AppResult::Continue
        }
    }
}

fn enter(api: &Api) -> AppResult {
    let s = st();
    s.redraw_all = true;
    s.hz = (api.get_master_freq)();
    (api.set_tx_enabled)(false);
    (api.set_modulation)(0);
    (api.set_rx_freq)(s.hz);
    (api.set_tx_freq)(s.hz);
    (api.set_bandwidth)(s.wide);
    (api.set_subaudio_rx)(0);
    s.sql = ((api.settings_get)(0) as u8).min(9);
    (api.set_sql_level)(s.sql);
    (api.enter_rx)();
    (api.set_holds_rx)(false);
    (api.set_af_out)(s.monitor);
    // Pages need reading: the backlight stays on while PAGER is open (the
    // firmware lets go when the app closes).
    (api.set_backlight_hold)(true);
    for (slot, &reg) in s.saved.iter_mut().zip(SAVED_REGS.iter()) {
        *slot = bus::read(reg);
    }
    load_setting(api, s);
    s.auto = true;
    // The saved setting starts held.
    s.locked = s.saved_set.is_some();
    s.since_decode_100us = 0;
    s.auto_i = 0;
    s.moves = 0;
    s.carrier = false;
    s.sq_open = false;
    s.sq_100us = 0;
    apply_auto(s);
    s.armed = true;
    modem_rx(s);
    AppResult::Continue
}

// AUTO and the saved setting.

/// Reads the last saved setting and where the next record goes.
fn load_setting(api: &Api, s: &mut State) {
    s.saved_set = None;
    s.save_at = SAVE_SECTOR;
    let mut buf = [0u8; 64];
    let mut off = 0;
    while off < SAVE_SECTOR {
        (api.nor_read)(SAVE_ADDR + off, buf.as_mut_ptr(), buf.len() as u32);
        for rec in buf.chunks(4) {
            if rec == [0xFF; 4] {
                s.save_at = off;
                return;
            }
            if rec[0] == SAVE_MAGIC
                && rec[3] == !(rec[0] ^ rec[1] ^ rec[2])
                && (rec[1] as usize) < BAUDS.len()
                && rec[2] < 8
            {
                s.saved_set = Some((rec[1], rec[2]));
            }
            off += 4;
        }
    }
}

/// Saves the setting AUTO locked onto, if it's new. Erases only when the
/// sector is full, after about a thousand changes.
fn save_setting(api: &Api, s: &mut State) {
    let set = (s.baud, s.sync_mode);
    if s.saved_set == Some(set) {
        return;
    }
    if s.save_at + 4 > SAVE_SECTOR {
        (api.nor_erase_sector)(SAVE_ADDR);
        s.save_at = 0;
    }
    let rec = [SAVE_MAGIC, set.0, set.1, !(SAVE_MAGIC ^ set.0 ^ set.1)];
    (api.nor_write)(SAVE_ADDR + s.save_at, rec.as_ptr(), 4);
    s.save_at += 4;
    s.saved_set = Some(set);
}

/// How many settings AUTO tries: with a saved setting, its byte and bit
/// order is known, so just the two polarities at each baud rate.
fn auto_count(s: &State) -> u8 {
    if s.saved_set.is_some() { 6 } else { 24 }
}

/// Sets baud and sync mode for AUTO's step `auto_i`, starting from the
/// saved setting (or 1200 baud, layout 1).
fn apply_auto(s: &mut State) {
    let i = s.auto_i;
    match s.saved_set {
        Some((b, m)) => {
            s.baud = (b + i / 2) % 3;
            s.sync_mode = m ^ if i % 2 == 1 { 4 } else { 0 };
        }
        None => {
            s.baud = (1 + i / 8) % 3;
            s.sync_mode = i % 8;
        }
    }
}

fn modem_off(s: &mut State) {
    if !s.armed {
        return;
    }
    s.armed = false;
    bus::write(R_IRQ_EN, 0);
    bus::write(R_CTRL, CTRL_CLEAR);
    for (&value, &reg) in s.saved.iter().zip(SAVED_REGS.iter()) {
        bus::write(reg, if reg == R_CTRL { value & 0x07FF } else { value });
    }
    bus::write(R_INT, 0);
}

/// The sync word as the chip should be told it: mode bit 0 swaps the bytes
/// in each register, bit 1 reverses the bits in each byte, bit 2 inverts.
fn sync_regs(mode: u8) -> (u16, u16) {
    let mut w = if mode & 4 != 0 { !SYNC } else { SYNC };
    if mode & 2 != 0 {
        w = rev_bytes(w);
    }
    let (mut a, mut b) = ((w >> 16) as u16, w as u16);
    if mode & 1 != 0 {
        a = a.swap_bytes();
        b = b.swap_bytes();
    }
    (a, b)
}

fn modem_rx(s: &mut State) {
    bus::write(R_FILTER, RX_FILTER_DATA);
    bus::write(R_GAIN, (1 << 7) | 96);
    let baud = BAUDS[s.baud as usize].0 as u32;
    bus::write(R_BAUD, ((baud * 10_324 + 500) / 1000) as u16);
    bus::write(R_FSK, FSK);
    let (a, b) = sync_regs(s.sync_mode);
    bus::write(R_SYNC1, a);
    bus::write(R_SYNC2, b);
    bus::write(R_CRC, 0x5625);
    bus::write(R_SIZE, 255 << 8);
    bus::write(R_THRESH, (64 << 3) | 1);
    bus::write(R_IRQ_EN, IRQ_RX_DONE | IRQ_WORD | IRQ_SYNC);
    rx_restart();
}

fn rx_restart() {
    bus::write(R_CTRL, CTRL_RX | CTRL_CLEAR);
    bus::write(R_CTRL, CTRL_RX);
    bus::write(R_INT, 0);
    bus::write(R_CTRL, CTRL_RX | CTRL_RX_ON);
}

// Codewords.

fn rev_bytes(w: u32) -> u32 {
    let b = w.to_be_bytes();
    u32::from_be_bytes([
        b[0].reverse_bits(),
        b[1].reverse_bits(),
        b[2].reverse_bits(),
        b[3].reverse_bits(),
    ])
}

/// A codeword as received, in layout `l` (see `State::layout`).
fn arrange(bytes: [u8; 4], l: u8) -> u32 {
    let mut w = if l & 1 != 0 {
        u32::from_be_bytes([bytes[1], bytes[0], bytes[3], bytes[2]])
    } else {
        u32::from_be_bytes(bytes)
    };
    if l & 2 != 0 {
        w = rev_bytes(w);
    }
    if l & 4 != 0 {
        w = !w;
    }
    w
}

fn valid(cw: u32) -> bool {
    if cw.count_ones() & 1 != 0 {
        return false;
    }
    let mut v = cw >> 1;
    let mut i = 30;
    while i >= 10 {
        if v & (1 << i) != 0 {
            v ^= BCH_POLY << (i - 10);
        }
        i -= 1;
    }
    v == 0
}

/// The codeword, corrected if one or two bits are wrong; the bool says
/// whether it needed correcting.
fn correct(cw: u32) -> Option<(u32, bool)> {
    if valid(cw) {
        return Some((cw, false));
    }
    for i in 0..32 {
        let a = cw ^ (1 << i);
        if valid(a) {
            return Some((a, true));
        }
        for j in 0..i {
            if valid(a ^ (1 << j)) {
                return Some((a ^ (1 << j), true));
            }
        }
    }
    None
}

/// Is `bytes` the sync codeword, in the layout in use, with at most two
/// bits wrong?
fn is_sync(bytes: [u8; 4], l: u8) -> bool {
    (arrange(bytes, l) ^ SYNC).count_ones() <= 2
}

// Pages.

fn finish_page(s: &mut State) {
    let Some(addr) = s.cur_addr.take() else { return };
    if s.burst_clean < TRUST_CODEWORDS {
        // Probably an address codeword turned up by chance on noise.
        return;
    }
    let mut m = NO_MSG;
    m.addr = addr;
    m.func = s.cur_func;
    m.damaged = s.cur_damaged;
    let n = s.cur_nbits as usize;
    let len = if s.cur_func == 0 {
        // Numeric by the function code, but some systems send text this way:
        // read it as text too and keep that if it looks like words.
        let mut alpha = [0u8; TEXT_MAX];
        let a = decode_alpha(&s.cur_bits, n, &mut alpha);
        let num = decode_numeric(&s.cur_bits, n, &mut m.text);
        if odd_numeric(&m.text[..num]) && looks_like_text(&alpha[..a]) {
            show_alpha(&mut alpha[..a]);
            m.text = alpha;
            m.func = 4;
            a
        } else {
            num
        }
    } else {
        let a = decode_alpha(&s.cur_bits, n, &mut m.text);
        show_alpha(&mut m.text[..a]);
        a
    };
    m.len = len as u8;
    s.msgs[s.head as usize] = m;
    s.head = (s.head + 1) % MSGS as u8;
    s.count = (s.count + 1).min(MSGS as u8);
    s.sel = 0;
    s.redraw_list = true;
}

fn get_bit(bits: &[u8], i: usize) -> u8 {
    (bits[i / 8] >> (i % 8)) & 1
}

/// Numeric: 4-bit digits, first bit lowest.
fn decode_numeric(bits: &[u8], n: usize, out: &mut [u8; TEXT_MAX]) -> usize {
    const DIGITS: &[u8; 16] = b"0123456789*U -)(";
    let mut len = 0;
    let mut i = 0;
    while i + 4 <= n && len < TEXT_MAX {
        let d = (0..4).fold(0, |a, k| a | (get_bit(bits, i + k) << k));
        out[len] = DIGITS[d as usize];
        len += 1;
        i += 4;
    }
    while len > 0 && out[len - 1] == b' ' {
        len -= 1;
    }
    len
}

/// Alphanumeric: 7-bit characters, first bit lowest. Trailing fill dropped;
/// controls inside shown as spaces, anything else unprintable as 0x7F
/// (`show_alpha` turns those into dots once `looks_like_text` has seen them).
fn decode_alpha(bits: &[u8], n: usize, out: &mut [u8; TEXT_MAX]) -> usize {
    let mut len = 0;
    let mut i = 0;
    while i + 7 <= n && len < TEXT_MAX {
        let c = (0..7).fold(0, |a, k| a | (get_bit(bits, i + k) << k));
        out[len] = if (0x20..0x7F).contains(&c) {
            c
        } else if c == 0 || c == 3 || c == 4 {
            0
        } else {
            0x7F
        };
        len += 1;
        i += 7;
    }
    while len > 0 && out[len - 1] == 0 {
        len -= 1;
    }
    for c in out[..len].iter_mut() {
        if *c == 0 {
            *c = b' ';
        }
    }
    len
}

/// Text rather than digits read the wrong way: at least four characters,
/// nearly all letters, digits, spaces or common punctuation, some letters.
fn looks_like_text(t: &[u8]) -> bool {
    let n = t.len();
    if n < 4 {
        return false;
    }
    let good = t
        .iter()
        .filter(|c| c.is_ascii_alphanumeric() || b" .,:;-/'()#@&!?".contains(c))
        .count();
    let words = t.iter().filter(|c| c.is_ascii_alphabetic() || **c == b' ').count();
    let letters = t.iter().filter(|c| c.is_ascii_alphabetic()).count();
    good * 100 >= n * 85 && words * 100 >= n * 30 && letters >= 2
}

/// Digits that don't look like a numeric page: real ones are digits, spaces
/// and dashes; text read as digits soon gives U, *, ( and ).
fn odd_numeric(t: &[u8]) -> bool {
    let odd = t.iter().filter(|c| b"U*()".contains(c)).count();
    odd >= 2 && odd * 14 >= t.len()
}

fn show_alpha(t: &mut [u8]) {
    for c in t.iter_mut() {
        if *c == 0x7F {
            *c = b'.';
        }
    }
}

fn take_codeword(s: &mut State, raw: [u8; 4], frame: u32) {
    s.n_cw = s.n_cw.wrapping_add(1);
    // Try the layout that worked last, then the rest; polarity follows the
    // sync setting.
    s.layout = (s.layout & 3) | (s.sync_mode & 4);
    let mut found = None;
    for k in 0..4u8 {
        let l = s.layout ^ k;
        if valid(arrange(raw, l)) {
            s.layout = l;
            found = Some((arrange(raw, l), false));
            break;
        }
    }
    if found.is_some() {
        s.burst_clean += 1;
    } else if s.burst_clean >= TRUST_CODEWORDS {
        // Only once this burst has shown real codewords: on noise,
        // correction would turn a quarter of the words into codewords.
        found = correct(arrange(raw, s.layout));
    }
    let Some((cw, fixed)) = found else {
        s.n_bad = s.n_bad.wrapping_add(1);
        if s.cur_addr.is_some() {
            // Keep the place in the text, as damaged.
            s.cur_damaged = true;
            push_bits(s, arrange(raw, s.layout));
        }
        return;
    };
    s.n_ok = s.n_ok.wrapping_add(1);
    if fixed {
        s.n_fixed = s.n_fixed.wrapping_add(1);
    }
    if cw == IDLE {
        finish_page(s);
    } else if cw & 0x8000_0000 == 0 {
        finish_page(s);
        s.cur_addr = Some((((cw >> 13) & 0x3FFFF) << 3) | frame);
        s.cur_func = ((cw >> 11) & 3) as u8;
        s.cur_nbits = 0;
        s.cur_bits = [0; BITS_MAX / 8];
        s.cur_damaged = false;
    } else if s.cur_addr.is_some() {
        push_bits(s, cw);
    }
}

/// Adds a message codeword's 20 data bits (30 down to 11) to the page.
fn push_bits(s: &mut State, cw: u32) {
    for k in (11..31).rev() {
        let i = s.cur_nbits as usize;
        if i >= BITS_MAX {
            return;
        }
        if cw & (1 << k) != 0 {
            s.cur_bits[i / 8] |= 1 << (i % 8);
        }
        s.cur_nbits += 1;
    }
}

/// Reads the next FIFO word (two bytes, first received in the low byte),
/// waiting up to `WORD_WAIT_STEPS`. None if the signal has gone.
fn next_word(api: &Api, left: &mut u16) -> Option<[u8; 2]> {
    let mut wait = WORD_WAIT_STEPS;
    loop {
        if *left == 0 {
            return None;
        }
        if bus::read(R_STATUS) & 1 != 0 {
            bus::write(R_INT, 0);
            let flags = bus::read(R_INT);
            if flags & IRQ_WORD != 0 {
                let w = bus::read(R_FIFO);
                return Some([w as u8, (w >> 8) as u8]);
            }
            if flags & IRQ_RX_DONE != 0 {
                return None;
            }
            continue;
        }
        if wait == 0 {
            return None;
        }
        wait -= 1;
        *left -= 1;
        (api.delay_ms)(2);
    }
}

/// From a sync to the end of the transmission: batch after batch for as
/// long as each is followed by a sync codeword. Nothing else runs meanwhile.
fn burst(api: &Api, s: &mut State) {
    s.n_sync = s.n_sync.wrapping_add(1);
    s.burst_clean = 0;
    let mut left = BURST_MAX_STEPS;
    'batches: loop {
        for i in 0..16u32 {
            let (Some(a), Some(b)) = (next_word(api, &mut left), next_word(api, &mut left)) else {
                break 'batches;
            };
            take_codeword(s, [a[0], a[1], b[0], b[1]], i / 2);
        }
        let (Some(a), Some(b)) = (next_word(api, &mut left), next_word(api, &mut left)) else {
            break;
        };
        if !is_sync([a[0], a[1], b[0], b[1]], s.layout) {
            break;
        }
        s.n_sync = s.n_sync.wrapping_add(1);
    }
    finish_page(s);
    s.redraw_counts = true;
    if s.burst_clean >= LOCK_CODEWORDS {
        s.tx_ok = true;
        s.moves = 0;
        s.since_decode_100us = 0;
        if s.auto && !s.locked {
            s.locked = true;
            s.redraw_info = true;
        }
        // By hand or by AUTO, a setting that decodes is worth keeping.
        save_setting(api, s);
    }
    rx_restart();
}

fn poll_modem(api: &Api, s: &mut State) {
    for _ in 0..8 {
        if bus::read(R_STATUS) & 1 == 0 {
            return;
        }
        bus::write(R_INT, 0);
        let flags = bus::read(R_INT);
        if flags & IRQ_SYNC != 0 {
            burst(api, s);
            return;
        }
        if flags & IRQ_WORD != 0 {
            // Noise words with no sync before them.
            let _ = bus::read(R_FIFO);
        }
        if flags & IRQ_RX_DONE != 0 {
            rx_restart();
        }
    }
}

fn tick(api: &Api, dt: u32) -> AppResult {
    let s = st();
    poll_modem(api, s);
    s.since_decode_100us = s.since_decode_100us.saturating_add(dt);
    s.rssi_100us += dt;
    if s.rssi_100us >= RSSI_100US {
        let step = s.rssi_100us;
        s.rssi_100us = 0;
        let open = (api.squelch_open)();
        track_signal(s, open, step);
    }
    s.meter_100us += dt;
    if s.meter_100us >= METER_100US {
        s.meter_100us = 0;
        s.dbm = (api.read_rssi)() as i16 - 170;
    }
    AppResult::Continue
}

/// Follows transmissions starting and ending by the squelch, debounced; at
/// each end (or window) AUTO judges the setting.
fn track_signal(s: &mut State, open: bool, step: u32) {
    if open == s.sq_open {
        s.sq_100us = s.sq_100us.saturating_add(step);
    } else {
        s.sq_open = open;
        s.sq_100us = step;
    }
    if s.carrier {
        s.carrier_100us = s.carrier_100us.saturating_add(step);
        s.window_100us += step;
    }
    if !s.auto {
        return;
    }
    if !s.carrier {
        if s.sq_open && s.sq_100us >= DEBOUNCE_100US {
            s.carrier = true;
            s.carrier_100us = s.sq_100us;
            s.window_100us = s.sq_100us;
            s.tx_ok = false;
        }
        return;
    }
    if !s.sq_open && s.sq_100us >= DEBOUNCE_100US {
        s.carrier = false;
        // The open time, less the debounce spent closed.
        let long = s.carrier_100us.saturating_sub(s.sq_100us) >= MIN_TX_100US;
        if long || s.tx_ok {
            judge(s);
        }
        s.tx_ok = false;
    } else if s.window_100us >= WINDOW_100US {
        s.window_100us = 0;
        judge(s);
    }
}

/// A transmission (or window) is over. Searching, a miss moves on; holding,
/// only a long time without a decode does.
fn judge(s: &mut State) {
    let ok = s.tx_ok;
    s.tx_ok = false;
    if ok {
        return;
    }
    if s.locked {
        if s.since_decode_100us < HOLD_100US {
            return;
        }
        s.locked = false;
        s.redraw_info = true;
    }
    s.moves = s.moves.saturating_add(1);
    if s.saved_set.is_some() && s.moves >= SAVED_GIVE_UP_MOVES {
        // The saved setting's relatives aren't working here: all 24.
        s.saved_set = None;
        s.moves = 0;
        s.auto_i = 0;
    } else {
        s.auto_i = (s.auto_i + 1) % auto_count(s);
    }
    apply_auto(s);
    retune(s);
}

// Keys.

fn retune(s: &mut State) {
    modem_off(s);
    s.armed = true;
    modem_rx(s);
    s.redraw_info = true;
}

fn key(api: &Api, id: u8, kind: u8) -> AppResult {
    if kind != KIND_SINGLE && !(kind == KIND_REPEAT && (id == KEY_UP || id == KEY_DOWN)) {
        return AppResult::Continue;
    }
    let s = st();
    if s.view {
        if id == KEY_EXIT || id == KEY_MENU {
            s.view = false;
            s.redraw_all = true;
        }
        return AppResult::Continue;
    }
    match id {
        KEY_EXIT => return AppResult::Exit,
        1 => {
            // By hand from here.
            s.auto = false;
            s.baud = (s.baud + 1) % BAUDS.len() as u8;
            retune(s);
        }
        2 => {
            // AUTO, then S1 to S8 by hand, then AUTO again.
            if s.auto {
                s.auto = false;
                s.sync_mode = 0;
            } else if s.sync_mode == 7 {
                s.auto = true;
                s.locked = s.saved_set.is_some();
                s.since_decode_100us = 0;
                s.auto_i = 0;
                apply_auto(s);
            } else {
                s.sync_mode += 1;
            }
            retune(s);
        }
        3 => {
            s.wide = !s.wide;
            (api.set_bandwidth)(s.wide);
            retune(s);
        }
        KEY_POUND => {
            s.sql = (s.sql + 1) % 10;
            (api.set_sql_level)(s.sql);
            s.redraw_info = true;
        }
        0 => {
            s.monitor = !s.monitor;
            (api.set_af_out)(s.monitor);
            s.redraw_info = true;
        }
        5 => {
            s.n_sync = 0;
            s.n_cw = 0;
            s.n_ok = 0;
            s.n_fixed = 0;
            s.n_bad = 0;
            s.redraw_counts = true;
        }
        KEY_UP if s.count > 0 => {
            s.sel = if s.sel == 0 { s.count - 1 } else { s.sel - 1 };
            s.redraw_list = true;
        }
        KEY_DOWN if s.count > 0 => {
            s.sel = (s.sel + 1) % s.count;
            s.redraw_list = true;
        }
        KEY_MENU if s.count > 0 => {
            s.view = true;
            s.redraw_all = true;
        }
        _ => {}
    }
    AppResult::Continue
}

// Drawing.

fn text(api: &Api, x: i16, y: i16, s: &[u8], fg: u16, bg: u16, font: u8) {
    (api.draw_text)(x, y, s.as_ptr(), s.len() as u16, fg, bg, font);
}

fn clear(api: &Api, y: i16, h: i16) {
    (api.fill_rect)(0, y, SCREEN_W as u16, h as u16, BLACK);
}

struct Buf {
    b: [u8; 40],
    n: usize,
}

impl Buf {
    fn new() -> Self {
        Buf { b: [b' '; 40], n: 0 }
    }
    fn s(&mut self, t: &[u8]) -> &mut Self {
        for &c in t {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        self
    }
    fn u(&mut self, api: &Api, v: u32) -> &mut Self {
        let mut d = [0u8; 10];
        let n = (api.fmt_u32)(v, d.as_mut_ptr()) as usize;
        self.s(&d[..n])
    }
    fn get(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

fn msg(s: &State, i: u8) -> &Msg {
    // Newest first.
    let at = (s.head as usize + MSGS - 1 - i as usize) % MSGS;
    &s.msgs[at]
}

fn title(api: &Api, t: &[u8]) {
    (api.fill_rect)(0, 0, SCREEN_W as u16, TITLE_H as u16, TITLE_BG);
    let w = t.len() as i16 * 6;
    text(api, (SCREEN_W - w) / 2, 2, t, TITLE_FG, TITLE_BG, F6);
}

/// The title row: PAGER, MON, then baud, sync, width and AUTO/LOCK.
fn draw_title(api: &Api, s: &State) {
    (api.fill_rect)(0, 0, SCREEN_W as u16, TITLE_H as u16, TITLE_BG);
    text(api, 4, 2, b"PAGER", TITLE_FG, TITLE_BG, F6);
    if s.monitor {
        text(api, MON_X, 3, b"MON", ALERT, TITLE_BG, F5);
    }
    let mut b = Buf::new();
    b.s(BAUDS[s.baud as usize].1).s(b" S").u(api, s.sync_mode as u32 + 1);
    b.s(if s.wide { b" W" } else { b" N" });
    b.s(b" Q").u(api, s.sql as u32);
    if s.auto {
        b.s(if s.locked { b" LOCK" } else { b" AUTO" });
    }
    text(api, SCREEN_W - 4 - b.n as i16 * 5, 3, b.get(), TITLE_FG, TITLE_BG, F5);
}

/// The frequency, and the counters right-aligned beside it.
fn draw_info(api: &Api, s: &State) {
    clear(api, INFO_Y, 9);
    let mut b = Buf::new();
    let mhz = s.hz / 1_000_000;
    let frac = s.hz % 1_000_000 / 100;
    b.u(api, mhz).s(b".");
    let mut f = [b'0'; 4];
    let mut v = frac;
    for c in f.iter_mut().rev() {
        *c = b'0' + (v % 10) as u8;
        v /= 10;
    }
    b.s(&f);
    text(api, MARGIN, INFO_Y, b.get(), TEXT, BLACK, F5);
    // Right to left, label dim and count bright, 2 px between groups.
    let groups: [(&[u8], u16); 4] = [
        (b"SY", s.n_sync),
        (b"CW", s.n_cw),
        (b"OK", s.n_ok),
        (b"FX", s.n_fixed),
    ];
    let mut x = SCREEN_W - MARGIN;
    for &(label, n) in groups.iter().rev() {
        let mut d = Buf::new();
        d.u(api, n.min(COUNT_CAP) as u32);
        x -= d.n as i16 * 5;
        text(api, x, INFO_Y, d.get(), TEXT, BLACK, F5);
        x -= label.len() as i16 * 5;
        text(api, x, INFO_Y, label, DIM, BLACK, F5);
        x -= 2;
    }
}

fn draw_list(api: &Api, s: &State) {
    clear(api, LIST_Y, LIST_ROWS as i16 * ROW_H);
    if s.count == 0 {
        text(api, MARGIN, LIST_Y + 2, b"NO PAGES YET", DIM, BLACK, F5);
        return;
    }
    let top = if (s.sel as usize) < LIST_ROWS { 0 } else { s.sel as usize + 1 - LIST_ROWS };
    for row in 0..LIST_ROWS {
        let i = top + row;
        if i >= s.count as usize {
            break;
        }
        let m = msg(s, i as u8);
        let y = LIST_Y + row as i16 * ROW_H;
        let sel = i == s.sel as usize;
        let (fg, bg) = if sel { (SELECT_TEXT, SELECT_BG) } else { (TEXT, BLACK) };
        if sel {
            (api.fill_rect)(0, y, SCREEN_W as u16, ROW_H as u16, bg);
        }
        let mut b = Buf::new();
        b.u(api, m.addr);
        if m.damaged {
            b.s(b"!");
        }
        b.s(b" ");
        let rest = LIST_COLS.saturating_sub(b.n);
        if m.len == 0 {
            b.s(b"(TONE)");
        } else {
            b.s(&m.text[..(m.len as usize).min(rest)]);
        }
        text(api, MARGIN, y + 1, b.get(), if sel { fg } else if m.damaged { DIM } else { fg }, bg, F5);
    }
}

fn draw_view(api: &Api, s: &State) {
    clear(api, 0, SCREEN_H);
    let m = msg(s, s.sel);
    let mut b = Buf::new();
    // Function 4 marks a function-0 page that read as text.
    b.s(b"PAGE ").u(api, m.addr).s(b" F").u(api, (m.func & 3) as u32);
    if m.func == 4 {
        b.s(b" TXT");
    }
    title(api, b.get());
    let mut y = TITLE_H + 4;
    if m.damaged {
        text(api, MARGIN, y, b"SOME CODEWORDS DAMAGED", ALERT, BLACK, F5);
        y += 10;
    }
    let t = &m.text[..m.len as usize];
    if t.is_empty() {
        text(api, MARGIN, y, b"TONE ONLY", BRIGHT, BLACK, F6);
    }
    for line in t.chunks(VIEW_COLS) {
        text(api, MARGIN, y, line, BRIGHT, BLACK, F6);
        y += 11;
    }
    text(api, MARGIN, SCREEN_H - 12, b"EXIT BACK", DIM, BLACK, F6);
}

fn draw(api: &Api) -> AppResult {
    let s = st();
    if s.view {
        if s.redraw_all {
            s.redraw_all = false;
            draw_view(api, s);
        }
        return AppResult::Continue;
    }
    if s.redraw_all {
        s.redraw_all = false;
        clear(api, 0, SCREEN_H);
        text(api, MARGIN, HINT_Y, b"1BAUD 2SYNC 3W/N #SQL 0MON", DIM, BLACK, F5);
        (api.fill_rect)(MARGIN, rx_meter::RULE_Y as i16, (SCREEN_W - 2 * MARGIN) as u16, 1, LINE);
        s.meter.drawn = false;
        s.redraw_info = true;
        s.redraw_counts = true;
        s.redraw_list = true;
    }
    if s.redraw_info {
        s.redraw_info = false;
        draw_title(api, s);
    }
    if s.redraw_counts {
        s.redraw_counts = false;
        draw_info(api, s);
    }
    if s.redraw_list {
        s.redraw_list = false;
        draw_list(api, s);
    }
    (api.draw_meter)(&mut s.meter, rx_meter::TOP as i16, s.dbm, 0);
    AppResult::Continue
}
