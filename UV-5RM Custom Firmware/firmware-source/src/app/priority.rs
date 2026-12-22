//! Watch Priority (SETTINGS > RADIO > WATCH PRIORITY).
//!
//! On the main screen, while the squelch is closed, the receiver takes a
//! quick look at the priority channel every second. A signal there switches
//! the selected side to it, and once it has been quiet for 5 s the side goes
//! back to what it was on. A key press while on the priority channel keeps
//! it. With dual watch on, the looks happen while the selected side is being
//! watched, so three channels are watched; dual watch keeps alternating while
//! a priority signal is held. Scanning visits the priority channel every 2 s
//! too (`scan::hop`).

use cortex_m::peripheral::SYST;

use super::{side, App, ChVfoMode, Mode};
use crate::hal::delay;

/// 10 ms ticks between looks, and of quiet before going back. AUTO squelch
/// keeps each frequency's floor across the retunes, so a look costs only
/// its ~35 ms and only happens with the squelch closed.
const LOOK_TICKS: u16 = 100;
const HOLD_TICKS: u16 = 500;
/// After retuning: readings at 20 and 30 ms, the only window where the
/// noise reading tells a carrier from band noise (by 50 ms a -73 dBm
/// repeater reads like noise). The level alone passed on 2 m noise and
/// kept jumping the main screen to an idle priority channel.
const SETTLE_MS: u32 = 20;
const RECHECK_MS: u32 = 10;
/// A carrier must then decode the channel's receive tone within this
/// (CTCSS matched in a median 138 ms on real traffic), so another group
/// on the same frequency doesn't take the screen either.
const TONE_MS: u32 = 300;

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
    let on_master = app.watching == app.master;
    if app.pri.saved.is_some() {
        // With dual watch the other side's traffic doesn't hold priority.
        if (signal && on_master) || app.transmitting {
            app.pri.hold = HOLD_TICKS;
        } else if app.pri.hold > 0 {
            app.pri.hold -= 1;
        } else if let Some(s) = app.pri.saved.take() {
            app.sides[app.master] = s;
            // Dual watch may be on the other side: retune only if listening
            // to this one, so a call there isn't cut off.
            if on_master {
                app.apply_watching_to_radio(syst);
            }
            app.pri.look = LOOK_TICKS;
        }
        return;
    }
    if app.mode != Mode::Standby
        || app.transmitting
        || signal
        || app.radio.is_monitor()
    {
        app.pri.look = LOOK_TICKS;
        return;
    }
    if app.pri.look > 0 {
        app.pri.look -= 1;
        return;
    }
    // A look that falls due during a power-save nap waits for the next
    // wake-up, and with dual watch on the other side, for the selected side
    // to come round again (restarting the count kept it from ever happening).
    if app.ps_asleep || !on_master {
        return;
    }
    app.pri.look = LOOK_TICKS;
    let Some(num) = channel(app) else { return };
    if master_on(app, num) {
        return;
    }

    // Tune the master side to the priority channel for a moment (AUTO
    // squelch keeps each frequency's learned floor across the retunes).
    let mut pri = app.sides[app.master].clone();
    let ch = app.storage.read_channel(num);
    pri.load_channel(num, &ch);
    let orig = core::mem::replace(&mut app.sides[app.master], pri);
    app.apply_watching_to_radio(syst);
    delay::ms(syst, SETTLE_MS);
    let first = app.radio.rssi_maybe_signal(syst, 0);
    let quiet = first && app.radio.noise_says_carrier(syst);
    let found = first && {
        delay::ms(syst, RECHECK_MS);
        app.radio.rssi_maybe_signal(syst, 0) && (quiet || app.radio.noise_says_carrier(syst))
    } && app.radio.tone_within(syst, TONE_MS);
    if found {
        app.pri.saved = Some(orig);
        app.pri.hold = HOLD_TICKS;
    } else {
        app.sides[app.master] = orig;
        app.apply_watching_to_radio(syst);
    }
}
