//! Byte map of the 168-byte settings record. It lives in the external flash
//! at `0x9000` (`addr::RADIO_IMFOS_ADDR`), kept as about 24 wear-levelled
//! copies, so its size can't change without every radio losing its saved
//! settings. Shared by the firmware and the SETTINGS app (`#[path]`), so
//! both take every position from here.
//!
//! | Bytes   | Use |
//! |---------|-----|
//! | 0-29    | The original settings (`flash_map::Settings`), except 2 and 11 |
//! | 30      | `LAYOUT_MARK` once the free bytes below have been cleared |
//! | 40-43   | ANI ID: `#` and three digits |
//! | 44-46   | Watch Priority channel: `P` and the channel number from 0 (u16 LE) |
//! | 56-65   | Bands: `N` (`M` before side B had its own), side A's band, custom range low, high (u32 LE) |
//! | 66      | Mic gain |
//! | 67      | RX de-emphasis (1 = off) |
//! | 69-70   | Brightness, contrast |
//! | 71      | Side B's band |
//! | `FREE`  | Unused, zero: take new settings from here |
//!
//! Bytes 40-167 first held two lines of start-up message text and a 48-note
//! start-up tune; 2 and 11 radio-wide busy lock and scramble (both are per
//! channel), 30-39 the start-up screen and sound and a SATELLITE location.

#![allow(dead_code)]

pub const BYTES: usize = 168;

/// Where the settings this firmware added start.
pub const EXT: usize = 40;

pub const LAYOUT: usize = 30;
pub const LAYOUT_MARK: u8 = b'L';

pub const ANI_ID: usize = 40;
pub const PRIORITY: usize = 44;
pub const BANDS: usize = 56;
pub const MIC_GAIN: usize = 66;
pub const DEEMPH: usize = 67;
pub const BRIGHT: usize = 69;
pub const CONTRAST: usize = 70;
pub const BAND_B: usize = 71;

/// Free bytes, cleared once when a record without `LAYOUT_MARK` is read.
pub const FREE: [(usize, usize); 6] = [(2, 3), (11, 12), (31, 40), (47, 56), (68, 69), (72, 168)];

/// Clears the free bytes of a record from before `LAYOUT_MARK` (old boot
/// text and tune) and marks it, so leftovers never read as new settings.
pub fn clear_free(buf: &mut [u8; BYTES]) {
    if buf[LAYOUT] == LAYOUT_MARK {
        return;
    }
    for &(from, to) in FREE.iter() {
        buf[from..to].fill(0);
    }
    buf[LAYOUT] = LAYOUT_MARK;
}
