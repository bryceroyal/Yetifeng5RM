use super::font::FONT_10X16 as FONT_2X;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::backdrop::{backdrop_line, draw_backdrop};
use super::{TextBuf, SCREEN_H, SCREEN_W};

use super::theme::BLACK as BG;
/// Unselected rows: dimmer than the main screen's text.
use super::theme::LIST_TEXT as FG;
/// Title: the selected row's colours inverted.
pub use super::theme::TITLE_BG as TITLE_BG;
pub use super::theme::SELECT_BG as SELECT_BG;

// On the text grid: the title and each row are 2x text, 16 high, so seven
// rows fill the screen below the title.
const ROW_HEIGHT: i32 = FONT_2X.character_size.height as i32;
const TITLE_HEIGHT: i32 = ROW_HEIGHT;
const LIST_TOP: i32 = TITLE_HEIGHT;
const VISIBLE_ROWS: usize = ((SCREEN_H - LIST_TOP) / ROW_HEIGHT) as usize;
const RIGHT_MARGIN: i32 = 0;
const LEFT: i32 = 0;

const ARROW_GAP: i32 = 0;

const TITLE_MAX: usize = 16;
const VALUE_MAX: usize = 18;

pub(crate) trait ListSource {
    fn row_count(&mut self) -> usize;
    /// Raw flash read, for the menu backdrop.
    fn read_flash(&mut self, addr: u32, buf: &mut [u8]);
    fn label(&mut self, index: usize, w: &mut dyn super::Sink);
    fn value(&mut self, _index: usize, _w: &mut dyn super::Sink) -> bool {
        false
    }
    fn cursor(&mut self, _index: usize) -> Option<usize> {
        None
    }
}

pub(crate) struct Cache {
    title: Option<TitleKey>,
    selected: Option<usize>,
    total: Option<usize>,
    scroll_top: Option<usize>,
    sel: Option<SelRender>,
}

#[derive(Clone, Copy, PartialEq)]
struct TitleKey {
    len: u8,
    buf: [u8; TITLE_MAX],
}

impl TitleKey {
    fn of(title: &str) -> Self {
        let b = title.as_bytes();
        let n = b.len().min(TITLE_MAX);
        let mut buf = [0u8; TITLE_MAX];
        buf[..n].copy_from_slice(&b[..n]);
        TitleKey { len: n as u8, buf }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct SelRender {
    show_arrows: bool,
    value: TextBuf<VALUE_MAX>,
    cursor: Option<usize>,
}

fn render_sel(
    source: &mut dyn ListSource,
    selected: usize,
    show_arrows: bool,
) -> SelRender {
    let mut value: TextBuf<VALUE_MAX> = TextBuf::new();
    let has_value = source.value(selected, &mut value);
    let cursor = if has_value {
        source.cursor(selected)
    } else {
        None
    };
    SelRender {
        show_arrows,
        value,
        cursor,
    }
}

impl Cache {
    pub fn new() -> Self {
        Cache {
            title: None,
            selected: None,
            total: None,
            scroll_top: None,
            sel: None,
        }
    }

    fn matches_title(&self, title: &str) -> bool {
        match self.title {
            Some(k) => {
                let n = k.len as usize;
                title.len() == n && k.buf[..n] == title.as_bytes()[..n]
            }
            None => false,
        }
    }
}

pub(crate) fn draw_list<D>(
    lcd: &mut D,
    title: &str,
    source: &mut dyn ListSource,
    selected: usize,
    show_arrows: bool,
    cache: &mut Cache,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let total = source.row_count();
    let top = scroll_top(total, selected);

    let title_changed = !cache.matches_title(title);
    let first = cache.selected.is_none() || title_changed;

    if first {
        draw_full(lcd, title, source, selected, show_arrows, total, top);
    } else {
        let prev_selected = cache.selected.unwrap();
        let prev_top = cache.scroll_top.unwrap();
        let prev_total = cache.total.unwrap();

        if top != prev_top || total != prev_total {
            for slot in 0..VISIBLE_ROWS {
                draw_row(
                    lcd,
                    source,
                    top + slot,
                    selected,
                    show_arrows,
                    total,
                    slot,
                );
            }
        } else if selected != prev_selected {
            draw_row(
                lcd,
                source,
                prev_selected,
                selected,
                show_arrows,
                total,
                slot_of(prev_selected, top),
            );
            draw_row(
                lcd,
                source,
                selected,
                selected,
                show_arrows,
                total,
                slot_of(selected, top),
            );
        } else {
            if cache.sel != Some(render_sel(source, selected, show_arrows)) {
                draw_row(
                    lcd,
                    source,
                    selected,
                    selected,
                    show_arrows,
                    total,
                    slot_of(selected, top),
                );
            }
        }
    }

    cache.title = Some(TitleKey::of(title));
    cache.selected = Some(selected);
    cache.total = Some(total);
    cache.scroll_top = Some(top);
    cache.sel = Some(render_sel(source, selected, show_arrows));
}

fn slot_of(index: usize, top: usize) -> usize {
    index - top
}

fn draw_full<D>(
    lcd: &mut D,
    title: &str,
    source: &mut dyn ListSource,
    selected: usize,
    show_arrows: bool,
    total: usize,
    top: usize,
) where
    D: DrawTarget<Color = Rgb565>,
{
    draw_title(lcd, title);

    for slot in 0..VISIBLE_ROWS {
        draw_row(lcd, source, top + slot, selected, show_arrows, total, slot);
    }
    let bottom = LIST_TOP + VISIBLE_ROWS as i32 * ROW_HEIGHT;
    draw_backdrop(
        lcd,
        &mut |addr, buf| source.read_flash(addr, buf),
        bottom,
        SCREEN_H - bottom,
    );
}

pub(crate) fn draw_title<D>(lcd: &mut D, title: &str)
where
    D: DrawTarget<Color = Rgb565>,
{
    lcd.fill_solid(&Rectangle::new(
        Point::new(0, 0),
        Size::new(SCREEN_W as u32, TITLE_HEIGHT as u32),
    ), BG()).ok();
    super::font::text(lcd, title, LEFT, FONT_2X.baseline as i32, &FONT_2X, super::theme::BRIGHT(), None);
    // The rule under the title, on its last pixel row.
    lcd.fill_solid(&Rectangle::new(
        Point::new(0, TITLE_HEIGHT - 1),
        Size::new(SCREEN_W as u32, 1),
    ), super::theme::LINE()).ok();
}

/// One screen line composed in RAM. Drawing calls land here and only pixels
/// on line `y` are kept, so a row reaches the screen once, background and text
/// together, instead of background first: that gap made the text flicker.
struct Line {
    y: i32,
    px: [Rgb565; SCREEN_W as usize],
}

impl Dimensions for Line {
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(Point::new(0, self.y), Size::new(SCREEN_W as u32, 1))
    }
}

impl DrawTarget for Line {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Rgb565>>,
    {
        for Pixel(p, c) in pixels {
            if p.y == self.y && p.x >= 0 && p.x < SCREEN_W {
                self.px[p.x as usize] = c;
            }
        }
        Ok(())
    }
}

fn draw_row<D>(
    lcd: &mut D,
    source: &mut dyn ListSource,
    index: usize,
    selected: usize,
    show_arrows: bool,
    total: usize,
    slot: usize,
) where
    D: DrawTarget<Color = Rgb565>,
{
    let row_top = LIST_TOP + slot as i32 * ROW_HEIGHT;
    let is_selected = index < total && index == selected;

    let mut label: TextBuf<20> = TextBuf::new();
    let mut value: TextBuf<VALUE_MAX> = TextBuf::new();
    let mut has_value = false;
    let mut cursor = None;
    if index < total {
        source.label(index, &mut label);
        has_value = source.value(index, &mut value);
        if has_value {
            cursor = source.cursor(index);
        }
    }
    let value = if has_value { Some(value.as_str()) } else { None };

    let mut line = Line {
        y: row_top,
        px: [SELECT_BG(); SCREEN_W as usize],
    };
    for y in row_top..row_top + ROW_HEIGHT {
        line.y = y;
        if is_selected {
            line.px = [SELECT_BG(); SCREEN_W as usize];
        } else {
            backdrop_line(&mut |addr, buf| source.read_flash(addr, buf), y, &mut line.px);
        }
        if index < total {
            draw_row_content(
                &mut line,
                label.as_str(),
                value,
                cursor,
                is_selected && show_arrows,
                row_top,
                if is_selected { super::theme::SELECT_TEXT() } else { FG() },
            );
        }
        let area = Rectangle::new(Point::new(0, y), Size::new(SCREEN_W as u32, 1));
        lcd.fill_contiguous(&area, line.px.iter().copied()).ok();
    }
}

/// A row's text, cursor and arrows, drawn over whatever background is there.
fn draw_row_content(
    lcd: &mut Line,
    label: &str,
    value: Option<&str>,
    cursor: Option<usize>,
    arrows: bool,
    row_top: i32,
    fg: Rgb565,
) {
    let baseline = row_top + FONT_2X.baseline as i32;
    let label_is_empty = label.is_empty();

    if !label_is_empty {
        // 16 cells a row: a value at the right wins, and the label stops a
        // cell short of it so long labels never run into it.
        let cols = (SCREEN_W / FONT_2X.character_size.width as i32) as usize;
        let room = match value {
            Some(v) => cols.saturating_sub(v.len() + if arrows { 3 } else { 1 }),
            None => cols,
        };
        // Labels are ASCII, so a byte cut is a character cut.
        line_text(lcd, label.get(..room).unwrap_or(label), LEFT, baseline, fg);
    }

    let Some(value) = value else {
        return;
    };
    if let Some(cursor) = cursor {
        if label_is_empty {
            draw_value_with_cursor_left(lcd, value, cursor, row_top, baseline, fg);
        } else {
            draw_value_with_cursor(lcd, value, cursor, row_top, baseline, fg);
        }
    } else if arrows {
        draw_editing_value(lcd, value, row_top, fg);
    } else if label_is_empty {
        draw_value_left(lcd, value, baseline, fg);
    } else {
        draw_value(lcd, value, baseline, fg);
    }
}

fn scroll_top(total: usize, selected: usize) -> usize {
    if total <= VISIBLE_ROWS {
        return 0;
    }
    let half = VISIBLE_ROWS / 2;
    selected.saturating_sub(half).min(total - VISIBLE_ROWS)
}

/// Draws `text` in `FONT_2X` onto `line`, the part of it that falls on the
/// line. Same placement as `Text::new(text, (x, baseline))`; reading the font
/// directly keeps a second copy of the library's text renderer out of flash.
fn line_text(line: &mut Line, text: &str, x: i32, baseline: i32, fg: Rgb565) {
    let font = &FONT_2X;
    let w = font.character_size.width as i32;
    let h = font.character_size.height as i32;
    let gy = line.y - (baseline - font.baseline as i32);
    if gy < 0 || gy >= h {
        return;
    }
    let mut cx = x;
    for c in text.chars() {
        let g = super::font::glyph(font, c);
        for dx in 0..w {
            let px = cx + dx;
            if (0..SCREEN_W).contains(&px) && super::font::lit(font, g, dx, gy) {
                line.px[px as usize] = fg;
            }
        }
        cx += w + font.character_spacing as i32;
    }
}

fn draw_value(lcd: &mut Line, text: &str, baseline_y: i32, fg: Rgb565) {
    let width = text.len() as i32 * FONT_2X.character_size.width as i32;
    line_text(lcd, text, SCREEN_W - RIGHT_MARGIN - width, baseline_y, fg);
}

fn draw_value_left(lcd: &mut Line, text: &str, baseline_y: i32, fg: Rgb565) {
    line_text(lcd, text, LEFT, baseline_y, fg);
}

fn draw_value_with_cursor(
    lcd: &mut Line,
    text: &str,
    cursor_index: usize,
    row_top: i32,
    baseline_y: i32,
    fg: Rgb565,
) {
    draw_value(lcd, text, baseline_y, fg);

    let char_w = FONT_2X.character_size.width as i32;
    let width = text.len() as i32 * char_w;
    let x0 = SCREEN_W - RIGHT_MARGIN - width;

    draw_cursor_box(lcd, text, cursor_index, x0, row_top, baseline_y, fg);
}

fn draw_value_with_cursor_left(
    lcd: &mut Line,
    text: &str,
    cursor_index: usize,
    row_top: i32,
    baseline_y: i32,
    fg: Rgb565,
) {
    draw_value_left(lcd, text, baseline_y, fg);
    draw_cursor_box(lcd, text, cursor_index, LEFT, row_top, baseline_y, fg);
}

fn draw_cursor_box(
    lcd: &mut Line,
    text: &str,
    cursor_index: usize,
    x0: i32,
    row_top: i32,
    baseline_y: i32,
    fg: Rgb565,
) {
    let char_w = FONT_2X.character_size.width as i32;

    let ch = text.chars().nth(cursor_index).unwrap_or(' ');
    let cursor_x = x0 + cursor_index as i32 * char_w;
    let inverted = if fg == FG() { BG() } else { FG() };
    // The box spans the whole row, so every line of it gets the fill.
    if (row_top..row_top + ROW_HEIGHT).contains(&lcd.y) {
        for x in cursor_x.max(0)..(cursor_x + char_w).min(SCREEN_W) {
            lcd.px[x as usize] = fg;
        }
    }

    let mut ch_buf = [0u8; 4];
    line_text(lcd, ch.encode_utf8(&mut ch_buf), cursor_x, baseline_y, inverted);
}

/// `'^'`/`'v'` glyphs stand in for up/down arrow triangles
fn draw_editing_value(lcd: &mut Line, text: &str, row_top: i32, fg: Rgb565) {
    let char_w = FONT_2X.character_size.width as i32;
    let value_width = text.len() as i32 * char_w;
    let total_width = char_w + ARROW_GAP + value_width + ARROW_GAP + char_w;
    let start_x = SCREEN_W - RIGHT_MARGIN - total_width;
    let baseline = row_top + FONT_2X.baseline as i32;

    line_text(lcd, "^", start_x, baseline, fg);
    let value_x = start_x + char_w + ARROW_GAP;
    line_text(lcd, text, value_x, baseline, fg);
    let down_x = value_x + value_width + ARROW_GAP;
    line_text(lcd, "v", down_x, baseline, fg);
}
