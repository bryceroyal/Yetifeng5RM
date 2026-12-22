use bf5rh_abi::{Api, AppEvent, AppResult};

const KIND_SINGLE: u8 = 2;
const KEY_1: u8 = 1;
const KEY_MENU: u8 = 12;
const KEY_EXIT: u8 = 13;
const KEY_UP: u8 = 14;
const KEY_DOWN: u8 = 15;

/// The colour scheme, shared with the firmware and the other apps.
#[path = "../../../theme.rs"]
mod theme;
#[path = "../../../grid.rs"]
mod grid;

const BLACK: u16 = theme::BLACK;
const WHITE: u16 = theme::TEXT;
const GRAY: u16 = theme::DIM;
const GREEN: u16 = theme::BRIGHT;


const SCREEN_W: i16 = 160;
const SCREEN_H: i16 = 128;

// On the text grid: the frequency in rows 3-4, the status in rows 6-11
// (state, the tone at 2x, its DCS twin), the key hints in rows 13 and 15.
const FREQ_ROW: i16 = 3;
const STATUS_ROW: i16 = 6;
const STATUS_ROWS: i16 = 6;
const TONE_ROW: i16 = 8;
const TWIN_ROW: i16 = 11;

/// Search is the second part of the SEARCH QT package.
const SEG_SEARCH: u8 = 1;

/// `subaudio_index_of_code`'s merged index space packs `CTCSS_TABLE`
/// first (50 entries), DCS after: this is `CTCSS_TABLE.len()`, fixed
/// alongside the table itself, same constant chanmgr already hardcodes as part
/// of `SUBAUDIO_MAX_INDEX`.
const CTCSS_COUNT: i32 = 50;
const DCS_COUNT: i32 = 105;

/// On air, every inverted DCS code is the same bitstream as some normal code
/// (D023I is D047N rotated and flipped), so the chip's detector, which only
/// reports normal codes, reads an inverted transmission as its twin.
/// `DCS_TWIN[i]` is the inverted code (index into the firmware's DCS table)
/// that sends the same signal as normal code `i`; 255 = none (645N is itself
/// the same signal as 526N, which the detector reports instead).
const DCS_TWIN: [u8; 105] = [
    7, 39, 76, 90, 8, 31, 70, 0, 4, 72, 66, 49, 51, 40, 80, 32, 98, 26, 104,
    36, 62, 61, 85, 35, 65, 50, 17, 100, 47, 79, 42, 5, 15, 46, 60, 23, 19, 64,
    59, 1, 13, 82, 30, 75, 71, 101, 33, 28, 73, 11, 25, 12, 96, 67, 83, 77, 74,
    84, 88, 38, 34, 21, 20, 102, 37, 24, 10, 53, 99, 81, 6, 44, 9, 48, 56, 43,
    2, 55, 95, 29, 14, 69, 41, 54, 57, 22, 97, 91, 58, 92, 3, 87, 89, 255, 103,
    78, 52, 86, 16, 68, 27, 45, 63, 94, 18,
];

/// Merged subaudio index of the inverted code that sounds the same as the
/// detected normal DCS code at `idx`, or -1.
fn dcs_twin(idx: i32) -> i32 {
    let i = idx - CTCSS_COUNT;
    if !(0..DCS_COUNT).contains(&i) {
        return -1;
    }
    match DCS_TWIN[i as usize] {
        255 => -1,
        t => CTCSS_COUNT + DCS_COUNT + t as i32,
    }
}


/// A single successful decode is trusted immediately for DCS; CTCSS needs
/// this many consecutive ticks agreeing on the same candidate, since a CTCSS
/// decode is far more prone to a one-off false read.
const CTCSS_HIT_COUNT: u8 = 2;

const SQUELCH_DEBOUNCE_100US: u32 = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    WaitSquelch,
    Detecting,
    Found,
}

struct State {
    phase: Phase,
    debounce_100us: u32,
    /// Merged subaudio index last seen in `Detecting`, waiting for a repeat
    /// to confirm a CTCSS candidate. `-1` = none.
    candidate: i32,
    hit_count: u8,
    /// Valid once `phase == Found`.
    tone_index: i32,
}

static mut STATE: State = State {
    phase: Phase::WaitSquelch,
    debounce_100us: 0,
    candidate: -1,
    hit_count: 0,
    tone_index: -1,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Snap {
    phase: Phase,
    tone_index: i32,
}

static mut LAST_SNAP: Option<Snap> = None;

pub fn entry(api: &Api, ev: AppEvent) -> AppResult {
    match ev {
        AppEvent::Enter => enter(api),
        AppEvent::Key { id, kind } => key(api, id, kind),
        AppEvent::Tick { dt_100us } => tick(api, dt_100us),
        AppEvent::Draw => draw(api),
        AppEvent::Leave => AppResult::Continue,
    }
}

fn enter(api: &Api) -> AppResult {
    // Continue watching whatever the launcher was tuned to: this app hunts
    // a tone on the current channel, it doesn't pick a new one.
    let freq = (api.get_master_freq)();
    let wide = (api.get_master_wide)();
    // only on FM
    (api.set_modulation)(0);
    (api.set_rx_freq)(freq);
    (api.set_bandwidth)(wide);
    // Hunting a tone, not filtering by one already known.
    (api.set_subaudio_rx)(0);
    (api.set_sql_level)((api.settings_get)(0) as u8);
    (api.enter_rx)();
    (api.set_subaudio_scan_filter)(false);

    unsafe {
        STATE = State {
            phase: Phase::WaitSquelch,
            debounce_100us: 0,
            candidate: -1,
            hit_count: 0,
            tone_index: -1,
        };
        LAST_SNAP = None;
    }
    AppResult::Continue
}

fn leave(api: &Api) -> AppResult {
    (api.set_subaudio_scan_filter)(false);
    AppResult::Exit
}

fn save(api: &Api) -> AppResult {
    let tone_index = unsafe { STATE.tone_index };
    if tone_index >= 0 {
        let code = (api.subaudio_code_of_index)(tone_index);
        // CTCSS writes both RX and TX; standard DCS only writes RX
        let also_tx = tone_index < CTCSS_COUNT;
        (api.save_master_subaudio)(code, also_tx);
    }
    leave(api)
}

fn tick(api: &Api, dt_100us: u32) -> AppResult {
    let squelch_open = (api.squelch_open)();
    let st = unsafe { &mut STATE };

    match st.phase {
        Phase::WaitSquelch => {
            if squelch_open {
                st.debounce_100us += dt_100us;
                if st.debounce_100us >= SQUELCH_DEBOUNCE_100US {
                    st.debounce_100us = 0;
                    st.hit_count = 0;
                    st.candidate = -1;
                    st.phase = Phase::Detecting;
                    (api.set_subaudio_scan_filter)(true);
                }
            } else {
                st.debounce_100us = 0;
            }
        }
        Phase::Detecting => {
            if !squelch_open {
                st.debounce_100us += dt_100us;
                if st.debounce_100us >= SQUELCH_DEBOUNCE_100US {
                    st.debounce_100us = 0;
                    st.phase = Phase::WaitSquelch;
                    (api.set_subaudio_scan_filter)(false);
                }
                return AppResult::Continue;
            }
            st.debounce_100us = 0;

            let idx = (api.detect_subaudio)();
            if idx < 0 {
                st.candidate = -1;
                st.hit_count = 0;
            } else if idx < CTCSS_COUNT {
                if st.candidate == idx {
                    st.hit_count += 1;
                    if st.hit_count >= CTCSS_HIT_COUNT {
                        st.tone_index = idx;
                        st.phase = Phase::Found;
                    }
                } else {
                    st.candidate = idx;
                    st.hit_count = 1;
                }
            } else {
                st.tone_index = idx;
                st.phase = Phase::Found;
            }
        }
        Phase::Found => {}
    }
    AppResult::Continue
}

fn key(api: &Api, id: u8, kind: u8) -> AppResult {
    if kind != KIND_SINGLE {
        return AppResult::Continue;
    }
    let st = unsafe { &mut STATE };
    match id {
        KEY_UP | KEY_DOWN if st.phase == Phase::Found => {
            st.tone_index = -1;
            st.candidate = -1;
            st.hit_count = 0;
            st.debounce_100us = 0;
            st.phase = Phase::WaitSquelch;
            (api.set_subaudio_scan_filter)(false);
            AppResult::Continue
        }
        KEY_MENU if st.phase == Phase::Found => save(api),
        KEY_EXIT => leave(api),
        KEY_1 => {
            // Chaining doesn't send Leave, so clean up here.
            (api.set_subaudio_scan_filter)(false);
            AppResult::Chain(SEG_SEARCH)
        }
        _ => AppResult::Continue,
    }
}

// ui



fn draw(api: &Api) -> AppResult {
    let st = unsafe { &STATE };
    let snap = Snap {
        phase: st.phase,
        tone_index: st.tone_index,
    };
    let prev = unsafe { LAST_SNAP };

    if prev.is_none() {
        full_redraw(api);
    } else if prev != Some(snap) {
        grid::clear_rows(api, STATUS_ROW, STATUS_ROWS);
        draw_status(api, &snap);
    }

    unsafe { LAST_SNAP = Some(snap) };
    AppResult::Continue
}

fn full_redraw(api: &Api) {
    (api.fill_rect)(0, 0, SCREEN_W as u16, SCREEN_H as u16, BLACK);
    grid::title(api, b"QT SCAN");

    let freq = (api.get_master_freq)();
    let mut buf = [0u8; 12];
    let n = (api.fmt_freq)(freq, buf.as_mut_ptr()) as usize;
    grid::at(api, 0, FREQ_ROW, &buf[..n], WHITE, grid::DIG);

    let st = unsafe { &STATE };
    draw_status(
        api,
        &Snap {
            phase: st.phase,
            tone_index: st.tone_index,
        },
    );

    grid::hint(api, 13, b"1 SEARCH");
    grid::hint(api, 15, b"MENU SAVE  EXIT");
}

fn draw_status(api: &Api, snap: &Snap) {
    let status: &[u8] = match snap.phase {
        Phase::WaitSquelch => b"WAITING...",
        Phase::Detecting => b"DETECTING...",
        Phase::Found => b"FOUND",
    };
    grid::at(api, 0, STATUS_ROW, status, WHITE, grid::SMALL);

    if snap.phase == Phase::Found {
        let mut buf = [0u8; 16];
        let n = (api.subaudio_format)(snap.tone_index, buf.as_mut_ptr(), 16)
            as usize;
        grid::at(api, 0, TONE_ROW, &buf[..n], GREEN, grid::BIG);

        let twin = dcs_twin(snap.tone_index);
        if twin >= 0 {
            let n = (api.subaudio_format)(twin, buf.as_mut_ptr(), 16) as usize;
            let x = grid::at(api, 0, TWIN_ROW, b"SAME AS ", GRAY, grid::SMALL);
            grid::text(api, x, TWIN_ROW * grid::RH, &buf[..n], GREEN, BLACK, grid::SMALL);
        }
    }
}

// Read-only views for the PC simulator; not part of the radio build.
#[cfg(not(target_os = "none"))]
pub fn debug_twin(idx: i32) -> i32 {
    dcs_twin(idx)
}

#[cfg(not(target_os = "none"))]
pub fn debug_found() -> i32 {
    let st = unsafe { &STATE };
    if st.phase == Phase::Found {
        st.tone_index
    } else {
        -1
    }
}
