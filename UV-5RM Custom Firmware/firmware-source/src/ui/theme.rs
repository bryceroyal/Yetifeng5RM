//! The selected theme's colours, as the firmware draws with them.
//!
//! The roles and the built-in PHOSPHOR theme are in `firmware-source/theme.rs`
//! (shared with the apps). Installed themes are read from external flash at
//! boot and whenever SETTINGS changes the selection.
#![allow(non_snake_case)]
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;

#[path = "../../theme.rs"]
pub(crate) mod scheme;
use scheme::*;

/// In its own RAM section, after the app area (see memory.x): apps are linked
/// to a fixed address, so the firmware's other RAM must not grow.
/// Set by `reset` at power-on, before anything is drawn.
#[link_section = ".theme"]
static mut CUR: [u16; ROLES] = [0; ROLES];

/// Starts on the built-in theme; `load` then reads the selected one.
pub fn reset() {
    unsafe { *core::ptr::addr_of_mut!(CUR) = PHOSPHOR };
}

#[inline(always)]
fn role(i: usize) -> u16 {
    unsafe { (*core::ptr::addr_of!(CUR))[i] }
}

fn c(i: usize) -> Rgb565 {
    Rgb565::from(RawU16::new(role(i)))
}

pub fn BLACK() -> Rgb565 { c(0) }
pub fn TEXT() -> Rgb565 { c(1) }
pub fn BRIGHT() -> Rgb565 { c(2) }
pub fn DIM() -> Rgb565 { c(3) }
pub fn LINE() -> Rgb565 { c(4) }
pub fn LIST_TEXT() -> Rgb565 { c(5) }
pub fn SECOND() -> Rgb565 { c(6) }
pub fn ALERT() -> Rgb565 { c(7) }
pub fn RED() -> Rgb565 { c(8) }
pub fn GREEN() -> Rgb565 { c(9) }
pub fn GRAY() -> Rgb565 { c(10) }
pub fn SELECT_BG() -> Rgb565 { c(11) }
pub fn SELECT_TEXT() -> Rgb565 { c(12) }
pub fn TITLE_BG() -> Rgb565 { c(13) }
pub fn TITLE_TEXT() -> Rgb565 { c(14) }
/// The menu backdrop's brightest colour; darkest is the background.
pub fn BACKDROP() -> u16 { role(ROLE_BACKDROP) }

/// Signal meter segment `i` (0 = weakest).
pub fn meter(i: usize) -> Rgb565 {
    c(ROLE_METER + i.min(METER_SEGMENTS - 1))
}

/// The colour to draw for a value an app asked for: role values become the
/// theme's colours, anything else is drawn as asked.
pub fn remap(v: u16) -> u16 {
    let m = v.wrapping_sub(METER_KEY) as usize;
    if m < METER_SEGMENTS {
        return role(ROLE_METER + m);
    }
    match KEYS.iter().position(|&k| k == v) {
        Some(i) => role(i),
        None => v,
    }
}

/// Whether a flash write at `addr` touches the themes or the selection.
pub fn is_theme_addr(addr: u32) -> bool {
    (THEMES_ADDR..SELECTED_ADDR + 0x1000).contains(&addr)
}

/// Loads the selected installed theme, or PHOSPHOR if none is installed or
/// the record is unreadable.
pub fn load(read: &mut dyn FnMut(u32, &mut [u8])) {
    let mut cur = PHOSPHOR;
    let mut head = [0u8; 5];
    read(THEMES_ADDR, &mut head);
    let count = head[4];
    if head[..4] == MAGIC && (1..=MAX_THEMES).contains(&count) {
        let mut byte = |a: u32| {
            let mut b = [0u8; 1];
            read(a, &mut b);
            b[0]
        };
        let used = selection_len(&mut byte);
        let sel = if used > 0 { byte(SELECTED_ADDR + used - 1) } else { 0 };
        let i = if sel < count { sel } else { 0 };
        let mut rec = [0u8; ROLES * 2];
        read(entry_addr(i) + NAME_BYTES as u32, &mut rec);
        for (r, b) in cur.iter_mut().zip(rec.chunks_exact(2)) {
            *r = u16::from_le_bytes([b[0], b[1]]);
        }
    }
    unsafe { *core::ptr::addr_of_mut!(CUR) = cur };
}
