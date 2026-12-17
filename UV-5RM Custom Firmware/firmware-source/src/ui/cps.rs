use embedded_graphics::mono_font::ascii::FONT_9X18;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

pub fn draw_programming<D>(target: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    Rectangle::new(Point::new(0, 0), Size::new(160, 128))
        .into_styled(PrimitiveStyle::with_fill(super::theme::BLACK()))
        .draw(target)
        .ok();

    let fg = super::theme::TEXT();
    super::font::text(target, "CPS", 64, 40, &FONT_9X18, fg, None);
    super::font::text(target, "PROGRAMMING", 16, 72, &FONT_9X18, fg, None);
}
