//! The backlight's last second: the picture collapses like an old CRT being
//! switched off. Black closes in from top and bottom to a bright line, the
//! line shrinks to a dot, and the dot fades out with the backlight.

use embedded_graphics::{pixelcolor::Rgb565, prelude::*, primitives::Rectangle};

use super::theme::{BLACK, BRIGHT};
use crate::ui::{SCREEN_H, SCREEN_W};

/// Length of the effect, in 10 ms ticks of the backlight timer.
pub const TICKS: u16 = 100;
const COLLAPSE: i32 = 30; // top/bottom close in quickly
const SHRINK: i32 = 55; // the line shrinks to a dot; then it fades out

/// How much is already black, so each frame only draws what's new.
pub struct Crt {
    covered: i32,
}

impl Crt {
    pub const fn new() -> Self {
        Crt { covered: 0 }
    }
}

fn rect<D: DrawTarget<Color = Rgb565>>(lcd: &mut D, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    if w > 0 && h > 0 {
        lcd.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)), c)
            .ok();
    }
}

/// Draws the frame `e` ticks into the effect.
pub fn frame<D: DrawTarget<Color = Rgb565>>(lcd: &mut D, e: u16, st: &mut Crt) {
    let e = e as i32;
    let mid = SCREEN_H / 2;
    if e < COLLAPSE {
        // Black closes in from both edges, with a bright edge on the picture.
        let to = (e * (mid - 1)) / COLLAPSE;
        if to > st.covered {
            rect(lcd, 0, st.covered, SCREEN_W, to - st.covered, BLACK());
            rect(lcd, 0, SCREEN_H - to, SCREEN_W, to - st.covered, BLACK());
            st.covered = to;
        }
        rect(lcd, 0, to, SCREEN_W, 1, BRIGHT());
        rect(lcd, 0, SCREEN_H - 1 - to, SCREEN_W, 1, BRIGHT());
        return;
    }
    if st.covered < mid {
        // Only the middle line is left of the picture.
        rect(lcd, 0, st.covered, SCREEN_W, mid - 1 - st.covered, BLACK());
        rect(lcd, 0, mid + 1, SCREEN_W, SCREEN_H - mid - 1 - st.covered, BLACK());
        st.covered = mid;
    }
    // The line shrinks to a dot, then stays while the backlight fades.
    let w = SCREEN_W - (SCREEN_W - 4) * (e - COLLAPSE).min(SHRINK) / SHRINK;
    let x = (SCREEN_W - w) / 2;
    rect(lcd, 0, mid - 1, x, 2, BLACK());
    rect(lcd, x + w, mid - 1, SCREEN_W - x - w, 2, BLACK());
    rect(lcd, x, mid - 1, w, 2, BRIGHT());
}

/// The backlight level for tick `e`, out of 256: full until the dot, then
/// fading to nothing.
pub fn backlight(e: u16) -> u16 {
    let fade_from = (COLLAPSE + SHRINK) as u16;
    if e <= fade_from {
        256
    } else {
        256 * TICKS.saturating_sub(e) / (TICKS - fade_from)
    }
}
