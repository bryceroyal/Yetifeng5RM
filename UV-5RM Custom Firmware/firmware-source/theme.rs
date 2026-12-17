//! The colour scheme: the one place the interface's colours are set.
//!
//! RGB565 values, shared by the firmware (`src/ui/theme.rs` turns them into
//! `Rgb565`) and by every app (each includes this file as `theme`). Changing a
//! value here and rebuilding the firmware and apps recolours the whole radio.
//! Amber phosphor: amber text on black, red only for transmit and warnings.
#![allow(dead_code)]

pub const BLACK: u16 = 0x0000;
/// Normal text.
pub const TEXT: u16 = 0xCB60;
/// Highlights; also the selected row's background and the titles' text.
pub const BRIGHT: u16 = 0xFD00;
/// Secondary text and hints.
pub const DIM: u16 = 0x8A40;
/// Rules, grids and unlit meter segments.
pub const LINE: u16 = 0x38E0;
/// Unselected menu rows.
pub const LIST_TEXT: u16 = 0xA2A0;
/// The unselected side's frequency on the main screen.
pub const SECOND: u16 = 0xAAA0;
/// Transmit and warnings.
pub const ALERT: u16 = 0xF904;
/// Pure red, for app transmit indicators and trigger lines.
pub const RED: u16 = 0xF800;
/// Phosphor green: battery bars and the top of the signal meter.
pub const GREEN: u16 = 0x37E6;
/// Battery voltage.
pub const GRAY: u16 = 0x738E;

/// Selected rows and the selected A/B side: black on bright amber.
pub const SELECT_BG: u16 = BRIGHT;
pub const SELECT_TEXT: u16 = BLACK;
/// Titles: the selected row inverted.
pub const TITLE_BG: u16 = BLACK;
pub const TITLE_TEXT: u16 = BRIGHT;

/// Signal meter segments, weakest first: dark amber up to bright amber, then
/// on to phosphor green.
pub const METER_RAMP: [u16; 13] = [
    0x6180, 0x71E0, 0x8240, 0x92A0, 0xAB00, 0xBB60, 0xCBC0, 0xDC40, 0xECA0, 0xFD00, 0xBDE2,
    0x76E4, 0x37E6,
];
