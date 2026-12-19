//! The receive signal meter, shared by every screen that shows one: the main
//! screen, the scan screen (firmware) and the FM app. One layout and one set of
//! S-meter maths, so the meter looks and reads the same everywhere.
//!
//! The meter is a line at the bottom of the screen, under a rule: the signal
//! in dBm then "+NN" over S9 (or "SN" below it) on the left, and a 13-segment
//! bar on the right whose segments grow in height and take the theme's meter
//! colours.
#![allow(dead_code)]

/// Screen width the layout is for.
const SCREEN_W: i32 = 160;

/// The rule above the meter, and the meter's strip below it.
pub const RULE_Y: i32 = 106;
pub const TOP: i32 = RULE_Y + 2;
pub const H: i32 = 14;
/// Left edge of the text, and the bar's right margin.
pub const MARGIN: i32 = 6;
/// The text's top (5x8 font) and the bar's bottom row.
pub const TEXT_TOP: i32 = TOP + 3;
pub const BASE_Y: i32 = TOP + H - 2;

pub const SEGS: u8 = 13;
pub const SEG_PITCH: i32 = 5;
pub const SEG_W: i32 = 4;
pub const SEG_MAX_H: i32 = 10;
/// The bar's left edge.
pub const BAR_X: i32 = SCREEN_W - MARGIN - SEGS as i32 * SEG_PITCH + 1;

/// Pixels from the bar's left edge to where `dbm` falls on it, between
/// segment centres: 5 px per segment, so about 1.2 dB a pixel up to S9 and
/// 2 dB above it.
pub fn x_of(dbm: i32) -> i32 {
    let p = if dbm <= -93 {
        2 + (dbm + 141) * 40 / 48
    } else {
        42 + (dbm + 93) / 2
    };
    p.clamp(0, SEGS as i32 * SEG_PITCH - 2)
}

/// Height of segment `i` of a bar.
pub fn seg_h(i: u8) -> i32 {
    (i as i32 + 1).min(SEG_MAX_H)
}

fn map(v: i32, a: i32, b: i32, c: i32, d: i32) -> i32 {
    (v - a) * (d - c) / (b - a) + c
}

/// Lit segments (1..=13) for a signal: S1 to S9 over -141..-93 dBm, then
/// four more up to S9+40.
pub fn level_of(dbm: i32) -> u8 {
    let pos = (-dbm).clamp(53, 141);
    if pos >= 93 {
        map(pos, 141, 93, 1, 9).clamp(1, 9) as u8
    } else {
        (9 + map(pos, 93, 53, 0, 4).clamp(0, 4)) as u8
    }
}

pub fn s_number_of(dbm: i32) -> u8 {
    map((-dbm).clamp(53, 141), 141, 93, 1, 9).clamp(1, 9) as u8
}

pub fn over_s9_of(dbm: i32) -> i32 {
    (93 - (-dbm).clamp(53, 141)).max(0)
}

fn put(out: &mut [u8], n: &mut usize, s: &[u8]) {
    for &b in s {
        if *n < out.len() {
            out[*n] = b;
            *n += 1;
        }
    }
}

fn put_num(out: &mut [u8], n: &mut usize, mut v: u32) {
    let mut d = [0u8; 10];
    let mut i = d.len();
    loop {
        i -= 1;
        d[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    put(out, n, &d[i..]);
}

/// The meter's text into `out`, returning its length: "-67dBm +26",
/// "-120dBm S4", "--" with no signal, "LAST -98dBm" for the last signal heard
/// (`live` false), with "A "/"B " first when `side` is given.
pub fn label(out: &mut [u8], dbm: Option<i32>, live: bool, side: Option<u8>) -> usize {
    let mut n = 0;
    if !live {
        put(out, &mut n, b"LAST ");
    }
    if let Some(s) = side {
        put(out, &mut n, if s == 0 { b"A " } else { b"B " });
    }
    match dbm {
        None => put(out, &mut n, b"--"),
        Some(dbm) => {
            if dbm < 0 {
                put(out, &mut n, b"-");
            }
            put_num(out, &mut n, dbm.unsigned_abs());
            put(out, &mut n, b"dBm");
            if live {
                let over = over_s9_of(dbm);
                if over > 0 {
                    put(out, &mut n, b" +");
                    put_num(out, &mut n, over as u32);
                } else {
                    put(out, &mut n, b" S");
                    put_num(out, &mut n, s_number_of(dbm) as u32);
                }
            }
        }
    }
    n
}
