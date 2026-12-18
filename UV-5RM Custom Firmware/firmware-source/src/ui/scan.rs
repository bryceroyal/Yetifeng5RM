use super::standby::draw_frequency;
use super::{clear_strip, TextBuf, SCREEN_H};
use crate::app;
use super::{put_0, Sink};
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_9X18};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

use super::theme::{BRIGHT, DIM, LINE, TEXT};

// Below the title bar: band and channel, the channel's name, then the
// frequency and the key hint, with the receive meter at the bottom exactly as
// on the main screen.
const HEADER_Y: i32 = 14;
const HEADER_H: i32 = 34;
const FREQ_Y: i32 = 52;
const FREQ_H: i32 = 28;
/// The selected side's 12x24 7-segment size, as on the main screen.
const FREQ_SCALE: i32 = 3;
const FREQ_BASE: i32 = 54 + 8 * FREQ_SCALE;

#[derive(Clone, Copy, PartialEq)]
struct Snapshot {
    dir_up: bool,
    channel_mode: bool,
    channel_num: u16,
    freq_hz: u32,
}

pub(crate) struct Cache {
    snap: Option<Snapshot>,
    meter: Option<super::standby::MeterState>,
}

impl Cache {
    pub fn new() -> Self {
        Cache { snap: None, meter: None }
    }
}

pub fn draw_scan<D>(lcd: &mut D, app: &app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let snap = Snapshot {
        dir_up: app.scan_direction_up(),
        channel_mode: app.watching_is_channel_mode(),
        channel_num: app.watching_channel_num(),
        freq_hz: app.watching_freq_hz(),
    };

    let first = cache.snap.is_none();
    match cache.snap {
        None => full_redraw(lcd, app),
        Some(prev) => {
            if (prev.dir_up, prev.channel_mode, prev.channel_num)
                != (snap.dir_up, snap.channel_mode, snap.channel_num)
            {
                draw_header(lcd, app);
            }
            if prev.freq_hz != snap.freq_hz {
                clear_strip(lcd, FREQ_Y, FREQ_H);
                draw_frequency(lcd, snap.freq_hz, FREQ_BASE, BRIGHT(), super::theme::BLACK(), FREQ_SCALE);
            }
        }
    }

    super::standby::draw_meter(lcd, app, &mut cache.meter, first);
    cache.snap = Some(snap);
}

fn full_redraw<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    clear_strip(lcd, 0, SCREEN_H);

    draw_header(lcd, app);
    draw_frequency(lcd, app.watching_freq_hz(), FREQ_BASE, BRIGHT(), super::theme::BLACK(), FREQ_SCALE);

    super::font::text(lcd, "UP/DN STEP  #/EXIT STOP", 6, 98, &FONT_6X10, DIM(), None);
    let m = super::rx_meter::MARGIN;
    Rectangle::new(Point::new(m, super::rx_meter::RULE_Y), Size::new((160 - 2 * m) as u32, 1))
        .into_styled(PrimitiveStyle::with_fill(LINE()))
        .draw(lcd)
        .ok();
}

fn draw_header<D>(lcd: &mut D, app: &app::App)
where
    D: DrawTarget<Color = Rgb565>,
{
    super::list::draw_title(
        lcd,
        if app.scan_direction_up() { "SCAN UP" } else { "SCAN DOWN" },
    );
    clear_strip(lcd, HEADER_Y, HEADER_H);
    super::font::text(lcd, app.chan_mode_name(), 6, 28, &FONT_6X10, DIM(), None);
    if app.watching_is_channel_mode() {
        let mut ch: TextBuf<8> = TextBuf::new();
        ch.write_str("CH ").ok();
        put_0(&mut ch, (app.watching_channel_num() + 1) as u32, 3);
        let x = 154 - ch.as_str().len() as i32 * 6;
        super::font::text(lcd, ch.as_str(), x, 28, &FONT_6X10, TEXT(), None);
        // The name in the large font when it fits the width, else medium.
        let name = app.side_name_str(app.watching_index());
        let (font, y) = if name.len() <= 16 { (&FONT_9X18, 46) } else { (&FONT_6X10, 44) };
        super::font::text(lcd, name, 6, y, font, TEXT(), None);
    } else {
        super::font::text(lcd, "VFO", 136, 28, &FONT_6X10, TEXT(), None);
    }
}
