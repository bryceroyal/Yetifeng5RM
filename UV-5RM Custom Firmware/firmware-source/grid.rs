//! The screen's text grid for apps, shared by every app (each includes this
//! file as `grid`, next to `theme`): 5x8 cells, 32 across and 16 down.
//!
//! Text is the 5x8 font (`SMALL`, one cell) or the large font (`BIG`, 2x2
//! cells), which also draws frequencies (`DIG`, the same 10x16 size, and
//! `DIG2`, 20x32). A screen has a 2x title over a rule in rows 0-1, body text
//! on whole rows, key hints in the last rows, and lists of 2x rows (seven
//! below the title).
#![allow(dead_code)]

use bf5rh_abi::Api;

use super::theme;

pub const CW: i16 = 5;
pub const RH: i16 = 8;
pub const COLS: i16 = 32;
pub const ROWS: i16 = 16;
pub const W: i16 = 160;
pub const H: i16 = 128;

/// Font numbers for `draw_text`.
pub const SMALL: u8 = 0;
pub const BIG: u8 = 2;
pub const DIG: u8 = 4;
pub const DIG2: u8 = 5;

/// A list's rows: 2x text, 16 high, seven below the title.
pub const LIST_TOP: i16 = 2 * RH;
pub const LIST_ROW_H: i16 = 2 * RH;
pub const LIST_ROWS: usize = 7;

/// Width in pixels of `n` characters in `font`.
pub const fn width(n: usize, font: u8) -> i16 {
    n as i16 * match font {
        SMALL => CW,
        DIG2 => 4 * CW,
        _ => 2 * CW,
    }
}

/// Text with its top-left at pixel (`x`, `y`). Returns the x after it.
pub fn text(api: &Api, x: i16, y: i16, s: &[u8], fg: u16, bg: u16, font: u8) -> i16 {
    (api.draw_text)(x, y, s.as_ptr(), s.len() as u16, fg, bg, font) as i16
}

/// Text at cell (`col`, `row`).
pub fn at(api: &Api, col: i16, row: i16, s: &[u8], fg: u16, font: u8) -> i16 {
    text(api, col * CW, row * RH, s, fg, theme::BLACK, font)
}

/// Text ending at the right edge of the screen, its top in `row`.
pub fn right(api: &Api, row: i16, s: &[u8], fg: u16, font: u8) -> i16 {
    let x = W - width(s.len(), font);
    text(api, x, row * RH, s, fg, theme::BLACK, font);
    x
}

/// Clears whole rows.
pub fn clear_rows(api: &Api, row: i16, n: i16) {
    (api.fill_rect)(0, row * RH, W as u16, (n * RH) as u16, theme::BLACK);
}

/// The title: `name` at 2x in rows 0-1, over a rule on row 1's last pixel
/// line.
pub fn title(api: &Api, name: &[u8]) {
    clear_rows(api, 0, 2);
    at(api, 0, 0, name, theme::BRIGHT, BIG);
    rule(api);
}

/// The rule under the title (redraw it after drawing over row 1).
pub fn rule(api: &Api) {
    (api.fill_rect)(0, 2 * RH - 1, W as u16, 1, theme::LINE);
}

/// A note in the title's second row, right-aligned (state, rate, page):
/// opaque, so it can be redrawn in place; `clear` cells are blanked first.
pub fn title_note(api: &Api, s: &[u8], fg: u16, clear: i16) {
    (api.fill_rect)(W - clear * CW, RH, (clear * CW) as u16, (RH - 1) as u16, theme::BLACK);
    right(api, 1, s, fg, SMALL);
    rule(api);
}

/// Key hints in `row`, dim.
pub fn hint(api: &Api, row: i16, s: &[u8]) {
    clear_rows(api, row, 1);
    at(api, 0, row, s, theme::DIM, SMALL);
}

/// A tag: `s` in the background colour on a block of `color` at cell
/// (`col`, `row`). Returns the column after it and a cell's gap.
pub fn tag(api: &Api, col: i16, row: i16, s: &[u8], color: u16) -> i16 {
    let w = width(s.len(), SMALL) + 1;
    (api.fill_rect)(col * CW, row * RH, w as u16, (RH - 1) as u16, color);
    text(api, col * CW + 1, row * RH, s, theme::BLACK, color, SMALL);
    col + s.len() as i16 + 1
}

/// List row `slot` (0-6): `label` at the left and `value` at the right, both
/// at 2x, filled when `selected`. An empty row when both are empty.
pub fn list_row(api: &Api, slot: usize, label: &[u8], value: &[u8], selected: bool) {
    let y = LIST_TOP + slot as i16 * LIST_ROW_H;
    let (bg, fg) = if selected {
        (theme::SELECT_BG, theme::SELECT_TEXT)
    } else {
        (theme::BLACK, theme::LIST_TEXT)
    };
    (api.fill_rect)(0, y, W as u16, LIST_ROW_H as u16, bg);
    text(api, 0, y, label, fg, bg, BIG);
    if !value.is_empty() {
        text(api, W - width(value.len(), BIG), y, value, fg, bg, BIG);
    }
}

/// The first list index on screen with `selected` kept mid-list.
pub fn scroll_top(total: usize, selected: usize) -> usize {
    if total <= LIST_ROWS {
        return 0;
    }
    selected.saturating_sub(LIST_ROWS / 2).min(total - LIST_ROWS)
}
