//! The firmware's one text renderer, for every screen except the menu rows
//! (which compose whole lines in RAM, see `list::line_text`).
//!
//! embedded-graphics' text drawing sends transparent text to the panel one
//! pixel at a time, each with its own address window. Here a transparent
//! string costs one window per run of lit pixels in a glyph row, and an
//! opaque one (a background colour given) one window per character.

use embedded_graphics::image::{GetPixel, ImageRaw};
use embedded_graphics::mono_font::{ascii, MonoFont};
use embedded_graphics::pixelcolor::{BinaryColor, Rgb565};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::{SCREEN_H, SCREEN_W};

/// A font: embedded-graphics' ASCII bitmaps and metrics, without its glyph
/// mapping (a search through the character list for every character drawn,
/// which is kept in flash by any reference to its fonts).
pub struct Font {
    pub image: ImageRaw<'static, BinaryColor>,
    pub character_size: Size,
    pub character_spacing: u32,
    pub baseline: u32,
    /// Pixels per font pixel; `character_size` and `baseline` are scaled.
    pub scale: u32,
}

const fn font(f: &MonoFont<'static>, scale: u32) -> Font {
    Font {
        image: f.image,
        character_size: Size::new(f.character_size.width * scale, f.character_size.height * scale),
        character_spacing: f.character_spacing * scale,
        baseline: f.baseline * scale,
        scale,
    }
}

/// embedded-graphics' 5x8 ASCII sheet with M and W redrawn five pixels
/// wide: four-wide they read as H.
const SHEET_5X8: MonoFont<'static> = MonoFont {
    image: ImageRaw::new(include_bytes!("font_5x8.raw"), 80),
    ..ascii::FONT_5X8
};

/// The screen's two text sizes: 5x8, and the same font doubled (10x16).
/// Both tile the 160x128 screen exactly (32x16 and 16x8 characters).
pub const FONT_5X8: Font = font(&SHEET_5X8, 1);
pub const FONT_10X16: Font = font(&SHEET_5X8, 2);
/// Old names, until every screen is laid out on the grid.
pub const FONT_6X10: Font = FONT_5X8;
pub const FONT_9X18: Font = FONT_10X16;

/// `c`'s index in a font's glyph sheet: the ASCII set runs ' ' to DEL in
/// order, with '?' for anything else.
pub fn glyph(_font: &Font, c: char) -> i32 {
    let u = c as u32;
    if (0x20..0x80).contains(&u) { u as i32 - 0x20 } else { '?' as i32 - 0x20 }
}

/// Whether pixel (`dx`, `dy`) of glyph `g` is lit.
#[inline(never)]
pub fn lit(font: &Font, g: i32, dx: i32, dy: i32) -> bool {
    let sc = font.scale as i32;
    let (dx, dy) = (dx / sc, dy / sc);
    let w = font.character_size.width as i32 / sc;
    let h = font.character_size.height as i32 / sc;
    let per_row = font.image.size().width as i32 / w;
    font.image.pixel(Point::new((g % per_row) * w + dx, (g / per_row) * h + dy)) == Some(BinaryColor::On)
}

/// The digit font: 8x14 glyphs, 2-pixel strokes, each centred in a 10x16
/// cell (2x2 cells of the 5x8 text grid at scale 1, 4x4 at scale 2). Rows
/// are MSB-first; order "0123456789.-".
const DIGITS: [[u8; 14]; 12] = [
    [0x7E, 0xFF, 0xC3, 0xC3, 0xC3, 0xC7, 0xCF, 0xF3, 0xE3, 0xC3, 0xC3, 0xC3, 0xFF, 0x7E], // 0
    [0x18, 0x38, 0x78, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x7E], // 1
    [0x7E, 0xFF, 0xC3, 0x03, 0x03, 0x03, 0x7F, 0xFE, 0xC0, 0xC0, 0xC0, 0xC0, 0xFF, 0xFF], // 2
    [0x7E, 0xFF, 0xC3, 0x03, 0x03, 0x03, 0x3F, 0x3F, 0x03, 0x03, 0x03, 0xC3, 0xFF, 0x7E], // 3
    [0xC3, 0xC3, 0xC3, 0xC3, 0xC3, 0xC3, 0xFF, 0xFF, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03], // 4
    [0xFF, 0xFF, 0xC0, 0xC0, 0xC0, 0xFE, 0xFF, 0x03, 0x03, 0x03, 0x03, 0xC3, 0xFF, 0x7E], // 5
    [0x7E, 0xFF, 0xC3, 0xC0, 0xC0, 0xFE, 0xFF, 0xC3, 0xC3, 0xC3, 0xC3, 0xC3, 0xFF, 0x7E], // 6
    [0xFF, 0xFF, 0x03, 0x03, 0x06, 0x06, 0x0C, 0x0C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18], // 7
    [0x7E, 0xFF, 0xC3, 0xC3, 0xC3, 0xC3, 0x7E, 0x7E, 0xC3, 0xC3, 0xC3, 0xC3, 0xFF, 0x7E], // 8
    [0x7E, 0xFF, 0xC3, 0xC3, 0xC3, 0xC3, 0xFF, 0x7F, 0x03, 0x03, 0x03, 0xC3, 0xFF, 0x7E], // 9
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18], // .
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x7E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // -
];

/// Width of `s` in digits at `scale`: 10 px a character at scale 1.
pub fn digits_width(s: &str, scale: i32) -> i32 {
    s.len() as i32 * 10 * scale
}

/// Draws `s` (digits, "-", "." and spaces) in the digit font, top-left at
/// (`x`, `top`), in `fg` over `bg`. Returns the x after the text.
pub fn digits<D>(lcd: &mut D, s: &str, x: i32, top: i32, scale: i32, fg: Rgb565, bg: Rgb565) -> i32
where
    D: DrawTarget<Color = Rgb565>,
{
    let sc = scale.max(1);
    let mut rect = |rx: i32, ry: i32, rw: i32, rh: i32, c: Rgb565| {
        lcd.fill_solid(&Rectangle::new(Point::new(rx, ry), Size::new(rw as u32, rh as u32)), c).ok();
    };
    let mut cx = x;
    for c in s.chars() {
        rect(cx, top, 10 * sc, 16 * sc, bg);
        let g = match c {
            '0'..='9' => Some(c as usize - '0' as usize),
            '.' => Some(10),
            '-' => Some(11),
            _ => None,
        };
        if let Some(g) = g {
            for (dy, &bits) in DIGITS[g].iter().enumerate() {
                let mut dx = 0;
                while dx < 8 {
                    if bits & (0x80 >> dx) != 0 {
                        let start = dx;
                        while dx < 8 && bits & (0x80 >> dx) != 0 {
                            dx += 1;
                        }
                        rect(cx + sc + start * sc, top + sc + dy as i32 * sc, (dx - start) * sc, sc, fg);
                    } else {
                        dx += 1;
                    }
                }
            }
        }
        cx += 10 * sc;
    }
    cx
}

/// Stand-ins for the old 7-segment calls until every screen is laid out on
/// the grid: 7-segment scale 2 and 3 become digit scale 1, 4 becomes 2.
pub fn seg7_width(s: &str, scale: i32) -> i32 {
    digits_width(s, (scale / 2).max(1))
}

pub fn seg7<D>(lcd: &mut D, s: &str, x: i32, top: i32, scale: i32, fg: Rgb565, bg: Rgb565) -> i32
where
    D: DrawTarget<Color = Rgb565>,
{
    digits(lcd, s, x, top, (scale / 2).max(1), fg, bg)
}

/// Draws `s` with its baseline at `baseline` and its left edge at `x`, in
/// `fg`, over `bg` if given (else over whatever is there). Returns the x
/// just after the text.
pub fn text<D>(
    lcd: &mut D,
    s: &str,
    x: i32,
    baseline: i32,
    font: &Font,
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
