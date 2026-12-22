use super::{icons, TextBuf, SCREEN_H, SCREEN_W};
use crate::app::{self, ChannelDisplayMode};
use crate::device::radio::{Modulation, Power, SubAudio};
use super::{put_0, put_dec, put_num, Sink};
use super::font::{Font as MonoFont, FONT_5X8, FONT_6X10, FONT_9X18};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::theme;
use super::rx_meter;

use theme::BLACK as BG;
use theme::TEXT as FG;
use theme::BRIGHT as ACCENT;
use theme::BLACK as STATUS_BG;
use theme::BRIGHT as AMBER;
use theme::ALERT as ALERT;
// The RX indicator.
use theme::BRIGHT as GREEN;
// Battery bars.
use theme::GREEN as PGREEN;
use theme::GRAY as GRAY;
use theme::DIM as DIM;
use theme::LINE as HAIR;
use theme::SECOND as SLAVE;
// The selected side is drawn inverted.
use theme::SELECT_TEXT as INK;

/// Background and text colour for side `i`.
fn side_colors(app: &app::App, i: usize) -> (Rgb565, Option<Rgb565>) {
    if i == app.master_index() {
        (theme::SELECT_BG(), Some(INK()))
    } else {
        (BG(), None)
    }
}

const MARGIN: i32 = 6;
const RIGHT_MARGIN: i32 = 6;
const STRIPE_W: i32 = 3;

const STATUS_HEIGHT: i32 = 12;
// The selected side's band is tall, the other side's compact; see `layout`.
const ROW1_H: i32 = 12;
const BAND_BIG: i32 = 60;
const BAND_SMALL: i32 = 32;
const BAND_TOP0: i32 = STATUS_HEIGHT + 1;

const METER_RULE_Y: i32 = rx_meter::RULE_Y;
const METER_TOP: i32 = rx_meter::TOP;
const METER_H: i32 = rx_meter::H;
const _: () = assert!(METER_RULE_Y == BAND_TOP0 + BAND_BIG + 1 + BAND_SMALL);

const TINY_W: i32 = FONT_5X8.character_size.width as i32;
const SMALL_W: i32 = FONT_6X10.character_size.width as i32;
const BIG_W: i32 = FONT_9X18.character_size.width as i32;

const CONTENT_X: i32 = STRIPE_W;
const LABEL_X: i32 = MARGIN + 22;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Snapshot {
    is_transmitting: bool,
    power_save: bool,
    /// Bit 0 dual watch, bit 1 Watch Priority.
    watch: u8,
    vox: bool,
    key_locked: bool,
    master_index: usize,
    dtmf_dial_active: bool,
    dtmf_dial_len: usize,
    channel_input_len: usize,
    freq_input_len: usize,
    tx_prohibited: bool,
    no_channels_notice: bool,
    sides: [SideSnapshot; 2],
}

pub(super) struct Cache {
    structural: Option<Snapshot>,
    battery: Option<(u8, u16)>,
    rx_status: [Option<RxStatusState>; 2],
    timer: Option<(bool, u32)>,
    meter: Option<MeterState>,
}

impl Cache {
    pub fn new() -> Self {
        Cache {
            structural: None,
            battery: None,
            rx_status: [None, None],
            timer: None,
            meter: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum RxStatusText {
    None,
    Rx,
    Tx,
    LastSignal,
}

#[derive(Clone, Copy, PartialEq)]
struct RxStatusState {
    text: RxStatusText,
    master: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct MeterState {
    tx: bool,
    level: u8,
    live: bool,
    dbm: Option<i32>,
    s_number: u8,
    over_s9: i32,
    side: Option<u8>,
    /// Squelch on the bar, in dBm (0 = none): where it opens, and AUTO's
    /// noise floor.
    sq_open: i16,
    sq_floor: i16,
}

#[derive(Clone, Copy, PartialEq)]
struct SideSnapshot {
    step: u32,
    freq_hz: u32,
    is_channel_mode: bool,
    channel_num: u16,
    modulation: Modulation,
    power: Power,
    subaudio_tx: SubAudio,
    subaudio_rx: SubAudio,
    offset_hz: u32,
    freq_dir: u8,
    wide_band: bool,
    reversed: bool,
}

impl Snapshot {
    fn overlay_active(&self) -> bool {
        self.tx_prohibited || self.no_channels_notice
    }

    fn flags(&self) -> (bool, bool, u8, bool, bool) {
        (
            self.is_transmitting,
            self.power_save,
            self.watch,
            self.vox,
            self.key_locked,
        )
    }

    fn capture(app: &app::App) -> Self {
        let is_transmitting = app.is_transmitting();
        let master_index = app.master_index();
        let side = |i: usize| -> SideSnapshot {
            let transmitting_here = is_transmitting && i == master_index;
            let freq_hz = if transmitting_here {
                app.side_tx_freq_hz(i)
            } else {
                app.side_freq_hz(i)
            };
            SideSnapshot {
                freq_hz,
                is_channel_mode: app.side_is_channel_mode(i),
                channel_num: app.side_channel_num(i),
                modulation: app.side_modulation(i),
                power: app.side_power(i),
                subaudio_tx: app.side_subaudio_tx(i),
                subaudio_rx: app.side_subaudio_rx(i),
                offset_hz: app.side_offset_hz(i),
                freq_dir: app.side_freq_dir(i),
                wide_band: app.side_wide_band(i),
                reversed: app.side_reversed(i),
                step: app.side_step_deci_hz(i),
            }
        };
        Snapshot {
            is_transmitting,
            power_save: app.power_save_active(),
            watch: app.dual_standby_enabled() as u8 | (app.watch_priority_on() as u8) << 1,
            vox: app.vox_enabled(),
            key_locked: app.is_key_locked(),
            master_index,
            dtmf_dial_active: app.dtmf_dial_active(),
            dtmf_dial_len: app.dtmf_dial_len(),
            channel_input_len: app.channel_input_len(),
            freq_input_len: app.freq_input_len(),
            tx_prohibited: app.tx_prohibited(),
            no_channels_notice: app.no_channels_notice(),
            sides: [side(0), side(1)],
        }
    }
}

fn fill<D>(lcd: &mut D, x: i32, y: i32, w: i32, h: i32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    if w <= 0 || h <= 0 {
        return;
    }
    lcd.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)), color).ok();
}

fn text<D>(
    lcd: &mut D,
    s: &str,
    font: &MonoFont,
    x: i32,
    baseline: i32,
    color: Rgb565,
) where
    D: DrawTarget<Color = Rgb565>,
{
    super::font::text(lcd, s, x, baseline, font, color, None);
}

fn text_right<D>(
    lcd: &mut D,
    s: &str,
    font: &MonoFont,
    baseline: i32,
    color: Rgb565,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let w = s.len() as i32 * font.character_size.width as i32;
    text(lcd, s, font, SCREEN_W - RIGHT_MARGIN - w, baseline, color);
}

/// Whether side `i` is drawn compact (it isn't the selected side).
fn compact(app: &app::App, i: usize) -> bool {
    i != app.master_index()
}

fn band_h(master: usize, i: usize) -> i32 {
    if i == master { BAND_BIG } else { BAND_SMALL }
}

fn band_top(master: usize, i: usize) -> i32 {
    if i == 0 { BAND_TOP0 } else { BAND_TOP0 + band_h(master, 0) + 1 }
}

fn full_redraw<D>(lcd: &mut D, app: &app::App, snap: &Snapshot)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, 0, 0, SCREEN_W, SCREEN_H, BG());
    fill(lcd, 0, 0, SCREEN_W, STATUS_HEIGHT, STATUS_BG());
    fill(lcd, 0, STATUS_HEIGHT, SCREEN_W, 1, ACCENT());
    fill(lcd, 0, band_top(snap.master_index, 1) - 1, SCREEN_W, 1, HAIR());
    fill(lcd, MARGIN, METER_RULE_Y, SCREEN_W - 2 * MARGIN, 1, HAIR());

    draw_flags(lcd, app);
    for i in 0..2 {
        let top = band_top(snap.master_index, i);
        draw_stripe(lcd, snap, i);
        draw_row1(lcd, app, i, top);
        draw_row2(lcd, app, i, top);
        draw_row3(lcd, app, i, top);
    }

    if app.tx_prohibited() {
        draw_overlay(lcd, "TX PROHIBITED", ALERT());
    } else if app.no_channels_notice() {
        draw_overlay(lcd, "NO CHANNELS", AMBER());
    }
}

pub(crate) fn draw_standby<D>(lcd: &mut D, app: &app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let snap = Snapshot::capture(app);

    let overlay_active = snap.overlay_active();
    let prev_overlay_active = cache
        .structural
        .as_ref()
        .map(|p| p.overlay_active())
        .unwrap_or(false);
    let overlay_content_changed = cache.structural.as_ref().map_or(true, |p| {
        p.tx_prohibited != snap.tx_prohibited
            || p.no_channels_notice != snap.no_channels_notice
    });
    let first_frame = cache.structural.is_none();
    // Switching sides changes both bands' sizes.
    let master_moved = cache.structural.as_ref().map_or(false, |p| p.master_index != snap.master_index);

    let did_full_redraw = if overlay_active {
        first_frame || !prev_overlay_active || overlay_content_changed
    } else {
        first_frame || prev_overlay_active || master_moved
    };

    if did_full_redraw {
        full_redraw(lcd, app, &snap);
    } else if !overlay_active {
        let prev = cache.structural.as_ref().unwrap(); // Some, since !first_frame here

        let master_changed = prev.master_index != snap.master_index;

        if prev.flags() != snap.flags() {
            draw_flags(lcd, app);
        }
        // The TX or RX timer in the status corner, once a second.
        let timer = app.talk_timer();
        if timer != cache.timer {
            cache.timer = timer;
            if prev.flags() == snap.flags() {
                draw_flags(lcd, app);
            }
        }

        for i in 0..2usize {
            let top = band_top(snap.master_index, i);
            let p = &prev.sides[i];
            let s = &snap.sides[i];
            let is_master = i == snap.master_index;
            let p_tx_here = prev.is_transmitting && i == prev.master_index;
            let s_tx_here = snap.is_transmitting && i == snap.master_index;

            if master_changed || p_tx_here != s_tx_here {
                draw_stripe(lcd, &snap, i);
            }

            let row1_input_changed = if is_master {
                prev.channel_input_len != snap.channel_input_len
            } else {
                prev.dtmf_dial_active != snap.dtmf_dial_active
            };
            if master_changed
                || row1_input_changed
                || (p.is_channel_mode, p.channel_num)
                    != (s.is_channel_mode, s.channel_num)
            {
                draw_row1(lcd, app, i, top);
            }

            let row2_input_changed = if is_master {
                prev.freq_input_len != snap.freq_input_len
            } else {
                prev.dtmf_dial_active != snap.dtmf_dial_active
                    || (snap.dtmf_dial_active
                        && prev.dtmf_dial_len != snap.dtmf_dial_len)
            };
            if master_changed
                || row2_input_changed
                || p.freq_hz != s.freq_hz
                || p.modulation != s.modulation
                || (p.is_channel_mode, p.channel_num)
                    != (s.is_channel_mode, s.channel_num)
            {
                draw_row2(lcd, app, i, top);
            }

            let row3_input_changed =
                !is_master && prev.dtmf_dial_active != snap.dtmf_dial_active;
            if master_changed
                || row3_input_changed
                || p_tx_here != s_tx_here
                || p.step != s.step
                || (
                    p.modulation,
                    p.power,
                    p.subaudio_tx,
                    p.subaudio_rx,
                    p.offset_hz,
                    p.freq_dir,
                    p.wide_band,
                    p.reversed,
                ) != (
                    s.modulation,
                    s.power,
                    s.subaudio_tx,
                    s.subaudio_rx,
                    s.offset_hz,
                    s.freq_dir,
                    s.wide_band,
                    s.reversed,
                )
            {
                draw_row3(lcd, app, i, top);
            }
        }
    }
    // else: overlay_active and unchanged from last tick -- already fully
    // painted, nothing structural to touch.

    cache.structural = Some(snap);

    draw_battery(lcd, app, &mut cache.battery, did_full_redraw);
    for i in 0..2usize {
        draw_rx_status(
            lcd,
            app,
            i,
            band_top(app.master_index(), i),
            &mut cache.rx_status[i],
            did_full_redraw,
        );
    }
    draw_meter(lcd, app, &mut cache.meter, did_full_redraw);
}

fn draw_overlay<D>(lcd: &mut D, label: &str, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let width = label.len() as i32 * SMALL_W + 16;
    let x = (SCREEN_W - width) / 2;
    let y = SCREEN_H / 2 - 11;
    fill(lcd, x, y, width, 22, BG());
    icons::draw_outline(
        lcd,
        Point::new(x, y),
        Size::new(width as u32, 22),
        color,
    );
    text(
        lcd,
        label,
        &FONT_6X10,
        x + 8,
        y + FONT_6X10.baseline as i32 + 6,
        color,
    );
}

// status bar

const FLAGS_W: i32 = 100;

fn draw_flags<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, 0, 0, FLAGS_W, STATUS_HEIGHT, STATUS_BG());
    let baseline = FONT_5X8.baseline as i32 + 2;
    let mut x = 4;

    if let Some((tx, secs)) = app.talk_timer() {
        render_timer(lcd, secs, if tx { ALERT() } else { ACCENT() });
        x += 5 * SMALL_W + 5;
    } else {
        if app.power_save_active() {
            text(lcd, "PS", &FONT_5X8, x, baseline, DIM());
            x += 3 * TINY_W;
        }
        // Dual watch "DW" and Watch Priority "WP" share their W: "DW", " WP"
        // or "DWP", with the W always in the same place.
        let (dw, wp) = (app.dual_standby_enabled(), app.watch_priority_on());
        if dw || wp {
            let label = match (dw, wp) {
                (true, true) => "DWP",
                (true, false) => "DW",
                _ => " WP",
            };
            text(lcd, label, &FONT_5X8, x, baseline, ACCENT());
            x += 4 * TINY_W;
        }
    }
    if app.vox_enabled() {
        text(lcd, "VOX", &FONT_5X8, x, baseline, AMBER());
        x += 4 * TINY_W;
    }
    if app.is_key_locked() {
        icons::draw_padlock(lcd, x, 2, AMBER());
    }
    let short = app.chan_mode_short();
    text(
        lcd,
        short,
        &FONT_5X8,
        FLAGS_W - short.len() as i32 * TINY_W - 2,
        baseline,
        ACCENT(),
    );
}

fn render_timer<D>(lcd: &mut D, secs: u32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let secs = secs.min(99 * 60 + 59);
    let mut buf: TextBuf<8> = TextBuf::new();
    put_0(&mut buf, (secs / 60) as u32, 2);
    buf.write_str(":").ok();
    put_0(&mut buf, (secs % 60) as u32, 2);
    text(
        lcd,
        buf.as_str(),
        &FONT_6X10,
        4,
        FONT_6X10.baseline as i32 + 2,
        color,
    );
}

fn draw_battery<D>(
    lcd: &mut D,
    app: &app::App,
    last: &mut Option<(u8, u16)>,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let state = (app.battery_bars(), app.battery_voltage_cv());
    if !force && *last == Some(state) {
        return;
    }
    let (bars, cv) = state;
    let icon_x = SCREEN_W - RIGHT_MARGIN - icons::BATTERY_W;
    let mut volts: TextBuf<8> = TextBuf::new();
    put_dec(&mut volts, (cv / 100) as u32);
    volts.write_str(".").ok();
    put_0(&mut volts, (cv % 100) as u32, 2);
    volts.write_str("V").ok();
    let volts = volts.as_str();
    // A change in width (10.00V) or a forced redraw clears the strip; else
    // only what changed is drawn over, in place, so nothing flickers.
    let (old_bars, old_cv) = last.unwrap_or((u8::MAX, u16::MAX));
    let full = force || last.is_none() || (old_cv >= 1000) != (cv >= 1000);
    if full {
        fill(lcd, FLAGS_W, 0, SCREEN_W - FLAGS_W, STATUS_HEIGHT, STATUS_BG());
    }
    *last = Some(state);
    if full || old_cv != cv {
        super::font::text(
            lcd,
            volts,
            icon_x - 4 - volts.len() as i32 * TINY_W,
            FONT_5X8.baseline as i32 + 2,
            &FONT_5X8,
            GRAY(),
            Some(STATUS_BG()),
        );
    }
    if full || old_bars != bars {
        if !full {
            fill(lcd, icon_x, 0, icons::BATTERY_W, STATUS_HEIGHT, STATUS_BG());
        }
        let charge = match bars {
            0 | 1 => ALERT(),
            _ => PGREEN(),
        };
        icons::draw_battery(lcd, icon_x, 1, bars, DIM(), charge);
    }
}

// bands

fn draw_stripe<D>(lcd: &mut D, snap: &Snapshot, i: usize)
where
    D: DrawTarget<Color = Rgb565>,
{
    let master = i == snap.master_index;
    let color = if snap.is_transmitting && master {
        ALERT()
    } else if master {
        ACCENT()
    } else {
        HAIR()
    };
    let m = snap.master_index;
    fill(lcd, 0, band_top(m, i), STRIPE_W, band_h(m, i), color);
}

fn draw_rx_status<D>(
    lcd: &mut D,
    app: &app::App,
    i: usize,
    top: i32,
    last: &mut Option<RxStatusState>,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let is_master = i == app.master_index();
    let is_watching = i == app.watching_index();
    let transmitting_here = app.is_transmitting() && is_master;

    let text_kind = if transmitting_here {
        RxStatusText::Tx
    } else if is_watching && (app.is_monitor() || app.rx_heard()) {
        if app.rx_blink_on() {
            RxStatusText::Rx
        } else {
            RxStatusText::None
        }
    } else if app.last_signal_side() == Some(i) {
        RxStatusText::LastSignal
    } else {
        RxStatusText::None
    };

    let state = RxStatusState { text: text_kind, master: is_master };
    if !force && *last == Some(state) {
        return;
    }
    *last = Some(state);

    let (bg, ink) = side_colors(app, i);
    fill(lcd, CONTENT_X, top, LABEL_X - CONTENT_X, ROW1_H, bg);
    let (label, color) = match text_kind {
        // A badge in the warning colour, so TX shows on any side colour.
        RxStatusText::Tx => {
            fill(lcd, MARGIN - 2, top + 1, 2 * SMALL_W + 3, ROW1_H - 1, ALERT());
            ("TX", BG())
        }
        RxStatusText::Rx => ("RX", ink.unwrap_or(GREEN())),
        RxStatusText::LastSignal => (">>", ink.unwrap_or(AMBER())),
        RxStatusText::None => return,
    };
    text(
        lcd,
        label,
        &FONT_6X10,
        MARGIN,
        top + FONT_6X10.baseline as i32 + 2,
        color,
    );
}

/// Where things go in a band: the selected side's (60 high) or the compact
/// other side's (32 high). Relative to the band's top; x absolute.
struct Layout {
    /// Frequency: right-aligned in the top right, 7-segment at `scale`.
    freq_x: i32,
    freq_h: i32,
    scale: i32,
    /// The name, left, below the status and label.
    name_y: i32,
    name_h: i32,
    /// The mode line along the bottom.
    mode_y: i32,
    mode_h: i32,
}

fn layout(app: &app::App, i: usize) -> Layout {
    if compact(app, i) {
        Layout { freq_x: 86, freq_h: 18, scale: 2, name_y: ROW1_H, name_h: 10, mode_y: 22, mode_h: 10 }
    } else {
        Layout { freq_x: 54, freq_h: 26, scale: 3, name_y: 26, name_h: 22, mode_y: 48, mode_h: 12 }
    }
}

/// Row 1: the channel label, top left (the RX/TX status is left of it).
fn draw_row1<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let (bg, ink) = side_colors(app, i);
    let l = layout(app, i);
    fill(lcd, LABEL_X, top, l.freq_x - LABEL_X, ROW1_H, bg);
    let is_master = i == app.master_index();
    let baseline = top + FONT_6X10.baseline as i32 + 2;

    if !is_master && app.dtmf_dial_active() {
        return;
    }
    if is_master && app.channel_input_len() > 0 {
        draw_channel_number_input(lcd, app, baseline, ink.unwrap_or(AMBER()));
        return;
    }

    let mut label: TextBuf<8> = TextBuf::new();
    if app.side_is_channel_mode(i) {
        label.write_str("M").ok();
        put_0(&mut label, (app.side_channel_num(i) + 1) as u32, 3);
    } else {
        label.write_str("VFO").ok();
    }
    text(lcd, label.as_str(), &FONT_6X10, LABEL_X, baseline, ink.unwrap_or(DIM()));
}

/// Row 2: the frequency (top right) and the name (left, below the label).
fn draw_row2<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let (bg, ink) = side_colors(app, i);
    let l = layout(app, i);
    fill(lcd, l.freq_x, top, SCREEN_W - l.freq_x, l.freq_h, bg);
    // Everything left of the frequency from under the status and label down
    // to the name's bottom.
    fill(lcd, CONTENT_X, top + ROW1_H, l.freq_x - CONTENT_X, l.name_y + l.name_h - ROW1_H, bg);
    if l.name_y >= l.freq_h {
        // Below the frequency the name has the full width.
        fill(lcd, l.freq_x, top + l.name_y, SCREEN_W - l.freq_x, l.name_h, bg);
    }
    let is_master = i == app.master_index();
    let transmitting_here = app.is_transmitting() && is_master;
    let freq_base = top + 1 + 8 * l.scale;
    let fg = ink.unwrap_or(SLAVE());

    if !is_master && app.dtmf_dial_active() {
        draw_dtmf_dial_input(lcd, app, top + l.name_y + FONT_6X10.baseline as i32 + 1);
        return;
    }

    let mode = app.channel_display_mode();
    if is_master && app.freq_input_len() > 0 {
        draw_freq_input(lcd, app, freq_base, ink.unwrap_or(AMBER()), bg, l.scale);
    } else if mode != ChannelDisplayMode::Name || !app.side_is_channel_mode(i) {
        let freq_hz = if transmitting_here { app.side_tx_freq_hz(i) } else { app.side_freq_hz(i) };
        draw_frequency(lcd, freq_hz, freq_base, fg, bg, l.scale);
        draw_mode_tuck(lcd, app.side_modulation(i), freq_base, l.scale, ink.unwrap_or(DIM()), bg);
    }

    if !shows_name(app, i) {
        if !compact(app, i) {
            draw_info(lcd, app, i, top, bg, ink);
        }
        return;
    }
    let name = app.side_name_str(i);
    {
        // The large font when the name fits the space, else the medium one.
        let room = if l.name_y >= l.freq_h { SCREEN_W - RIGHT_MARGIN } else { l.freq_x - 2 } - MARGIN;
        let font = if l.name_h >= 18 && name.len() as i32 * BIG_W <= room { &FONT_9X18 } else { &FONT_6X10 };
        let fits = (room / font.character_size.width as i32) as usize;
        let baseline = top + l.name_y + (l.name_h - font.character_size.height as i32) / 2 + font.baseline as i32;
        // get() rather than slicing: no panic path (names are ASCII anyway).
        text(lcd, name.get(..fits).unwrap_or(name), font, MARGIN, baseline, fg);
    }
}

fn shows_name(app: &app::App, i: usize) -> bool {
    app.channel_display_mode() != ChannelDisplayMode::Frequency
        && app.side_is_channel_mode(i)
        && !app.side_name_str(i).is_empty()
}

/// Amateur and service bands by frequency (kHz), for the selected side's
/// middle when it shows no name.
const BANDS: [(u32, u32, &str); 9] = [
    (88_000, 108_000, "FM BC"),
    (108_000, 137_000, "AIR"),
    (144_000, 148_000, "2M"),
    (162_400, 162_551, "WX"),
    (222_000, 225_000, "1.25M"),
    (420_000, 450_000, "70CM"),
    (462_550, 462_726, "GMRS"),
    (467_550, 467_726, "GMRS"),
    (446_000, 446_200, "PMR446"),
];

/// The selected side's middle when it shows no name: band and step on the
/// left, the transmit frequency on the right when it differs, and the tones
/// and offset below.
fn draw_info<D>(lcd: &mut D, app: &app::App, i: usize, top: i32, bg: Rgb565, ink: Option<Rgb565>)
where
    D: DrawTarget<Color = Rgb565>,
{
    let y = top + 26;
    fill(lcd, CONTENT_X, y, SCREEN_W - CONTENT_X, 22, bg);
    let dim = ink.unwrap_or(DIM());
    let fg = ink.unwrap_or(FG());
    let rx = app.side_freq_hz(i);
    let khz = rx / 1000;
    let mut line: TextBuf<24> = TextBuf::new();
    // Later entries are wider ranges, so the first match is the narrowest.
    if let Some(&(_, _, name)) = BANDS.iter().find(|&&(lo, hi, _)| (lo..hi).contains(&khz)) {
        line.write_str(name).ok();
        line.write_str(" ").ok();
    }
    // Step: "2.5K", "12.5K", "25K".
    let hz = app.side_step_deci_hz(i) / 10;
    put_dec(&mut line, hz / 1000);
    if hz % 1000 != 0 {
        line.write_str(".").ok();
        let mut f = hz % 1000;
        while f % 10 == 0 {
            f /= 10;
        }
        put_dec(&mut line, f);
    }
    line.write_str("K").ok();
    let base1 = y + 1 + FONT_6X10.baseline as i32;
    text(lcd, line.as_str(), &FONT_6X10, MARGIN, base1, dim);

    let tx = app.side_tx_freq_hz(i);
    if tx != rx && app.side_offset_hz(i) != 0 {
        let mut t: TextBuf<12> = TextBuf::new();
        t.write_str("TX ").ok();
        put_mhz(&mut t, tx);
        text_right(lcd, t.as_str(), &FONT_6X10, base1, fg);
    }

    // Tones: "T 100.0", "R D754N"; and the offset, right.
    let mut tones: TextBuf<24> = TextBuf::new();
    for (lab, sa) in [("T ", app.side_subaudio_tx(i)), ("R ", app.side_subaudio_rx(i))] {
        if sa == SubAudio::None {
            continue;
        }
        if tones.as_str().len() > 0 {
            tones.write_str(" ").ok();
        }
        tones.write_str(lab).ok();
        put_tone(&mut tones, sa);
    }
    let base2 = y + 13 + FONT_5X8.baseline as i32;
    text(lcd, tones.as_str(), &FONT_5X8, MARGIN, base2, dim);
    let off = app.side_offset_hz(i);
    if off != 0 {
        let mut o: TextBuf<10> = TextBuf::new();
        o.write_str(if app.side_freq_dir(i) == 2 { "-" } else { "+" }).ok();
        put_mhz(&mut o, off);
        text_right(lcd, o.as_str(), &FONT_5X8, base2, dim);
    }
}

#[inline(never)]
fn put_mhz<const N: usize>(b: &mut TextBuf<N>, hz: u32) {
    put_dec(b, hz / 1_000_000);
    b.write_str(".").ok();
    put_0(b, hz / 1000 % 1000, 3);
}

/// Row 3: the mode line, bottom left.
fn draw_row3<D>(lcd: &mut D, app: &app::App, i: usize, top: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let (bg, ink) = side_colors(app, i);
    let l = layout(app, i);
    let y = top + l.mode_y;
    fill(lcd, CONTENT_X, y, SCREEN_W - CONTENT_X, l.mode_h, bg);
    if !compact(app, i) && !shows_name(app, i) {
        // Tones, offset and step show in the middle too.
        draw_info(lcd, app, i, top, bg, ink);
    }
    if i == app.master_index() || !app.dtmf_dial_active() {
        let tucked = mode_tucked(app, i);
        draw_mode_line(lcd, app, i, y + FONT_5X8.baseline as i32 + 2, ink, MARGIN, tucked);
    }
}

pub(crate) fn draw_frequency<D>(
    lcd: &mut D,
    freq_hz: u32,
    baseline_y: i32,
    color: Rgb565,
    bg: Rgb565,
    scale: i32,
) -> i32
where
    D: DrawTarget<Color = Rgb565>,
{
    let mhz = freq_hz / 1_000_000;
    let frac = (freq_hz % 1_000_000) / 10; // 5 fractional digits (kHz + 2 extra)

    let mut head: TextBuf<8> = TextBuf::new();
    put_num(&mut head, mhz, 3, b' ', 10);
    head.write_str(".").ok();
    put_0(&mut head, frac / 100, 3);
    let mut tail: TextBuf<4> = TextBuf::new();
    put_0(&mut tail, frac % 100, 2);

    // The last two digits top-aligned in the corner, 2 px after the others
    // and 2 px from the right edge: the small 7-segment size on the selected
    // side, the 6x10 font on the compact side.
    let head_w = super::font::seg7_width(head.as_str(), scale);
    let top = baseline_y - 8 * scale;
    let tail_w = if scale >= 3 { super::font::seg7_width(tail.as_str(), 2) } else { 2 * SMALL_W };
    let x = SCREEN_W - 2 - tail_w - 2 - head_w;
    let end = super::font::seg7(lcd, head.as_str(), x, top, scale, color, bg);
    if scale >= 3 {
        fill(lcd, end, top, 2, 16, bg);
        super::font::seg7(lcd, tail.as_str(), end + 2, top, 2, color, bg);
    } else {
        text(lcd, tail.as_str(), &FONT_6X10, end + 2, top + FONT_6X10.baseline as i32, color);
    }
    x
}

/// Mid-entry VFO frequency: `"xxx.x--"`
fn draw_freq_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32, color: Rgb565, bg: Rgb565, scale: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.freq_input_len();
    let mut buf: TextBuf<8> = TextBuf::new();
    for pos in 0..6usize {
        if pos == 3 {
            buf.write_str(".").ok();
        }
        if pos < len {
            put_dec(&mut buf, app.freq_input_digit(pos) as u32);
        } else {
            buf.write_str("-").ok();
        }
    }
    let w = super::font::seg7_width(buf.as_str(), scale);
    super::font::seg7(lcd, buf.as_str(), SCREEN_W - RIGHT_MARGIN - w, baseline_y - 8 * scale, scale, color, bg);
}

fn draw_channel_number_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.channel_input_len();
    let mut buf: TextBuf<8> = TextBuf::new();
    buf.write_str("M").ok();
    for pos in 0..3usize {
        if pos + len < 3 {
            buf.write_str("-").ok();
        } else {
            put_dec(&mut buf, app.freq_input_digit(pos + len - 3) as u32);
        }
    }
    text(lcd, buf.as_str(), &FONT_6X10, LABEL_X, baseline_y, color);
}

fn draw_dtmf_dial_input<D>(lcd: &mut D, app: &app::App, baseline_y: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    let len = app.dtmf_dial_len();
    let cap = app.dtmf_dial_capacity();
    let mut buf: TextBuf<17> = TextBuf::new();
    buf.write_str(">").ok();
    for pos in 0..cap {
        if pos < len {
            buf.write_str(super::ascii_str(&[dtmf_char(app.dtmf_dial_digit(pos)) as u8])).ok();
        } else {
            buf.write_str("-").ok();
        }
    }
    text(lcd, buf.as_str(), &FONT_6X10, MARGIN, baseline_y, AMBER());
}

fn tone_mode_label(tx: SubAudio, rx: SubAudio) -> &'static str {
    match (tx, rx) {
        (SubAudio::None, SubAudio::None) => "",
        (SubAudio::Ctcss(_), SubAudio::None) => "Tone",
        (SubAudio::Ctcss(t), SubAudio::Ctcss(r)) if t == r => "TSQL",
        (
            SubAudio::Dcs {
                code: tc,
                inverted: ti,
            },
            SubAudio::Dcs {
                code: rc,
                inverted: ri,
            },
        ) if tc == rc && ti == ri => "DTCS",
        (SubAudio::None, SubAudio::Dcs { .. }) => "DTCS-R",
        (SubAudio::None, SubAudio::Ctcss(_)) => "TSQL-R",
        _ => "Cross",
    }
}

/// Writes a tone's value ("100.0", or "D023N" for DCS) and returns its kind
/// ("PL" / "DCS"; "" for none).
pub(crate) fn put_tone(w: &mut dyn super::Sink, sa: SubAudio) -> &'static str {
    match sa {
        SubAudio::None => "",
        SubAudio::Ctcss(t) => {
            put_dec(w, t as u32 / 10);
            w.write_str(".").ok();
            put_dec(w, t as u32 % 10);
            "PL"
        }
        SubAudio::Dcs { code, inverted } => {
            w.write_str("D").ok();
            put_num(w, code as u32, 3, b'0', 8);
            w.write_str(if inverted { "I" } else { "N" }).ok();
            "DCS"
        }
    }
}

fn mod_label(m: Modulation) -> &'static str {
    match m {
        Modulation::Fm => "FM",
        Modulation::Am => "AM",
        Modulation::Usb => "USB",
        // Unreachable app-side (CW out of scope for this v1); kept only
        // because `Modulation` is shared with `drivers::fd6818b`.
        Modulation::Cw => "CW",
        Modulation::Cwf => "CWF",
    }
}

/// The mode tucked under the last two digits of a frequency, right-aligned
/// with them: the small tail digits leave 8 px free below them on the large
/// (scale 3) size and 7 px under the 6x10 tail of the compact one.
pub(crate) fn draw_mode_tuck<D>(lcd: &mut D, m: Modulation, freq_base: i32, scale: i32, fg: Rgb565, bg: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    let w = if scale >= 3 { 3 * TINY_W } else { 2 * SMALL_W };
    fill(lcd, SCREEN_W - 2 - w, freq_base - 7, w, 8, bg);
    let l = mod_label(m);
    text(lcd, l, &FONT_5X8, SCREEN_W - 2 - l.len() as i32 * TINY_W, freq_base - 1, fg);
}

/// Whether side `i` shows its mode under the frequency instead of on the
/// mode line: whenever the frequency is on screen.
fn mode_tucked(app: &app::App, i: usize) -> bool {
    app.channel_display_mode() != ChannelDisplayMode::Name || !app.side_is_channel_mode(i)
}

/// `short`: leave the mode out (it is tucked under the frequency).
fn draw_mode_line<D>(lcd: &mut D, app: &app::App, i: usize, baseline_y: i32, ink: Option<Rgb565>, x0: i32, short: bool)
where
    D: DrawTarget<Color = Rgb565>,
{
    let modulation = if short { "" } else { mod_label(app.side_modulation(i)) };
    let power = match app.side_power(i) {
        Power::Low => "LOW",
        Power::Mid => "MID",
        Power::High => "HIGH",
        Power::VeryLow => "VLOW",
    };
    let dir = if app.side_offset_hz(i) == 0 {
        ""
    } else {
        match app.side_freq_dir(i) {
            1 => "+",
            2 => "-",
            _ => "",
        }
    };

    let fields = [
        (modulation, DIM()),
        (power, FG()),
        (
            tone_mode_label(app.side_subaudio_tx(i), app.side_subaudio_rx(i)),
            ACCENT(),
        ),
        (dir, DIM()),
        (if app.side_wide_band(i) { "WIDE" } else { "NAR" }, DIM()),
        (if app.side_reversed(i) { "R" } else { "" }, ALERT()),
    ];

    let mut x = x0;
    for (field, color) in fields {
        if field.is_empty() {
            continue;
        }
        // Selected side: everything in ink except the red reverse flag.
        let color = match ink {
            Some(ink) if color != ALERT() => ink,
            _ => color,
        };
        text(lcd, field, &FONT_5X8, x, baseline_y, color);
        x += (field.len() as i32 + 1) * TINY_W;
    }
}

fn dtmf_char(v: u8) -> char {
    match v {
        0..=9 => (b'0' + v) as char,
        10..=13 => (b'A' + (v - 10)) as char,
        14 => '*',
        15 => '#',
        _ => '?',
    }
}

// bottom meter

use rx_meter::{SEG_PITCH, SEG_W, SEGS as S_METER_SEGS, BAR_X as S_METER_BAR_X};
const MIC_BAR_SEGS: u8 = 18;
const MIC_BAR_X: i32 = MARGIN + 22;

/// Segment `i` of a `total`-segment bar, coloured from the theme's meter
/// ramp (13 colours) stretched over the bar's length.
fn draw_seg<D>(lcd: &mut D, x: i32, base_y: i32, i: u8, total: u8)
where
    D: DrawTarget<Color = Rgb565>,
{
    let h = rx_meter::seg_h(i);
    let color = theme::meter(i as usize * 13 / total as usize);
    fill(
        lcd,
        x + i as i32 * SEG_PITCH,
        base_y - h + 1,
        SEG_W,
        h,
        color,
    );
}

fn draw_bar<D>(
    lcd: &mut D,
    x: i32,
    base_y: i32,
    level: u8,
    total: u8,
) where
    D: DrawTarget<Color = Rgb565>,
{
    for i in 0..total {
        if i < level {
            draw_seg(lcd, x, base_y, i, total);
        } else {
            let h = rx_meter::seg_h(i);
            fill(
                lcd,
                x + i as i32 * SEG_PITCH,
                base_y - h + 1,
                SEG_W,
                h,
                HAIR(),
            );
        }
    }
}

fn meter_state(app: &app::App) -> MeterState {
    if app.is_transmitting() {
        let level = ((app.mic_level() as u16 * MIC_BAR_SEGS as u16 + 127) / 255)
            .min(MIC_BAR_SEGS as u16) as u8;
        return MeterState {
            tx: true,
            level,
            live: true,
            dbm: None,
            s_number: 0,
            over_s9: 0,
            side: None,
            sq_open: 0,
            sq_floor: 0,
        };
    }

    let dual = app.dual_standby_enabled();
    let (sq_open, sq_floor) = app.squelch_marks_dbm();
    let mut m = if app.audio_open() {
        let dbm = app.rssi_dbm();
        MeterState {
            tx: false,
            level: app.s_meter_level(),
            live: true,
            dbm: Some(dbm),
            s_number: app.s_meter_s_number(),
            over_s9: app.s_meter_over_s9_dbm(),
            side: dual.then(|| app.watching_index() as u8),
            sq_open: 0,
            sq_floor: 0,
        }
    } else {
        let last = app.last_signal_peak();
        let mut m = rx_meter_state(last.map(|l| l.1), false);
        m.side = last.and_then(|l| dual.then_some(l.0 as u8));
        m
    };
    m.sq_open = sq_open;
    m.sq_floor = sq_floor;
    m
}

/// The receive meter (or, while transmitting, the mic bar) at the bottom of
/// the screen; the scan screen shows it too.
pub(crate) fn draw_meter<D>(
    lcd: &mut D,
    app: &app::App,
    last: &mut Option<MeterState>,
    force: bool,
) where
    D: DrawTarget<Color = Rgb565>,
{
    draw_meter_at(lcd, meter_state(app), last, force, METER_TOP);
}

/// A receive meter for `dbm` (None for no signal), live or as the last
/// signal heard: what apps draw through the API.
pub(crate) fn rx_meter_state(dbm: Option<i32>, live: bool) -> MeterState {
    MeterState {
        tx: false,
        level: dbm.map_or(0, rx_meter::level_of),
        live,
        dbm,
        s_number: if live { dbm.map_or(0, rx_meter::s_number_of) } else { 0 },
        over_s9: if live { dbm.map_or(0, rx_meter::over_s9_of) } else { 0 },
        side: None,
        sq_open: 0,
        sq_floor: 0,
    }
}

/// The squelch on the receive bar: a small marker above it where the
/// squelch opens, and with AUTO a line under it, dim up to the noise floor
/// and bright from there to the marker.
fn draw_squelch<D>(lcd: &mut D, top: i32, open: i16, floor: i16)
where
    D: DrawTarget<Color = Rgb565>,
{
    let x0 = S_METER_BAR_X;
    let w = S_METER_SEGS as i32 * SEG_PITCH;
    fill(lcd, x0 - 2, top, w + 4, 3, BG());
    fill(lcd, x0, top + METER_H - 1, w, 1, BG());
    if open == 0 {
        return;
    }
    let xo = x0 + rx_meter::x_of(open as i32);
    fill(lcd, xo - 2, top, 5, 1, ACCENT());
    fill(lcd, xo - 1, top + 1, 3, 1, ACCENT());
    fill(lcd, xo, top + 2, 1, 1, ACCENT());
    if floor != 0 {
        let xf = x0 + rx_meter::x_of(floor as i32);
        let y = top + METER_H - 1;
        fill(lcd, x0, y, xf - x0, 1, DIM());
        fill(lcd, xf, y, xo - xf + 1, 1, ACCENT());
    }
}

/// Draws the meter in the 14 px strip from `top`, redrawing only what
/// changed since `last`.
pub(crate) fn draw_meter_at<D>(
    lcd: &mut D,
    state: MeterState,
    last: &mut Option<MeterState>,
    force: bool,
    top: i32,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let prev = *last;
    if !force && prev == Some(state) {
        return;
    }
    *last = Some(state);

    let mode_changed = force || prev.map_or(true, |p| p.tx != state.tx);
    let text_changed = mode_changed
        || prev.map_or(true, |p| {
            (p.dbm, p.s_number, p.over_s9, p.live, p.side)
                != (
                    state.dbm,
                    state.s_number,
                    state.over_s9,
                    state.live,
                    state.side,
                )
        });
    let level_changed = mode_changed
        || prev
            .map_or(true, |p| (p.level, p.live) != (state.level, state.live));

    if mode_changed {
        fill(lcd, 0, top, SCREEN_W, METER_H, BG());
    }
    let base_y = rx_meter::BASE_Y - METER_TOP + top;
    let baseline = rx_meter::TEXT_TOP - METER_TOP + top + FONT_5X8.baseline as i32;

    if state.tx {
        if text_changed {
            fill(lcd, 0, top, MIC_BAR_X - 2, METER_H, BG());
            text(lcd, "MIC", &FONT_5X8, MARGIN, baseline, ALERT());
        }
        if level_changed {
            draw_bar(
                lcd,
                MIC_BAR_X,
                base_y,
                state.level,
                MIC_BAR_SEGS,
            );
        }
        return;
    }

    if text_changed {
        fill(lcd, 0, top, S_METER_BAR_X - 3, METER_H, BG());
        let mut line = [0u8; 20];
        let n = rx_meter::label(&mut line, state.dbm, state.live, state.side);
        text(
            lcd,
            super::ascii_str(&line[..n]),
            &FONT_5X8,
            MARGIN,
            baseline,
            if state.live { FG() } else { DIM() },
        );
    }
    if mode_changed
        || prev.map_or(true, |p| (p.sq_open, p.sq_floor) != (state.sq_open, state.sq_floor))
    {
        draw_squelch(lcd, top, state.sq_open, state.sq_floor);
    }
    if level_changed {
        if state.live {
            draw_bar(
                lcd,
                S_METER_BAR_X,
                base_y,
                state.level,
                S_METER_SEGS,
            );
        } else {
            draw_bar(lcd, S_METER_BAR_X, base_y, 0, S_METER_SEGS);
            if state.level > 0 {
                draw_seg(lcd, S_METER_BAR_X, base_y, state.level - 1, S_METER_SEGS);
            }
        }
    }
}
