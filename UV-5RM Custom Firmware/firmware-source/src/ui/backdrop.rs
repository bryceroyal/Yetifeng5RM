use crate::flash_map::addr::BOOT_LOGO_ADDR;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::SCREEN_W;

const LINE_BYTES: usize = SCREEN_W as usize * 2;

/// The logo as dark green phosphor: its brightness, at most about 40% green,
/// so amber menu text stays readable over it.
/// An erased logo reads back white, which would hide that text: treat it as black.
fn dim(raw: u16) -> u16 {
    if raw == 0xFFFF {
        return 0;
    }
    let y = (raw >> 11) + ((raw >> 6) & 0x1F) + (raw & 0x1F); // 0..93
    (y >> 4) << 11 | (y >> 2) << 5 | (y >> 4)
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
    let mut px = [Rgb565::BLACK; SCREEN_W as usize];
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
    for (p, b) in px.iter_mut().zip(line.chunks_exact(2)) {
        *p = Rgb565::from(RawU16::new(dim(u16::from_le_bytes([b[0], b[1]]))));
    }
}
