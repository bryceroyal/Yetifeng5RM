use super::list::{draw_list, Cache, ListSource};
use crate::app;
use super::font::FONT_5X8;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

struct LauncherSource<'a, 'b>(&'a mut app::App<'b>);

impl<'a, 'b> ListSource for LauncherSource<'a, 'b> {
    fn row_count(&mut self) -> usize {
        self.0.launcher_item_count()
    }

    fn read_flash(&mut self, addr: u32, buf: &mut [u8]) {
        self.0.storage_mut().read_raw(addr, buf);
    }

    fn label(&mut self, index: usize, w: &mut dyn super::Sink) {
        self.0.launcher_label_at(index, w);
    }

    fn value(&mut self, index: usize, w: &mut dyn super::Sink) -> bool {
        if self.0.launcher_available_at(index) {
            false
        } else {
            let _ = w.write_str("----");
            true
        }
    }
}

pub fn draw_app_menu<D>(lcd: &mut D, app: &mut app::App, cache: &mut Cache)
where
    D: DrawTarget<Color = Rgb565>,
{
    let index = app.launcher_index();
    let mut source = LauncherSource(app);
    draw_list(lcd, "MENU", &mut source, index, false, cache);

    let err = crate::app::overlay::take_load_err();
    if err != 0 {
        use super::Sink;
        let mut buf: crate::ui::TextBuf<16> = crate::ui::TextBuf::new();
        let _ = buf.write_str("LDERR ");
        super::put_dec(&mut buf, err as u32);
        let y = crate::drivers::st7735::HEIGHT as i32 - 8 + FONT_5X8.baseline as i32;
        super::font::text(lcd, buf.as_str(), 0, y, &FONT_5X8, super::theme::RED(), None);
    }
}
