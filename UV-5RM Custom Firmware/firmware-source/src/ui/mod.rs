pub(crate) mod boot;
pub(crate) mod cps;
mod backdrop;
pub(crate) mod font;
pub(crate) mod theme;
mod icons;
mod launcher;
mod list;
mod modes;
mod scan;
/// The receive meter's layout and maths, shared with the FM app.
#[path = "../../rx_meter.rs"]
pub(crate) mod rx_meter;
mod standby;

pub(crate) use list::{draw_list, Cache, ListSource};

use crate::app;
use crate::device::display::Display;
use cortex_m::peripheral::SYST;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

pub(crate) const SCREEN_W: i32 = crate::drivers::st7735::WIDTH as i32;
pub(crate) const SCREEN_H: i32 = crate::drivers::st7735::HEIGHT as i32;

pub(crate) fn clear_strip<D>(lcd: &mut D, y: i32, h: i32)
where
    D: DrawTarget<Color = Rgb565>,
{
    Rectangle::new(Point::new(0, y), Size::new(SCREEN_W as u32, h as u32))
        .into_styled(PrimitiveStyle::with_fill(theme::BLACK()))
        .draw(lcd)
        .ok();
}

/// Text for the screen, or nothing if it isn't ASCII, which is all the fonts draw.
/// Saves the 600 bytes of flash a full UTF-8 check costs.
pub fn ascii_str(bytes: &[u8]) -> &str {
    if bytes.is_ascii() {
        // SAFETY: ASCII is always valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(bytes) }
    } else {
        ""
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct TextBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> TextBuf<N> {
    pub fn new() -> Self {
        TextBuf {
            buf: [0; N],
            len: 0,
        }
    }

    pub fn as_str(&self) -> &str {
        ascii_str(&self.buf[..self.len])
    }
}

/// One shared copy of the append for every `TextBuf` size; a generic body
/// would be compiled again for each `N` the firmware uses.
#[inline(never)]
fn text_push(buf: &mut [u8], len: &mut usize, bytes: &[u8]) {
    let n = bytes.len().min(buf.len() - *len);
    buf[*len..*len + n].copy_from_slice(&bytes[..n]);
    *len += n;
}

/// Somewhere to append text. Stands in for `core::fmt::Write`: a
/// `dyn fmt::Write` keeps `write_fmt`, and with it about 3 KB of formatting
/// code, in the firmware even when nothing formats.
pub trait Sink {
    fn write_str(&mut self, s: &str) -> core::fmt::Result;
}

impl<const N: usize> Sink for TextBuf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        text_push(&mut self.buf, &mut self.len, s.as_bytes());
        Ok(())
    }
}

/// `v` in `base` (8, 10 or 16, upper case), padded on the left with `pad`
/// to at least `width` characters. The firmware's only number formatter.
#[inline(never)]
pub fn put_num(w: &mut dyn Sink, mut v: u32, width: u8, pad: u8, base: u32) {
    let mut b = [pad; 10];
    let mut i = b.len();
    loop {
        i -= 1;
        b[i] = b"0123456789ABCDEF"[(v % base) as usize];
        v /= base;
        if v == 0 || i == 0 {
            break;
        }
    }
    let start = i.min(b.len().saturating_sub(width as usize));
    let _ = w.write_str(ascii_str(&b[start..]));
}

/// `v` in decimal.
pub fn put_dec(w: &mut dyn Sink, v: u32) {
    put_num(w, v, 0, b'0', 10);
}

/// `v` in decimal, zero-padded to `width` digits.
pub fn put_0(w: &mut dyn Sink, v: u32, width: u8) {
    put_num(w, v, width, b'0', 10);
}

pub struct UiState {
    last_mode: Option<app::Mode>,
    standby: standby::Cache,
    list: list::Cache,
    scan: scan::Cache,
    range: modes::RangeCache,
}

impl UiState {
    pub fn new() -> Self {
        UiState {
            last_mode: None,
            standby: standby::Cache::new(),
            list: list::Cache::new(),
            scan: scan::Cache::new(),
            range: modes::RangeCache::new(),
        }
    }
}

#[allow(dead_code)]
fn draw_stack_probe<D>(lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    use embedded_graphics::mono_font::ascii::FONT_6X10;

    let (used, free) = crate::hal::stackprobe::high_water();
    let mut t: TextBuf<16> = TextBuf::new();
    let _ = t.write_str("U");
    put_dec(&mut t, used as u32);
    let _ = t.write_str(" F");
    put_dec(&mut t, free as u32);

    let y = SCREEN_H - 10;
    clear_strip(lcd, y, 10);
    font::text(lcd, t.as_str(), 1, y + 8, &FONT_6X10, theme::BRIGHT(), None);
}

#[inline(never)]
pub fn draw(
    display: &mut Display<'_>,
    app: &mut app::App<'_>,
    state: &mut UiState,
    syst: &mut SYST,
) {
    let lcd = display.as_draw_target();
    let mode = app.mode();
    if state.last_mode != Some(mode) {
        state.standby = standby::Cache::new();
        state.list = list::Cache::new();
        state.scan = scan::Cache::new();
        state.range = modes::RangeCache::new();
    }
    state.last_mode = Some(mode);
    match mode {
        app::Mode::AppMenu => {
            launcher::draw_app_menu(lcd, app, &mut state.list)
        }
        app::Mode::Scan => scan::draw_scan(lcd, app, &mut state.scan),
        app::Mode::ModeMenu => {
            modes::draw_menu(lcd, app, &mut state.list)
        }
        app::Mode::RangeInput => {
            modes::draw_range(lcd, app, &mut state.range)
        }
        app::Mode::External(_) => app::overlay::draw(lcd, app, syst),
        _ => standby::draw_standby(lcd, app, &mut state.standby),
    };
}
