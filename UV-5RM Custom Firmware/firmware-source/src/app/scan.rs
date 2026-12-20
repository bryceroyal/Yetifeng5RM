use super::{keyfn, modes, App, ChVfoMode, Mode, MAX_CHANNEL_NUM};
use crate::device::keypad::{KeyEvent, KeyEventKind, KeyId};
use crate::device::radio::FreqRanges;
use cortex_m::peripheral::SYST;

const SCAN_LOST_TIME_TICKS: u16 = 100; // 5.0s: (50 @ 100ms)
const SCAN_FIND_TIME_TICKS: u16 = 20; // 1.0s: (10 @ 100ms)
/// Two stages after each hop: at the quick check the RSSI is read, and a
/// channel clearly below the squelch threshold is skipped at once; any other
/// is given up to the full dwell for the squelch to open.
///
/// Speeds, cycled with the VFO/MR key: the quick check (ms after the hop),
/// how far below the squelch's close threshold a reading may be and still
/// get the full dwell, and the name shown. SLOW lets every channel through
/// to the full dwell, for weak or marginal signals.
const SPEEDS: [(u32, u16, &str); 3] = [(90, 255, "SLOW"), (25, 5, "MED"), (5, 3, "FAST")];
const SPEED_DEFAULT: u8 = 1;
/// 70 ms reliably caught a strong signal; 20 ms of margin for weak ones.
const SCAN_DWELL_MS: u32 = 90;
const SCAN_START_MS: u32 = 400;
/// The squelch must stay open this long before the scan stops.
const SCAN_CONFIRM_MS: u32 = 15;
/// A channel that passes the quick check is read again this much later
/// before it gets the full dwell: a band switch can leave the first
/// reading unsettled.
const RECHECK_MS: u32 = 10;
/// Uptime ticks (100 us) per ms.
const T_MS: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanPhase {
    Scanning,
    WaitTime,
    WaitLost,
    WaitRecall,
    Stop,
}

pub(super) struct ScanState {
    phase: ScanPhase,
    up: bool,
    dwell_ticks: u16,
    /// While scanning: the uptime of the hop, how many quick checks have
    /// passed (two before the full dwell), and when the squelch first opened.
    wait_until: u32,
    checks: u8,
    open_at: Option<u32>,
    /// Hops counted for the speed readout, and the last rate in tenths
    /// of a channel per second.
    hops: u16,
    rate_at: u32,
    rate10: u16,
    /// Index into SPEEDS; kept from one scan to the next until power-off.
    speed: u8,
    /// The band's first and last channels marked for scanning.
    lo: u16,
    hi: u16,
    /// When the priority channel was last visited, and the channel to carry
    /// on from after the visit.
    pri_at: u32,
    resume: Option<u16>,
}

impl ScanState {
    pub(super) const fn new() -> Self {
        ScanState {
            phase: ScanPhase::Scanning,
            up: true,
            dwell_ticks: 0,
            wait_until: 0,
            checks: 0,
            open_at: None,
            hops: 0,
            rate_at: 0,
            rate10: 0,
            speed: SPEED_DEFAULT,
            lo: 0,
            hi: MAX_CHANNEL_NUM,
            pri_at: 0,
            resume: None,
        }
    }
}

/// The next channel to scan in the band, searching only between the first
/// and last scan channels found when the scan started.
fn find_next_scan_channel(app: &mut App, from: u16, forward: bool) -> Option<u16> {
    let (lo, hi) = (app.scan.lo, app.scan.hi);
    modes::next_in_band(app, from, forward, true, lo, hi)
}

fn wrap_freq(freq_hz: u32, step_hz: u32, up: bool, lo: u32, hi: u32) -> u32 {
    if up {
        let next = freq_hz.saturating_add(step_hz);
        if next > hi {
            lo
        } else {
            next
        }
    } else if freq_hz < step_hz || freq_hz - step_hz < lo {
        hi
    } else {
        freq_hz - step_hz
    }
}

pub(super) fn enter(app: &mut App, syst: &mut SYST) {
    app.scan.resume = None;
    let (mut lo, mut hi) = (0, MAX_CHANNEL_NUM);
    if app.sides[app.master].vfo_chan == ChVfoMode::Channel {
        // Searching down from slot 0 wraps to the top first.
        let first = modes::next_in_band(app, MAX_CHANNEL_NUM, true, true, 0, MAX_CHANNEL_NUM);
        let last = modes::next_in_band(app, 0, false, true, 0, MAX_CHANNEL_NUM);
        match (first, last) {
            (Some(f), Some(l)) => (lo, hi) = (f, l),
            _ => {
                app.radio.play_beep(syst);
                return;
            }
        }
    }

    let now = crate::hal::uptime::now32();
    app.scan = ScanState {
        lo,
        hi,
        wait_until: now.wrapping_add(SCAN_START_MS * T_MS),
        rate_at: now,
        speed: app.scan.speed,
        ..ScanState::new()
    };
    app.mode = Mode::Scan;
    app.input.clear();
    app.sync_watching_to_master(syst);
}

/// AUTO squelch floors learned while scanning, until power-off: one per
/// 12.5 kHz of frequency (VHF and UHF each wrapping every 1.6 MHz; channels
/// on the same frequency share one), and one per frequency range as the starting point
/// for a frequency not yet read. 0 = not measured. Kept outside the app
/// area so it can't move it.
#[link_section = ".theme.floors"]
static mut FLOORS: [u8; 256 + 4] = [0; 256 + 4];

pub(super) fn clear_floors() {
    unsafe { (*core::ptr::addr_of_mut!(FLOORS)).fill(0) }
}

/// Every 2 s a channel scan's next hop goes to the priority channel instead;
/// the hop after carries on from where the scan was.
const PRIORITY_MS: u32 = 2000;

/// On every retune (scan hops, dual watch, priority looks, power-save
/// wakes on the other side): keeps AUTO's learned floor for the frequency
/// being left, and seeds AUTO for `hz` with its 12.5 kHz bin's floor, else
/// its range's.
pub(super) fn swap_floor(app: &mut App, hz: u32) {
    let floors = unsafe { &mut *core::ptr::addr_of_mut!(FLOORS) };
    let (left_hz, f) = app.radio.auto_learned();
    if f != 0 {
        let (bin, range) = floor_slots(left_hz);
        floors[bin] = f;
        floors[range] = f;
    }
    let (bin, range) = floor_slots(hz);
    app.radio.auto_seed = match floors[bin] {
        0 => floors[range],
        f => f,
    };
}

/// A frequency's and its range's places in FLOORS.
fn floor_slots(hz: u32) -> (usize, usize) {
    let mhz = hz / 1_000_000;
    let bin = (hz / 12_500) as usize & 127 | if mhz < 300 { 0 } else { 128 };
    let range = 256 + if mhz < 200 { 0 } else if mhz < 300 { 1 } else if mhz < 400 { 2 } else { 3 };
    (bin, range)
}

fn hop(app: &mut App, syst: &mut SYST) {
    let up = app.scan.up;
    match app.sides[app.master].vfo_chan {
        ChVfoMode::Channel => {
            let from = app.scan.resume.take().unwrap_or(app.sides[app.master].channel_num);
            let now = crate::hal::uptime::now32();
            let pri = super::priority::channel(app)
                .filter(|&p| p != from && now.wrapping_sub(app.scan.pri_at) >= PRIORITY_MS * T_MS);
            if let Some(p) = pri {
                app.scan.pri_at = now;
                app.scan.resume = Some(from);
                app.load_channel_num(p);
            } else if let Some(next) = find_next_scan_channel(app, from, up) {
                app.load_channel_num(next);
            }
        }
        ChVfoMode::Vfo => {
            let (lo, hi) = if modes::is_custom(app.chan_mode) {
                (app.range_lo_hz, app.range_hi_hz)
            } else {
                FreqRanges::hardware().bounds()
            };
            let s = &mut app.sides[app.master];
            let step_hz = s.step_deci_hz() * 10;
            if s.rx_freq_hz < lo || s.rx_freq_hz > hi {
                s.rx_freq_hz = lo;
            }
            s.rx_freq_hz = wrap_freq(s.rx_freq_hz, step_hz, up, lo, hi);
            s.auto_modulation();
            s.refresh_cfg_freqs();
        }
    }
    app.scan.phase = ScanPhase::Scanning;
    app.scan.open_at = None;
    app.scan.checks = 0;
    app.apply_watching_to_radio(syst);
    let now = crate::hal::uptime::now32();
    app.scan.wait_until = now;
    // Speed readout: hops over each 2 s, in tenths per second.
    app.scan.hops += 1;
    if now.wrapping_sub(app.scan.rate_at) >= 2000 * T_MS {
        app.scan.rate10 = app.scan.hops * 5;
        app.scan.hops = 0;
        app.scan.rate_at = now;
    }
}

pub(super) fn speed_name(app: &App) -> &'static str {
    SPEEDS[app.scan.speed as usize % SPEEDS.len()].2
}

pub(super) fn rate10(app: &App) -> u16 {
    app.scan.rate10
}

/// Scanning between channels: poll every main-loop pass, not every fifth.
pub(super) fn fast(app: &App) -> bool {
    app.mode == Mode::Scan && app.scan.phase == ScanPhase::Scanning
}

fn exit(app: &mut App, syst: &mut SYST) {
    app.mode = Mode::Standby;
    app.reset_key_idle();
    app.sync_watching_to_master(syst);
}

pub(super) fn poll(app: &mut App, syst: &mut SYST) {
    if app.mode != Mode::Scan {
        return;
    }
    let squelch_open = app.radio.signal_busy();

    match app.scan.phase {
        ScanPhase::Scanning => {
            let now = crate::hal::uptime::now32();
            let since = now.wrapping_sub(app.scan.wait_until);
            // The first scan step starts SCAN_START_MS ahead.
            if (since as i32) < 0 {
                return;
            }
            if app.scan.checks < 2 {
                let (quick, margin, _) = SPEEDS[app.scan.speed as usize % SPEEDS.len()];
                if since < (quick + app.scan.checks as u32 * RECHECK_MS) * T_MS {
                    return;
                }
                app.scan.checks += 1;
                let maybe = app.radio.rssi_maybe_signal(syst, margin);
                // Only the first reading teaches AUTO: right after a jump
                // between VHF and UHF it reads higher than the recheck, and
                // the floor has to match the reading the skip is decided on.
                if app.scan.checks == 1 {
                    app.radio.auto_scan_sample(syst);
                }
                if !maybe {
                    hop(app, syst);
                    return;
                }
            }
            if squelch_open {
                match app.scan.open_at {
                    None => {
                        app.scan.open_at = Some(now);
                        return;
                    }
                    Some(t) if now.wrapping_sub(t) < SCAN_CONFIRM_MS * T_MS => return,
                    _ => {}
                }
                match app.settings.scan_mode {
                    0 => {
                        app.scan.phase = ScanPhase::WaitTime;
                        app.scan.dwell_ticks = SCAN_LOST_TIME_TICKS;
                    }
                    2 => {
                        app.scan.phase = ScanPhase::Stop;
                        app.scan.dwell_ticks = SCAN_FIND_TIME_TICKS;
                    }
                    _ => {
                        app.scan.phase = ScanPhase::WaitLost;
                        app.scan.dwell_ticks = SCAN_LOST_TIME_TICKS;
                    }
                }
                return;
            }
            app.scan.open_at = None;
            if since >= SCAN_DWELL_MS * T_MS {
                hop(app, syst);
            }
        }
        // Fixed hold, then move on regardless of whether the carrier is
        // still present ("Time" mode).
        ScanPhase::WaitTime => {
            if app.scan.dwell_ticks > 0 {
                app.scan.dwell_ticks -= 1;
                return;
            }
            hop(app, syst);
        }
        // Pause indefinitely while carrier is present; once it drops, wait
        // out a grace period before resuming ("Carrier" mode).
        ScanPhase::WaitLost => {
            if squelch_open {
                app.scan.dwell_ticks = SCAN_LOST_TIME_TICKS;
            } else if app.scan.dwell_ticks > 0 {
                app.scan.dwell_ticks -= 1;
                if app.scan.dwell_ticks == 0 {
                    app.scan.phase = ScanPhase::WaitRecall;
                }
            }
        }
        ScanPhase::WaitRecall => hop(app, syst),
        // Found a signal in "Search" mode: hold briefly, then stop
        // scanning entirely.
        ScanPhase::Stop => {
            if app.scan.dwell_ticks > 0 {
                app.scan.dwell_ticks -= 1;
                return;
            }
            exit(app, syst);
        }
    }
}

pub(super) fn dispatch(app: &mut App, syst: &mut SYST, ev: KeyEvent) {
    match (ev.kind, ev.key) {
        (KeyEventKind::Single, KeyId::Up) => {
            app.scan.up = true;
            hop(app, syst);
        }
        (KeyEventKind::Single, KeyId::Down) => {
            app.scan.up = false;
            hop(app, syst);
        }
        (KeyEventKind::Single, KeyId::Vm) => {
            app.scan.speed = (app.scan.speed + 1) % SPEEDS.len() as u8;
        }
        // The Search (green) key stops the scan, then does its BND-SH function,
        // unless that is Scan, which would only start it again.
        (KeyEventKind::Single, KeyId::Band) => {
            exit(app, syst);
            let func = keyfn::from_u8(app.settings.band_short);
            if func != keyfn::KeyFunction::Scan {
                keyfn::invoke(app, syst, func);
            }
        }
        (KeyEventKind::Long, KeyId::Pound)
        | (KeyEventKind::Single, KeyId::Exit)
        | (KeyEventKind::Long, KeyId::Exit) => exit(app, syst),
        _ => {}
    }
}

pub(super) fn direction_up(app: &App) -> bool {
    app.scan.up
}
