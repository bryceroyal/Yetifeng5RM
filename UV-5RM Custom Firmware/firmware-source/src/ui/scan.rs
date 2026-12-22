use super::standby::{draw_freq, mod_label};
use super::{clear_strip, TextBuf, SCREEN_H};
use crate::app;
use super::{put_0, put_dec, Sink};
use super::font::{FONT_5X8, FONT_10X16};
use crate::device::radio::{Modulation, SubAudio};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::theme::{BLACK, BRIGHT, DIM, LINE, TEXT};

// On the 5x8 text grid (rows of 8): the title in rows 0-1, the band and
// channel number in row 2, the name (2x) in rows 4-5 with the frequency (1x)
// in rows 7-8, or a VFO frequency (2x) in rows 4-7; the tone in row 9, the
// key hint in row 11, and the receive meter at the bottom as on the main
// screen.
const CW: i32 = 5;
const RH: i32 = 8;
const BODY_Y: i32 = 2 * RH;
const BODY_H: i32 = 8 * RH;
const NAME_Y: i32 = 4 * RH;
const TONE_Y: i32 = 9 * RH;
const B5: i32 = FONT_5X8.baseline as i32;

#[derive(Clone, Copy, PartialEq)]
struct Snapshot {
    channel_mode: bool,
    channel_num: u16,
    freq_hz: u32,
    modulation: Modulation,
    tone: SubAudio,
}

pub(crate) struct Cache {
    snap: Option<Snapshot>,
    meter: Option<super::standby::MeterState>,
    /// Uptime of the last update (channel and frequency, then the meter),
    /// and the speed readout shown.
    drawn_at: u32,
    meter_at: u32,
    rate: Option<(u16, &'static str)>,
}

impl Cache {
    pub fn new() -> Self {
        Cache { snap: None, meter: None, drawn_at: 0, meter_at: 0, rate: None }
    }
}

/// While scanning, the channel, frequency and meter update at most this
/// often (in 100 us ticks) so drawing doesn't hold the scan up; values in
/// between are skipped. Stopped on a signal, the meter is live again. Everything is drawn over in place, never blanked first.
const REDRAW_TICKS: u32 = 2500;

pub(crate) fn draw_scan<D>(lcd: &mut D, app: &app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let snap = Snapshot {
        channel_mode: app.watching_is_channel_mode(),
        channel_num: app.watching_channel_num(),
        freq_hz: app.watching_freq_hz(),
        modulation: app.side_modulation(app.watching_index()),
        tone: match app.side_subaudio_rx(app.watching_index()) {
            SubAudio::None => app.side_subaudio_tx(app.watching_index()),
            t => t,
        },
    };
    let now = crate::hal::uptime::now32();
    let first = cache.snap.is_none();
    if first {
        full_redraw(lcd, app);
    }
    if cache.snap != Some(snap) && (first || now.wrapping_sub(cache.drawn_at) >= REDRAW_TICKS) {
        if first || cache.snap.map(|p| p.channel_mode) != Some(snap.channel_mode) {
            // VFO and channel mode lay the body out differently.
            clear_strip(lcd, BODY_Y, BODY_H);
            super::font::text(lcd, app.chan_mode_name(), 0, BODY_Y + B5, &FONT_5X8, DIM(), None);
        }
        draw_channel(lcd, app);
        let m = Some(mod_label(snap.modulation));
        if snap.channel_mode {
            draw_freq(lcd, snap.freq_hz, NAME_Y + 3 * RH, false, m, TEXT(), BLACK());
        } else {
            draw_freq(lcd, snap.freq_hz, NAME_Y, true, m, BRIGHT(), BLACK());
        }
        draw_tone(lcd, snap.tone);
        cache.snap = Some(snap);
        cache.drawn_at = now;
    }

    // Title bar: the speed on the left, the measured channels per second on
    // the right, drawn only when either changes.
    let rate = (app.scan_rate10() / 10, app.scan_speed_name());
    if first || cache.rate != Some(rate) {
        let mut t: TextBuf<8> = TextBuf::new();
        t.write_str(rate.1).ok();
        while t.as_str().len() < 4 {
            t.write_str(" ").ok();
        }
        super::font::text(lcd, t.as_str(), 9 * CW, RH + B5, &FONT_5X8, DIM(), Some(BLACK()));
        let mut r: TextBuf<8> = TextBuf::new();
        let n = rate.0 as u32;
        r.write_str(if n < 10 { "  " } else if n < 100 { " " } else { "" }).ok();
        put_dec(&mut r, n);
        r.write_str("/S").ok();
        super::font::text(lcd, r.as_str(), 160 - 5 * CW, RH + B5, &FONT_5X8, TEXT(), Some(BLACK()));
        // The text cells cover the title's rule; put it back.
        lcd.fill_solid(&Rectangle::new(Point::new(0, 2 * RH - 1), Size::new(160, 1)), LINE()).ok();
        cache.rate = Some(rate);
    }

    if first || !app.scan_fast() || now.wrapping_sub(cache.meter_at) >= REDRAW_TICKS {
        super::standby::draw_meter(lcd, app, &mut cache.meter, first);
        cache.meter_at = now;
    }
}

fn full_redraw<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    let _ = app;
    clear_strip(lcd, 0, SCREEN_H);
    super::font::text(lcd, "SCAN", 0, FONT_10X16.baseline as i32, &FONT_10X16, BRIGHT(), None);
    lcd.fill_solid(&Rectangle::new(Point::new(0, 2 * RH - 1), Size::new(160, 1)), LINE()).ok();
    super::font::text(lcd, "UP/DN DIR  VFO SPEED", 0, 11 * RH + B5, &FONT_5X8, DIM(), None);
    let m = super::rx_meter::MARGIN;
    lcd.fill_solid(&Rectangle::new(Point::new(m, super::rx_meter::RULE_Y), Size::new((160 - 2 * m) as u32, 1)), LINE()).ok();
}

/// The channel's tone, "PL 100.0" or "DCS D023N" (the receive tone, else
/// the transmit one); blank with none.
fn draw_tone<D>(lcd: &mut D, tone: SubAudio)
where
    D: DrawTarget<Color = Rgb565>,
{
    let mut val: TextBuf<8> = TextBuf::new();
    let kind = super::standby::put_tone(&mut val, tone);
    lcd.fill_solid(&Rectangle::new(Point::new(0, TONE_Y), Size::new(160, RH as u32)), BLACK()).ok();
    let x = super::font::text(lcd, kind, 0, TONE_Y + B5, &FONT_5X8, DIM(), None);
    super::font::text(lcd, val.as_str(), x + CW, TONE_Y + B5, &FONT_5X8, TEXT(), None);
}

/// The channel number and name, drawn over the old ones (padded so a
/// shorter name covers a longer one).
fn draw_channel<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    if app.watching_is_channel_mode() {
        let mut ch: TextBuf<8> = TextBuf::new();
        ch.write_str("CH ").ok();
        put_0(&mut ch, (app.watching_channel_num() + 1) as u32, 3);
        let x = 160 - ch.as_str().len() as i32 * CW;
        super::font::text(lcd, ch.as_str(), x, BODY_Y + B5, &FONT_5X8, TEXT(), Some(BLACK()));
        let mut name: TextBuf<16> = TextBuf::new();
        name.write_str(app.side_name_str(app.watching_index())).ok();
        while name.as_str().len() < 16 {
            name.write_str(" ").ok();
        }
        super::font::text(lcd, name.as_str(), 0, NAME_Y + FONT_10X16.baseline as i32, &FONT_10X16, BRIGHT(), Some(BLACK()));
    } else {
        super::font::text(lcd, "VFO", 160 - 3 * CW, BODY_Y + B5, &FONT_5X8, TEXT(), None);
    }
}
