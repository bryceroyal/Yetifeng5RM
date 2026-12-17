//! The colour scheme from `firmware-source/theme.rs` (shared with the apps),
//! as the `Rgb565` the firmware draws with.
use embedded_graphics::pixelcolor::Rgb565;

#[path = "../../theme.rs"]
mod scheme;
pub use scheme::METER_RAMP;

const fn c(v: u16) -> Rgb565 {
    Rgb565::new((v >> 11) as u8, ((v >> 5) & 0x3F) as u8, (v & 0x1F) as u8)
}

pub const BLACK: Rgb565 = c(scheme::BLACK);
pub const TEXT: Rgb565 = c(scheme::TEXT);
pub const BRIGHT: Rgb565 = c(scheme::BRIGHT);
pub const DIM: Rgb565 = c(scheme::DIM);
pub const LINE: Rgb565 = c(scheme::LINE);
pub const LIST_TEXT: Rgb565 = c(scheme::LIST_TEXT);
pub const SECOND: Rgb565 = c(scheme::SECOND);
pub const ALERT: Rgb565 = c(scheme::ALERT);
pub const RED: Rgb565 = c(scheme::RED);
pub const GREEN: Rgb565 = c(scheme::GREEN);
pub const GRAY: Rgb565 = c(scheme::GRAY);
pub const SELECT_BG: Rgb565 = c(scheme::SELECT_BG);
pub const SELECT_TEXT: Rgb565 = c(scheme::SELECT_TEXT);
pub const TITLE_BG: Rgb565 = c(scheme::TITLE_BG);
pub const TITLE_TEXT: Rgb565 = c(scheme::TITLE_TEXT);
