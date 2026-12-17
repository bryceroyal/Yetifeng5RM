//! The firmware's one text renderer, for every screen except the menu rows
//! (which compose whole lines in RAM, see `list::line_text`).
//!
//! embedded-graphics' text drawing sends transparent text to the panel one
//! pixel at a time, each with its own address window. Here a transparent
//! string costs one window per run of lit pixels in a glyph row, and an
//! opaque one (a background colour given) one window per character.

use embedded_graphics::image::GetPixel;
use embedded_graphics::mono_font::MonoFont;
use embedded_graphics::pixelcolor::{BinaryColor, Rgb565};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::{SCREEN_H, SCREEN_W};

/// `c`'s index in `font`'s glyph sheet.
pub fn glyph(font: &MonoFont<'_>, c: char) -> i32 {
    font.glyph_mapping.index(c) as i32
}

/// Whether pixel (`dx`, `dy`) of glyph `g` is lit.
#[inline(never)]
pub fn lit(font: &MonoFont<'_>, g: i32, dx: i32, dy: i32) -> bool {
    let w = font.character_size.width as i32;
    let h = font.character_size.height as i32;
    let per_row = font.image.size().width as i32 / w;
    font.image.pixel(Point::new((g % per_row) * w + dx, (g / per_row) * h + dy)) == Some(BinaryColor::On)
}

/// Draws `s` with its baseline at `baseline` and its left edge at `x`, in
/// `fg`, over `bg` if given (else over whatever is there). Returns the x
/// just after the text.
pub fn text<D>(
    lcd: &mut D,
    s: &str,
    x: i32,
    baseline: i32,
    font: &MonoFont<'_>,
    fg: Rgb565,
    bg: Option<Rgb565>,
) -> i32
where
    D: DrawTarget<Color = Rgb565>,
{
    let w = font.character_size.width as i32;
    let h = font.character_size.height as i32;
    let top = baseline - font.baseline as i32;
    let lit = |g: i32, dx: i32, dy: i32| lit(font, g, dx, dy);
    let mut cx = x;
    for c in s.chars() {
        let g = glyph(font, c);
        let inside = cx >= 0 && top >= 0 && cx + w <= SCREEN_W && top + h <= SCREEN_H;
        match bg {
            Some(bg) if inside => {
                let cell = Rectangle::new(Point::new(cx, top), Size::new(w as u32, h as u32));
                let px = (0..h).flat_map(|dy| (0..w).map(move |dx| (dx, dy)));
                lcd.fill_contiguous(&cell, px.map(|(dx, dy)| if lit(g, dx, dy) { fg } else { bg }))
                    .ok();
            }
            _ => {
                if let Some(bg) = bg {
                    lcd.fill_solid(&Rectangle::new(Point::new(cx, top), Size::new(w as u32, h as u32)), bg)
                        .ok();
                }
                for dy in 0..h {
                    let mut dx = 0;
                    while dx < w {
                        if lit(g, dx, dy) {
                            let start = dx;
                            while dx < w && lit(g, dx, dy) {
                                dx += 1;
                            }
                            let run = Rectangle::new(
                                Point::new(cx + start, top + dy),
                                Size::new((dx - start) as u32, 1),
                            );
                            lcd.fill_solid(&run, fg).ok();
                        } else {
                            dx += 1;
                        }
                    }
                }
            }
        }
        cx += w + font.character_spacing as i32;
    }
    cx
}
