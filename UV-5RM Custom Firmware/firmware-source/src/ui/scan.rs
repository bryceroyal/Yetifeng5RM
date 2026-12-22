use super::standby::draw_frequency;
use super::{clear_strip, TextBuf, SCREEN_H};
use crate::app;
use super::{put_0, put_dec, Sink};
use super::font::{FONT_6X10, FONT_9X18};
use crate::device::radio::{Modulation, SubAudio};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::theme::{BLACK, BRIGHT, DIM, LINE, TEXT, TITLE_BG, TITLE_TEXT};

/// Baseline of text in the title bar, as list::draw_title places it.
const TITLE_BASE: i32 = 10;

// Below the title bar: band and channel, the channel's name, then the
// frequency and the key hint, with the receive meter at the bottom exactly as
// on the main screen.
const HEADER_Y: i32 = 14;
const HEADER_H: i32 = 34;
/// The selected side's 12x24 7-segment size, as on the main screen.
const FREQ_SCALE: i32 = 3;
const FREQ_BASE: i32 = 54 + 8 * FREQ_SCALE;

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
            // VFO and channel mode lay the header out differently.
            clear_strip(lcd, HEADER_Y, HEADER_H);
            super::font::text(lcd, app.chan_mode_name(), 6, 28, &FONT_6X10, DIM(), None);
        }
        draw_channel(lcd, app);
        draw_frequency(lcd, snap.freq_hz, FREQ_BASE, BRIGHT(), BLACK(), FREQ_SCALE);
        super::standby::draw_mode_tuck(lcd, snap.modulation, FREQ_BASE, FREQ_SCALE, DIM(), BLACK());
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
        super::font::text(lcd, t.as_str(), 4, TITLE_BASE, &FONT_6X10, TITLE_TEXT(), Some(TITLE_BG()));
        let mut r: TextBuf<8> = TextBuf::new();
        let n = rate.0 as u32;
        r.write_str(if n < 10 { "  " } else if n < 100 { " " } else { "" }).ok();
        put_dec(&mut r, n);
        r.write_str("/S").ok();
        super::font::text(lcd, r.as_str(), 126, TITLE_BASE, &FONT_6X10, TITLE_TEXT(), Some(TITLE_BG()));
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
    super::list::draw_title(lcd, "SCAN");
    super::font::text(lcd, "UP/DN DIR  VFO SPEED", 6, 98, &FONT_6X10, DIM(), None);
    let m = super::rx_meter::MARGIN;
    lcd.fill_solid(&Rectangle::new(Point::new(m, super::rx_meter::RULE_Y), Size::new((160 - 2 * m) as u32, 1)), LINE()).ok();
}

/// The channel's tone left of the frequency, the kind over the value:
/// "PL" / "100.0" or "DCS" / "D023N" (the receive tone, else the transmit
/// one); blank with none.
fn draw_tone<D>(lcd: &mut D, tone: SubAudio)
where
    D: DrawTarget<Color = Rgb565>,
{
    let mut val: TextBuf<8> = TextBuf::new();
    let kind = super::standby::put_tone(&mut val, tone);
    let top = FREQ_BASE - 8 * FREQ_SCALE;
    lcd.fill_solid(&Rectangle::new(Point::new(6, top), Size::new(30, 24)), BLACK()).ok();
    super::font::text(lcd, kind, 6, top + 9, &FONT_6X10, DIM(), None);
    super::font::text(lcd, val.as_str(), 6, top + 21, &FONT_6X10, TEXT(), None);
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
        let x = 154 - ch.as_str().len() as i32 * 6;
        super::font::text(lcd, ch.as_str(), x, 28, &FONT_6X10, TEXT(), Some(BLACK()));
        let mut name: TextBuf<16> = TextBuf::new();
        name.write_str(app.side_name_str(app.watching_index())).ok();
        while name.as_str().len() < 12 {
            name.write_str(" ").ok();
        }
        super::font::text(lcd, name.as_str(), 6, 46, &FONT_9X18, TEXT(), Some(BLACK()));
    } else {
        super::font::text(lcd, "VFO", 136, 28, &FONT_6X10, TEXT(), None);
    }
}
