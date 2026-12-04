//! The one place where brand tokens become Freya values.
use freya::prelude::{Color, Shadow};
use gvade_core::tokens::{Rgba, Sombra};

/// Converts a brand colour into Freya's colour.
pub fn color(c: Rgba) -> Color {
    Color::from_argb(c.a, c.r, c.g, c.b)
}

/// Builds Freya's shadow from the `sombra` token, the only shadow of the brand.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the first floating panel (T4) is its first user")
)]
pub fn shadow(sombra: Sombra) -> Shadow {
    Shadow::new()
        .x(sombra.x)
        .y(sombra.y)
        .blur(sombra.blur)
        .spread(sombra.spread)
        .color(color(sombra.color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gvade_core::tokens::OSCURO;

    #[test]
    #[rustfmt::skip]
    fn shadow_is_built_from_the_sombra_token() {
        // brand: allowed, the test pins the values of the sombra token
        let expected = Shadow::new().x(0.).y(12.).blur(32.).spread(-18.).color(color(OSCURO.sombra.color));
        assert_eq!(shadow(OSCURO.sombra), expected);
    }

    #[test]
    fn color_keeps_every_channel() {
        let c = color(Rgba::new(0x0d, 0x17, 0x1e, 0xb3));
        // brand: allowed, the test pins the channels it converted
        assert_eq!((c.a(), c.r(), c.g(), c.b()), (0xb3, 0x0d, 0x17, 0x1e));
    }
}
