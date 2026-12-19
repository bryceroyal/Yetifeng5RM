//! COLORS: colour swatches for picking the interface highlight colour.
//!
//! Each row fills the screen width with one colour and shows its label in
//! white on the left, its RGB565 value in the middle, and the label again
//! in black on the right, so both text colours can be judged on the real
//! panel. Up/Down change page; Exit leaves.
#![no_std]
#![no_main]

use bf5rh_abi::{Api, AppEvent, AppResult};

const KEY_EXIT: u8 = 13;
const KEY_UP: u8 = 14;
const KEY_DOWN: u8 = 15;
const KIND_SINGLE: u8 = 2;
const KIND_REPEAT: u8 = 4;

const F6: u8 = 1; // 6x10
const WHITE: u16 = 0xFFFF;
const BLACK: u16 = 0x0000;
const GRAY: u16 = 0x8410;

const HEADER_H: i16 = 12;
const ROW_H: i16 = 14;
const ROWS: usize = 8;

/// 8-bit RGB to the panel's RGB565.
const fn rgb(r: u32, g: u32, b: u32) -> u16 {
    (((r * 31 + 127) / 255) << 11 | ((g * 63 + 127) / 255) << 5 | ((b * 31 + 127) / 255)) as u16
}

/// Named pages: title, then 8 (label, colour) rows.
const NAMED: [(&[u8], [(&[u8], u16); ROWS]); 3] = [
    (
        b"ANSI DARK",
        [
            (b"BLACK", rgb(0, 0, 0)),
            (b"MAROON", rgb(128, 0, 0)),
            (b"GREEN", rgb(0, 128, 0)),
            (b"OLIVE", rgb(128, 128, 0)),
            (b"NAVY", rgb(0, 0, 128)),
            (b"PURPLE", rgb(128, 0, 128)),
            (b"TEAL", rgb(0, 128, 128)),
            (b"SILVER", rgb(192, 192, 192)),
        ],
    ),
    (
        b"ANSI LIGHT",
        [
            (b"GRAY", rgb(128, 128, 128)),
            (b"RED", rgb(255, 0, 0)),
            (b"LIME", rgb(0, 255, 0)),
            (b"YELLOW", rgb(255, 255, 0)),
            (b"BLUE", rgb(0, 0, 255)),
            (b"FUCHSIA", rgb(255, 0, 255)),
            (b"AQUA", rgb(0, 255, 255)),
            (b"WHITE", rgb(255, 255, 255)),
        ],
    ),
    (
        // The reds the interface uses today, for comparison.
        b"IN USE NOW",
        [
            (b"MENU TTL", 11 << 11),
            (b"MENU SEL", 16 << 11),
            (b"MAIN ACC", 24 << 11 | 8 << 5 | 4),
            (b"APP TTL", 0x5800),
            (b"APP SEL", 0x8000),
            (b"TEXT HDR", 0x6000),
            (b"TEXT HI", 0xA000),
            (b"FOX BAR", 0xD000),
        ],
    ),
];

/// Hue pages: each row is the full colour scaled to 1/8 .. 8/8 brightness.
const HUES: [(&[u8], [u8; 3]); 11] = [
    (b"RED", [255, 0, 0]),
    (b"ORANGE", [255, 128, 0]),
    (b"YELLOW", [255, 255, 0]),
    (b"GREEN", [0, 255, 0]),
    (b"SEA GREEN", [0, 255, 128]),
    (b"CYAN", [0, 255, 255]),
    (b"AZURE", [0, 128, 255]),
    (b"BLUE", [0, 0, 255]),
    (b"VIOLET", [128, 0, 255]),
    (b"MAGENTA", [255, 0, 255]),
    (b"PINK", [255, 0, 128]),
];

const PERCENT: [&[u8]; ROWS] = [b"12%", b"25%", b"37%", b"50%", b"62%", b"75%", b"87%", b"100%"];

const PAGES: u8 = (NAMED.len() + HUES.len()) as u8;

static mut API_PTR: *const Api = core::ptr::null();
static mut PAGE: u8 = 0;
static mut DIRTY: bool = true;

#[no_mangle]
pub extern "C" fn app_entry(api: &Api, ev: AppEvent) -> AppResult {
    unsafe {
        API_PTR = api as *const Api;
    }
    match ev {
        AppEvent::Enter => {
            unsafe { DIRTY = true };
            AppResult::Continue
        }
        AppEvent::Draw => {
            if unsafe { DIRTY } {
                draw(api, unsafe { PAGE });
                unsafe { DIRTY = false };
            }
            AppResult::Continue
        }
        AppEvent::Key { id, kind } => {
            if kind != KIND_SINGLE && kind != KIND_REPEAT {
                return AppResult::Continue;
            }
            unsafe {
                match id {
                    KEY_EXIT if kind == KIND_SINGLE => return AppResult::Exit,
                    KEY_DOWN => {
                        PAGE = if PAGE + 1 >= PAGES { 0 } else { PAGE + 1 };
                        DIRTY = true;
                    }
                    KEY_UP => {
                        PAGE = if PAGE == 0 { PAGES - 1 } else { PAGE - 1 };
                        DIRTY = true;
                    }
                    _ => {}
                }
            }
            AppResult::Continue
        }
        AppEvent::Tick { .. } | AppEvent::Leave => AppResult::Continue,
    }
}

fn text(api: &Api, x: i16, y: i16, s: &[u8], fg: u16, bg: u16) {
    (api.draw_text)(x, y, s.as_ptr(), s.len() as u16, fg, bg, F6);
}

fn hex4(v: u16) -> [u8; 4] {
    let d = b"0123456789ABCDEF";
    [
        d[(v >> 12) as usize & 15],
        d[(v >> 8) as usize & 15],
        d[(v >> 4) as usize & 15],
        d[v as usize & 15],
    ]
}

fn draw(api: &Api, page: u8) {
    let p = page as usize;
    let title: &[u8] = if p < NAMED.len() { NAMED[p].0 } else { HUES[p - NAMED.len()].0 };

    (api.fill_rect)(0, 0, 160, HEADER_H as u16, BLACK);
    text(api, 2, 1, title, WHITE, BLACK);
    let n = page + 1;
    let num = [b'0' + n / 10, b'0' + n % 10, b'/', b'0' + PAGES / 10, b'0' + PAGES % 10];
    text(api, 128, 1, &num, GRAY, BLACK);

    for row in 0..ROWS {
        let (label, colour): (&[u8], u16) = if p < NAMED.len() {
            NAMED[p].1[row]
        } else {
            let [r, g, b] = HUES[p - NAMED.len()].1;
            let k = row as u32 + 1;
            (PERCENT[row], rgb(r as u32 * k / 8, g as u32 * k / 8, b as u32 * k / 8))
        };
        let y = HEADER_H + row as i16 * ROW_H;
        (api.fill_rect)(0, y, 160, ROW_H as u16, colour);
        text(api, 2, y + 2, label, WHITE, colour);
        text(api, 58, y + 2, &hex4(colour), WHITE, colour);
        text(api, 100, y + 2, label, BLACK, colour);
    }
    // Two pixel rows left under the last swatch.
    (api.fill_rect)(0, HEADER_H + ROWS as i16 * ROW_H, 160, 4, BLACK);
}

/// Small memory routines in place of the library's large ones.
#[path = "../../../tinymem.rs"]
mod tinymem;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        let ptr = API_PTR;
        if !ptr.is_null() {
            ((*ptr).app_fault)(0);
        }
    }
    loop {}
}
