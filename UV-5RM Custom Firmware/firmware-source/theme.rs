//! Colour roles, shared by the firmware (`src/ui/theme.rs`), every app (each
//! includes this file as `theme`) and SETTINGS' THEME row.
//!
//! Apps draw with these values as they are. The firmware swaps each one for
//! the selected theme's colour as the app draws, so apps follow the theme
//! without being rebuilt. The values are the built-in PHOSPHOR theme's, except
//! where two roles share a colour there: those differ in the lowest bits so the
//! firmware can tell them apart, which nobody can see.
//!
//! Themes themselves are text files (`themes/*.txt`), installed with
//! `source-changes/install_themes.py`.
#![allow(dead_code)]

/// The screen background.
pub const BLACK: u16 = 0x0000;
/// Normal text.
pub const TEXT: u16 = 0xCB60;
/// Highlights.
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
/// App transmit indicators and trigger lines.
pub const RED: u16 = 0xF800;
/// Battery bars.
pub const GREEN: u16 = 0x37E6;
/// Battery voltage.
pub const GRAY: u16 = 0x738E;
/// Selected rows and the selected A/B side.
pub const SELECT_BG: u16 = 0xFD01;
pub const SELECT_TEXT: u16 = 0x0001;
/// Title bars.
pub const TITLE_BG: u16 = 0x0002;
pub const TITLE_TEXT: u16 = 0xFD02;

/// Apps draw signal meter segment `i` with the value `METER_KEY + i`.
pub const METER_KEY: u16 = 0x0003;
/// Number of colours in a theme: the 15 roles above, the menu backdrop's tint
/// and the 13 signal meter segments, in this order.
pub const ROLES: usize = 29;
pub const ROLE_BACKDROP: usize = 15;
pub const ROLE_METER: usize = 16;
pub const METER_SEGMENTS: usize = 13;
/// The values apps draw with, in role order.
pub const KEYS: [u16; ROLE_BACKDROP] = [
    BLACK, TEXT, BRIGHT, DIM, LINE, LIST_TEXT, SECOND, ALERT, RED, GREEN, GRAY, SELECT_BG,
    SELECT_TEXT, TITLE_BG, TITLE_TEXT,
];

/// The built-in theme, used when none are installed.
pub const PHOSPHOR: [u16; ROLES] = [
    0x0000, 0xCB60, 0xFD00, 0x8A40, 0x38E0, 0xA2A0, 0xAAA0, 0xF904, 0xF800, 0x37E6, 0x738E,
    0xFD00, 0x0000, 0x0000, 0xFD00, // select bg/text, title bg/text
    0x2AE5, // backdrop tint
    0x6180, 0x71E0, 0x8240, 0x92A0, 0xAB00, 0xBB60, 0xCBC0, 0xDC40, 0xECA0, 0xFD00, 0xBDE2,
    0x76E4, 0x37E6,
];

/// Installed themes, in the radio's external flash (the apps' data area):
/// a 16-byte header (`MAGIC`, then the count), then one `ENTRY_BYTES` record
/// per theme: a 16-byte space-padded name, then its `ROLES` colours as
/// little-endian RGB565.
pub const THEMES_ADDR: u32 = 0x1E_0000;
pub const MAGIC: [u8; 4] = *b"THM1";
pub const HEADER_BYTES: u32 = 16;
pub const NAME_BYTES: usize = 16;
pub const ENTRY_BYTES: u32 = 80;
pub const MAX_THEMES: u8 = 50;
/// The selected theme's number, in its own sector. Each choice is written to
/// the next unused byte and the sector is erased only once it is full, so
/// changing themes wears the flash 4096 times less than rewriting one byte.
/// The latest choice is the last byte written.
pub const SELECTED_ADDR: u32 = 0x1E_1000;
pub const SELECTED_BYTES: u32 = 4096;

/// How many bytes of the selection sector are written: they are always a
/// prefix, so a binary search finds the end in 12 one-byte reads.
pub fn selection_len(mut read: impl FnMut(u32) -> u8) -> u32 {
    let (mut lo, mut hi) = (0, SELECTED_BYTES);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if read(SELECTED_ADDR + mid) != 0xFF {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

pub const fn entry_addr(i: u8) -> u32 {
    THEMES_ADDR + HEADER_BYTES + i as u32 * ENTRY_BYTES
}
