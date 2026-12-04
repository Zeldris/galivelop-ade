//! The one place where brand tokens become Freya values.
use freya::prelude::Color;
use gvade_core::tokens::Rgba;

/// Converts a brand colour into Freya's colour.
pub fn color(c: Rgba) -> Color {
    Color::from_argb(c.a, c.r, c.g, c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_keeps_every_channel() {
        let c = color(Rgba::new(0x0d, 0x17, 0x1e, 0xb3));
        assert_eq!((c.a(), c.r(), c.g(), c.b()), (0xb3, 0x0d, 0x17, 0x1e));
    }
}
