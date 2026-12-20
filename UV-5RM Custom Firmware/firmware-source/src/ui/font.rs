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
}

const fn font(f: &MonoFont<'static>) -> Font {
    Font {
        image: f.image,
        character_size: f.character_size,
        character_spacing: f.character_spacing,
        baseline: f.baseline,
    }
}

pub const FONT_5X8: Font = font(&ascii::FONT_5X8);
pub const FONT_6X10: Font = font(&ascii::FONT_6X10);
pub const FONT_9X18: Font = font(&ascii::FONT_9X18);

/// `c`'s index in a font's glyph sheet: the ASCII set runs ' ' to DEL in
/// order, with '?' for anything else.
pub fn glyph(_font: &Font, c: char) -> i32 {
    let u = c as u32;
    if (0x20..0x80).contains(&u) { u as i32 - 0x20 } else { '?' as i32 - 0x20 }
}

/// Whether pixel (`dx`, `dy`) of glyph `g` is lit.
#[inline(never)]
pub fn lit(font: &Font, g: i32, dx: i32, dy: i32) -> bool {
    let w = font.character_size.width as i32;
    let h = font.character_size.height as i32;
    let per_row = font.image.size().width as i32 / w;
    font.image.pixel(Point::new((g % per_row) * w + dx, (g / per_row) * h + dy)) == Some(BinaryColor::On)
}

/// 7-segment digits, LCD style, drawn rather than stored: bits 0-6 light
/// segments a-g (top, top right, bottom right, bottom, bottom left, top left,
/// middle).
const SEG7: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];

/// Whether unlit segments show faintly behind the lit ones, as on a real LCD.
pub static mut SEG7_GHOST: bool = true;

/// Width of `s` in 7-segment digits at `scale` (2: the 9x18 font's size,
/// 4: double that). A digit is 4x8 scale units plus a gap; "." is narrow.
pub fn seg7_width(s: &str, scale: i32) -> i32 {
    s.chars().map(|c| if c == '.' { 2 * scale } else { 4 * scale + (scale / 2).max(1) }).sum()
}

/// An eighth of the way from `bg` to `fg`: the unlit segments.
fn ghost(fg: Rgb565, bg: Rgb565) -> Rgb565 {
    let m = |b: u8, f: u8| ((b as u16 * 7 + f as u16) / 8) as u8;
    Rgb565::new(m(bg.r(), fg.r()), m(bg.g(), fg.g()), m(bg.b(), fg.b()))
}

/// Draws `s` (digits, "-", "." and spaces) as 7-segment digits, top-left at
/// (`x`, `top`), in `fg` over `bg`. Returns the x after the text.
pub fn seg7<D>(lcd: &mut D, s: &str, x: i32, top: i32, scale: i32, fg: Rgb565, bg: Rgb565) -> i32
where
    D: DrawTarget<Color = Rgb565>,
{
    let (t, w, h) = (scale, 4 * scale, 8 * scale);
    let mid = (h - t) / 2;
    // Segments a-g run between the centres of the digit's corners, tapering
    // to a point at each end like an LCD's: (vertical, outer edge, from, to).
    let (l, r, top_c, mid_c, bot_c) = (t / 2, w - t / 2, t / 2, mid + t / 2, h - t / 2);
    let segs = [
        (false, 0, l, r),
        (true, w - t, top_c, mid_c),
        (true, w - t, mid_c, bot_c),
        (false, h - t, l, r),
        (true, 0, mid_c, bot_c),
        (true, 0, top_c, mid_c),
        (false, mid, l, r),
    ];
    let dim = if unsafe { SEG7_GHOST } { Some(ghost(fg, bg)) } else { None };
    let mut rect = |rx: i32, ry: i32, rw: i32, rh: i32, c: Rgb565| {
        lcd.fill_solid(&Rectangle::new(Point::new(rx, ry), Size::new(rw as u32, rh as u32)), c).ok();
    };
    let mut cx = x;
    for c in s.chars() {
        let adv = seg7_width(if c == '.' { "." } else { "0" }, scale);
        rect(cx, top, adv, h, bg);
        if c == '.' {
            rect(cx + (adv - t) / 2, top + h - t, t, t, fg);
        } else {
            let mask = match c {
                '0'..='9' => SEG7[c as usize - '0' as usize],
                '-' => 0x40,
                _ => 0,
            };
            for (i, &(vert, edge, from, to)) in segs.iter().enumerate() {
                let on = mask & (1 << i) != 0;
                let Some(col) = (if on { Some(fg) } else { dim }) else { continue };
                // Line k across the segment's thickness: shorter towards both
                // faces, leaving a 1-pixel gap at each end.
                for k in 0..t {
                    let ins = (2 * k + 1 - t).abs() / 2 + 1;
                    let (a, len) = (from + ins, to - from - 2 * ins);
                    if vert {
                        rect(cx + edge + k, top + a, 1, len, col);
                    } else {
                        rect(cx + a, top + edge + k, len, 1, col);
                    }
                }
            }
        }
        cx += adv;
    }
    cx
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
