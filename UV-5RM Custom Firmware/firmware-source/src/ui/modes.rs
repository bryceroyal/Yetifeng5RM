use super::backdrop::draw_backdrop;
use super::list::{draw_list, Cache, ListSource};
use super::{TextBuf, SCREEN_H};
use crate::app::{self, band_count, band_label, label_str, menu_row, BAND_NAME};
use super::{put_0, put_dec, Sink};
use super::font::{FONT_5X8, FONT_10X16};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use super::theme::TEXT as FG;
use super::theme::DIM as DIM;
use super::theme::BRIGHT as ACTIVE;
use super::theme::ALERT as ALERT;

/// Rows: ALL, each band made on the PC, then CUSTOM RANGE.
struct ModeSource<'a, 'b> {
    current: usize,
    count: u8,
    app: &'a mut app::App<'b>,
}

impl<'a, 'b> ListSource for ModeSource<'a, 'b> {
    fn row_count(&mut self) -> usize {
        self.count as usize + 2
    }

    fn read_flash(&mut self, addr: u32, buf: &mut [u8]) {
        self.app.storage_mut().read_raw(addr, buf);
    }

    fn label(&mut self, index: usize, w: &mut dyn Sink) {
        if index == 0 {
            let _ = w.write_str("ALL");
        } else if index <= self.count as usize {
            if let Some(l) = band_label(self.app.storage_mut(), index as u8) {
                let _ = w.write_str(label_str(&l[..BAND_NAME]));
            }
        } else {
            let _ = w.write_str("CUSTOM RANGE");
        }
    }

    fn value(&mut self, index: usize, w: &mut dyn Sink) -> bool {
        if index == self.current {
            let _ = w.write_str("*");
            true
        } else {
            false
        }
    }
}

pub fn draw_menu<D>(lcd: &mut D, app: &mut app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let index = app.mode_menu_index();
    let count = band_count(app.storage_mut());
    let mut source = ModeSource {
        current: menu_row(count, app.chan_mode_index() as u8),
        count,
        app,
    };
    draw_list(lcd, "MODE", &mut source, index, false, cache);
}

#[derive(Clone, Copy, PartialEq)]
struct RangeSnapshot {
    stage: u8,
    err: bool,
    lo: u32,
    hi: u32,
    step: u32,
    typed: TextBuf<8>,
    typed_len: usize,
}

pub struct RangeCache {
    snap: Option<RangeSnapshot>,
}

impl RangeCache {
    pub fn new() -> Self {
        RangeCache { snap: None }
    }
}

/// 5x8 text in text-grid row `row`.
fn small<D>(lcd: &mut D, s: &str, row: i32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565>,
{
    super::font::text(lcd, s, 0, row * 8 + FONT_5X8.baseline as i32, &FONT_5X8, color, None);
}

/// A label in row `row` and its value in digits beside it (rows `row` and
/// `row + 1`).
fn field<D>(lcd: &mut D, label: &str, value: &str, row: i32, active: bool)
where
    D: DrawTarget<Color = Rgb565>,
{
    let color = if active { ACTIVE() } else { FG() };
    small(lcd, label, row, color);
    super::font::digits(lcd, value, 60, row * 8, 1, color, super::theme::BLACK());
}

pub fn draw_range<D>(lcd: &mut D, app: &mut app::App, cache: &mut RangeCache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let mut typed: TextBuf<8> = TextBuf::new();
    if app.range_input_len() > 0 {
        app.range_input_write(&mut typed);
    }
    let (lo, hi) = app.range_hz();
    let snap = RangeSnapshot {
        stage: app.range_stage(),
        err: app.range_err(),
        lo,
        hi,
        step: app.range_step_deci_hz(),
        typed,
        typed_len: app.range_input_len(),
    };
    if cache.snap == Some(snap) {
        return;
    }
    cache.snap = Some(snap);

    draw_backdrop(
        lcd,
        &mut |addr, buf| app.storage_mut().read_raw(addr, buf),
        0,
        SCREEN_H,
    );
    super::list::draw_title(lcd, "RANGE");
    super::font::text(lcd, "MHZ", 11 * 5, 8 + FONT_5X8.baseline as i32, &FONT_5X8, DIM(), None);

    for (stage, label, hz, y) in [(0u8, "START", lo, 3), (1u8, "STOP", hi, 6)] {
        let mut value: TextBuf<8> = TextBuf::new();
        if snap.stage == stage && snap.typed_len > 0 {
            value.write_str(typed.as_str()).ok();
        } else {
            put_dec(&mut value, hz / 1_000_000);
            value.write_str(".").ok();
            put_0(&mut value, hz / 1000 % 1000, 3);
        }
        field(lcd, label, value.as_str(), y, snap.stage == stage);
    }

    let mut step: TextBuf<20> = TextBuf::new();
    step.write_str("STEP ").ok();
    put_dec(&mut step, (snap.step / 100) as u32);
    step.write_str(".").ok();
    put_0(&mut step, (snap.step % 100) as u32, 2);
    step.write_str(" KHZ UP/DN").ok();
    small(lcd, step.as_str(), 9, FG());

    if snap.err {
        small(lcd, "BAD RANGE, TRY AGAIN", 11, ALERT());
    }
    small(lcd, "MENU NEXT  EXIT BACK", 15, DIM());
}
