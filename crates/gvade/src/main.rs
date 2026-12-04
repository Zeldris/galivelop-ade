//! Galivelop ADE desktop shell: views and input only; the domain lives in `gvade-core`.
use freya::prelude::*;
use gvade_core::tokens::OSCURO;

mod theme;

fn app() -> impl IntoElement {
    rect()
        .expanded()
        .center()
        .background(theme::color(OSCURO.fondo))
        .child(
            label()
                .text(gvade_core::banner())
                .font_size(24.)
                .color(theme::color(OSCURO.tinta)),
        )
}

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(app)
                .with_title(gvade_core::app_name())
                .with_size(1280., 800.),
        ),
    );
}

#[cfg(test)]
mod tests {
    use freya::prelude::*;
    use freya_testing::prelude::*;

    use super::app;

    #[test]
    fn window_content_shows_the_core_banner() {
        let mut runner = launch_test(app);
        runner.sync_and_update();
        let expected = gvade_core::banner();
        let found = runner
            .find(|_, element| Label::try_downcast(element).filter(|label| label.text == expected));
        assert!(found.is_some(), "banner label missing");
    }

    #[test]
    fn window_uses_the_dark_theme_colours() {
        let mut runner = launch_test(app);
        runner.sync_and_update();
        let ink = crate::theme::color(gvade_core::tokens::OSCURO.tinta);
        let found = runner.find(|_, element| {
            Label::try_downcast(element)
                .filter(|label| label.text_style_data.color == Some(ink.into()))
        });
        assert!(found.is_some(), "banner label is not in the ink colour");
    }
}
