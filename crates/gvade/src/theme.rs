//! The one place where brand tokens become Freya values.
use freya::engine::prelude::{Paint, PaintStyle, PathBuilder, SkColor, SkRect};
use freya::prelude::{Color, Fill, Shadow};
// brand: allowed, the one place the brand draws by hand: the grid and the chamfer
use freya::prelude::{FillRenderContext, RenderCallback, RenderTarget};
use freya::terminal::Palette;
use gvade_core::tokens::{CHAFLAN_PEQUENO, ESPACIO_4, OSCURO, RETICULA, Rgba, Sombra, Terminal};

/// Converts a brand colour into Freya's colour.
pub fn color(c: Rgba) -> Color {
    Color::from_argb(c.a, c.r, c.g, c.b)
}

/// The palette of the terminal panel, from the `terminal` tokens of a theme.
pub fn terminal_palette(terminal: Terminal) -> Palette {
    Palette {
        ansi: terminal.ansi.map(color),
        cursor: color(terminal.cursor),
        cursor_text: color(terminal.cursor_text),
    }
}

/// The selection of the terminal panel: the token, see-through, because the widget paints it over the text.
pub fn terminal_selection(terminal: Terminal) -> Color {
    // brand: allowed, only the opacity changes, so that the selected text stays readable
    color(terminal.selection_background).with_a(0x80)
}

/// Builds Freya's shadow from the `sombra` token, the only shadow of the brand.
pub fn shadow(sombra: Sombra) -> Shadow {
    let (x, y, blur, spread) = (sombra.x, sombra.y, sombra.blur, sombra.spread);
    // brand: allowed, the one place a shadow is built, from the sombra token
    Shadow::from((x, y, blur, spread, color(sombra.color)))
}

fn paint(c: Rgba) -> Paint {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    // brand: allowed, converts a token for the canvas
    paint.set_color(SkColor::from_argb(c.a, c.r, c.g, c.b));
    paint
}

/// The ground with the grid of [`RETICULA`] pixels, for empty screens (docs/marca.md).
pub fn grid() -> Fill {
    // brand: allowed, the grid has no Freya value; it is drawn from the tokens
    Fill::Callback(RenderCallback::new(|context: &mut FillRenderContext| {
        // brand: allowed, the grid is a background
        let RenderTarget::Background { canvas, .. } = context.target else {
            return;
        };
        let (width, height) = (context.size.width, context.size.height);
        canvas.draw_rect(SkRect::from_wh(width, height), &paint(OSCURO.fondo));
        let mut line = paint(OSCURO.filete);
        line.set_anti_alias(false);
        let mut x = 0.;
        while x < width {
            canvas.draw_rect(SkRect::from_xywh(x, 0., 1., height), &line);
            x += RETICULA;
        }
        let mut y = 0.;
        while y < height {
            canvas.draw_rect(SkRect::from_xywh(0., y, width, 1.), &line);
            y += RETICULA;
        }
    }))
}

/// The background of a button: `ground` with the chamfer at the top right, outlined when it has the keyboard focus.
pub fn chamfer(ground: Rgba, focused: bool) -> Fill {
    // brand: allowed, the chamfer has no Freya value; it is drawn from the tokens
    Fill::Callback(RenderCallback::new(
        // brand: allowed, the context of the chamfer callback
        move |context: &mut FillRenderContext| {
            // brand: allowed, the chamfer is a background
            let RenderTarget::Background { canvas, .. } = context.target else {
                return;
            };
            let (width, height) = (context.size.width, context.size.height);
            let mut outline = PathBuilder::new();
            outline.move_to((0., 0.));
            outline.line_to((width - CHAFLAN_PEQUENO, 0.));
            outline.line_to((width, CHAFLAN_PEQUENO));
            outline.line_to((width, height));
            outline.line_to((0., height));
            outline.close();
            let path = outline.detach();
            canvas.draw_path(&path, &paint(ground));
            if focused {
                let mut ring = paint(OSCURO.acento_texto);
                ring.set_style(PaintStyle::Stroke);
                // Half of the stroke falls outside the path and is clipped.
                ring.set_stroke_width(ESPACIO_4);
                canvas.draw_path(&path, &ring);
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya::terminal::{AnsiColor, NamedColor, map_ansi_color_with};
    use gvade_core::tokens::{CLARO, OSCURO};

    #[test]
    fn patched_terminal_maps_named_colours_and_cursor_to_the_brand_of_both_themes() {
        // In ANSI order, the order of the `ansi` token.
        let names = [
            NamedColor::Black,
            NamedColor::Red,
            NamedColor::Green,
            NamedColor::Yellow,
            NamedColor::Blue,
            NamedColor::Magenta,
            NamedColor::Cyan,
            NamedColor::White,
            NamedColor::LightBlack,
            NamedColor::LightRed,
            NamedColor::LightGreen,
            NamedColor::LightYellow,
            NamedColor::LightBlue,
            NamedColor::LightMagenta,
            NamedColor::LightCyan,
            NamedColor::LightWhite,
        ];
        for (theme_name, theme) in [("oscuro", OSCURO), ("claro", CLARO)] {
            let tokens = theme.terminal;
            let palette = terminal_palette(tokens);
            let (fg, bg) = (color(tokens.foreground), color(tokens.background));
            let map = |name| map_ansi_color_with(AnsiColor::Named(name), fg, bg, Some(&palette));
            for (name, expected) in names.into_iter().zip(tokens.ansi) {
                assert_eq!(map(name), color(expected), "{theme_name} {name:?}");
            }
            assert_eq!(
                map(NamedColor::Cursor),
                color(tokens.cursor),
                "{theme_name} cursor"
            );
            assert_eq!(
                palette.cursor_text,
                color(tokens.cursor_text),
                "{theme_name} cursor text"
            );
        }
    }

    #[test]
    #[rustfmt::skip]
    fn shadow_is_built_from_the_sombra_token() {
        // brand: allowed, the test pins the values of the sombra token
        let expected = Shadow::new().x(0.).y(12.).blur(32.).spread(-18.).color(color(OSCURO.sombra.color));
        assert_eq!(shadow(OSCURO.sombra), expected);
    }

    #[test]
    fn color_keeps_every_channel() {
        // brand: allowed, the test builds a colour to check the conversion
        let c = color(Rgba::new(0x0d, 0x17, 0x1e, 0xb3));
        // brand: allowed, the test pins the channels it converted
        assert_eq!((c.a(), c.r(), c.g(), c.b()), (0xb3, 0x0d, 0x17, 0x1e));
    }
}
