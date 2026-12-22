use super::font::FONT_10X16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

pub fn draw_programming<D>(target: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    target.fill_solid(&Rectangle::new(Point::new(0, 0), Size::new(160, 128)), super::theme::BLACK()).ok();

    let fg = super::theme::TEXT();
    // Centred on the text grid: rows 5-6 and 8-9 at 2x.
    super::font::text(target, "CPS", 65, 40 + FONT_10X16.baseline as i32, &FONT_10X16, fg, None);
    super::font::text(target, "PROGRAMMING", 25, 64 + FONT_10X16.baseline as i32, &FONT_10X16, fg, None);
}
