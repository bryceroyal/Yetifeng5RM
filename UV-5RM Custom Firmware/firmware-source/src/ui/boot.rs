//! Start-up screen: the logo, with snow falling over it.

use super::{SCREEN_H, SCREEN_W};
use crate::flash_map;
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::pixelcolor::{raw::RawU16, Rgb565};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

const FG: Rgb565 = Rgb565::WHITE;

fn fill<D>(lcd: &mut D, x: i32, y: i32, w: i32, h: i32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    if w <= 0 || h <= 0 {
        return;
    }
    lcd.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)), color).ok();
}

pub fn clear<D>(lcd: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    fill(lcd, 0, 0, SCREEN_W, SCREEN_H, Rgb565::BLACK);
}

pub const LOGO_CHUNK_ROWS: u16 = 4;
pub const LOGO_CHUNK_BYTES: usize =
    flash_map::BOOT_LOGO_WIDTH as usize * LOGO_CHUNK_ROWS as usize * 2;

/// Snowflakes falling over the boot logo.
pub const FLAKES: usize = 40;

#[derive(Clone, Copy)]
pub struct Flake {
    pub x: u16,
    /// Height in quarter pixels.
    y4: u16,
    /// Quarter pixels a frame; the faster ones are nearer, so bigger and brighter.
    speed: u16,
}

impl Flake {
    /// A new flake: anywhere on screen at the start, at the top after one falls off.
    pub fn spawn(seed: &mut u32, anywhere: bool) -> Flake {
        let r = next_random(seed);
        Flake {
            x: (r % (flash_map::BOOT_LOGO_WIDTH as u32 - 1)) as u16,
            y4: if anywhere { ((r >> 16) % ((flash_map::BOOT_LOGO_HEIGHT as u32 - 2) * 4)) as u16 } else { 0 },
            speed: 3 + ((r >> 8) & 7) as u16,
        }
    }

    pub fn y(&self) -> u16 {
        self.y4 / 4
    }

    pub fn size(&self) -> u16 {
        if self.speed >= 8 { 2 } else { 1 }
    }

    /// Moves down one frame, now and then a pixel sideways, and starts again at
    /// the top once it reaches the bottom.
    pub fn fall(&mut self, seed: &mut u32) {
        let r = next_random(seed);
        self.y4 += self.speed;
        if r & 7 == 0 && self.x > 0 {
            self.x -= 1;
        } else if r & 7 == 1 && self.x < flash_map::BOOT_LOGO_WIDTH - 2 {
            self.x += 1;
        }
        if self.y() + self.size() > flash_map::BOOT_LOGO_HEIGHT {
            *self = Flake::spawn(seed, false);
        }
    }

    pub fn draw<D>(&self, lcd: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
    {
        let color = if self.size() == 2 { FG } else { Rgb565::new(20, 44, 26) };
        fill(lcd, self.x as i32, self.y() as i32, self.size() as i32, self.size() as i32, color);
    }
}

pub fn next_random(seed: &mut u32) -> u32 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *seed = x;
    x
}

pub fn draw_logo_chunk<D>(lcd: &mut D, y0: u16, chunk: &[u8])
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_logo_rect(lcd, 0, y0, flash_map::BOOT_LOGO_WIDTH, LOGO_CHUNK_ROWS, chunk);
}

/// Paints `w` by `h` logo pixels at `x`, `y` from their stored bytes, row by row.
pub fn draw_logo_rect<D>(lcd: &mut D, x: u16, y: u16, w: u16, h: u16, bytes: &[u8])
where
    D: DrawTarget<Color = Rgb565>,
{
    let area = Rectangle::new(
        Point::new(x as i32, y as i32),
        Size::new(w as u32, h as u32),
    );
    let pixels = bytes
        .chunks_exact(2)
        .map(|b| Rgb565::from(RawU16::new(u16::from_le_bytes([b[0], b[1]]))));
    lcd.fill_contiguous(&area, pixels).ok();
}
