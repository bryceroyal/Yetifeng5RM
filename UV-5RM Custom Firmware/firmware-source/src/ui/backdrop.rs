use crate::flash_map::addr::BOOT_LOGO_ADDR;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::SCREEN_W;

const LINE_BYTES: usize = SCREEN_W as usize * 2;

/// The logo as a faint picture in the theme's colours: its brightness, from
/// the background (black) to the theme's backdrop tint (white), kept dim so
/// menu text stays readable over it.
/// An erased logo reads back white, which would hide that text: treat it as black.
fn dim(raw: u16, bg: u16, tint: u16) -> u16 {
    let y = if raw == 0xFFFF {
        0
    } else {
        ((raw >> 11) + ((raw >> 6) & 0x1F) + (raw & 0x1F)) as i32 // 0..93
    };
    let mix = |shift: u16, mask: u16| {
        let (a, b) = (((bg >> shift) & mask) as i32, ((tint >> shift) & mask) as i32);
        ((a + (b - a) * y * 11 / 1024) as u16 & mask) << shift
    };
    mix(11, 0x1F) | mix(5, 0x3F) | mix(0, 0x1F)
}

/// Repaint part of a menu with the skull, one line at a time: the whole logo is
/// more than twice the radio's RAM.
pub(crate) fn draw_backdrop<D>(
    lcd: &mut D,
    read: &mut dyn FnMut(u32, &mut [u8]),
    y: i32,
    h: i32,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let mut px = [super::theme::BLACK(); SCREEN_W as usize];
    for row in y..y + h {
        backdrop_line(read, row, &mut px);
        let area = Rectangle::new(Point::new(0, row), Size::new(SCREEN_W as u32, 1));
        lcd.fill_contiguous(&area, px.iter().copied()).ok();
    }
}

/// One line of the dimmed skull, for callers that draw on top of it before
/// sending the line to the screen.
pub(crate) fn backdrop_line(
    read: &mut dyn FnMut(u32, &mut [u8]),
    row: i32,
    px: &mut [Rgb565; SCREEN_W as usize],
) {
    let mut line = [0u8; LINE_BYTES];
    read(BOOT_LOGO_ADDR + row as u32 * LINE_BYTES as u32, &mut line);
    let bg = RawU16::from(super::theme::BLACK()).into_inner();
    let tint = super::theme::BACKDROP();
    for (p, b) in px.iter_mut().zip(line.chunks_exact(2)) {
        *p = Rgb565::from(RawU16::new(dim(u16::from_le_bytes([b[0], b[1]]), bg, tint)));
    }
}
