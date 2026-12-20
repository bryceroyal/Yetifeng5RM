//! Priority channel watch (SETTINGS > RADIO > PRI).
//!
//! On the main screen, while the squelch is closed, the receiver takes a
//! quick look at the priority channel every 3 s. A signal there switches the
//! master side to it, and once it has been quiet for 5 s the side goes back
//! to what it was on. A key press while on the priority channel keeps it.
//! Scanning visits the priority channel every 2 s too (`scan::hop`).

use cortex_m::peripheral::SYST;

use super::{scan, side, App, ChVfoMode, Mode};
use crate::hal::delay;

/// 10 ms ticks between looks, and of quiet before going back. A look
/// retunes, which restarts AUTO squelch's 2 s learning window, so looks are
/// further apart than that window.
const LOOK_TICKS: u16 = 300;
const HOLD_TICKS: u16 = 500;
/// After retuning: the first reading (the scan's MED quick check), then a
/// second to confirm, since a band switch can leave the first unsettled.
const SETTLE_MS: u32 = 25;
const RECHECK_MS: u32 = 10;

pub(super) struct PriState {
    look: u16,
    hold: u16,
    /// The master side as it was before a jump to the priority channel.
    saved: Option<side::Side>,
}

impl PriState {
    pub(super) const fn new() -> Self {
        PriState { look: LOOK_TICKS, hold: 0, saved: None }
    }
}

/// The priority channel, if one is set and still programmed.
pub(super) fn channel(app: &mut App) -> Option<u16> {
    let num = crate::flash_map::priority_channel(&app.settings)?;
    (!app.storage.is_channel_empty(num)).then_some(num)
}

/// Whether the master side is on channel `num`.
pub(super) fn master_on(app: &App, num: u16) -> bool {
    let s = &app.sides[app.master];
    s.vfo_chan == ChVfoMode::Channel && s.channel_num == num
}

/// A key was pressed: stay wherever the side is now.
pub(super) fn keep(app: &mut App) {
    app.pri.saved = None;
}

/// Every 10 ms from the main loop.
#[inline(never)]
pub(super) fn poll(app: &mut App, syst: &mut SYST, signal: bool) {
    if app.pri.saved.is_some() {
        if signal || app.transmitting {
            app.pri.hold = HOLD_TICKS;
        } else if app.pri.hold > 0 {
            app.pri.hold -= 1;
        } else if let Some(s) = app.pri.saved.take() {
            app.sides[app.master] = s;
            app.sync_watching_to_master(syst);
            app.pri.look = LOOK_TICKS;
        }
        return;
    }
    if app.mode != Mode::Standby
        || app.transmitting
        || signal
        || app.dual_standby
        || app.radio.is_monitor()
        || app.watching != app.master
    {
        app.pri.look = LOOK_TICKS;
        return;
    }
    if app.pri.look > 0 {
        app.pri.look -= 1;
        return;
    }
    // Power save naps most of the time: a look that falls due during a nap
    // waits for the receiver's next wake-up instead of starting the count
    // again (which kept it from ever happening).
    if app.ps_asleep {
        return;
    }
    app.pri.look = LOOK_TICKS;
    let Some(num) = channel(app) else { return };
    if master_on(app, num) {
        return;
    }

    // Tune the master side to the priority channel for a moment. AUTO
    // squelch starts from the scan's learned floor for that frequency, and
    // gets the current channel's floor back afterwards.
    let floor = app.radio.auto_floor();
    let mut pri = app.sides[app.master].clone();
    let ch = app.storage.read_channel(num);
    pri.load_channel(num, &ch);
    let orig = core::mem::replace(&mut app.sides[app.master], pri);
    scan::seed_floor(app);
    app.apply_watching_to_radio(syst);
    delay::ms(syst, SETTLE_MS);
    let found = app.radio.rssi_maybe_signal(syst, 0) && {
        delay::ms(syst, RECHECK_MS);
        app.radio.rssi_maybe_signal(syst, 0)
    };
    if found {
        app.pri.saved = Some(orig);
        app.pri.hold = HOLD_TICKS;
    } else {
        app.sides[app.master] = orig;
        app.radio.auto_seed = floor;
        app.apply_watching_to_radio(syst);
    }
}
