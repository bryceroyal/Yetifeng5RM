use embedded_graphics::mono_font::ascii::FONT_9X18;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

pub fn draw_programming<D>(target: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    target.fill_solid(&Rectangle::new(Point::new(0, 0), Size::new(160, 128)), super::theme::BLACK()).ok();

    let fg = super::theme::TEXT();
    super::font::text(target, "CPS", 64, 40, &FONT_9X18, fg, None);
    super::font::text(target, "PROGRAMMING", 16, 72, &FONT_9X18, fg, None);
}
