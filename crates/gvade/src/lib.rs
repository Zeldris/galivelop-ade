//! Galivelop ADE desktop shell: views and input only; the domain lives in `gvade-core`.
use std::sync::Arc;

use freya::prelude::*;
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::tokens::{
    LETRA_150, OSCURO, VENTANA_DISENO_ALTO, VENTANA_DISENO_ANCHO, VENTANA_MINIMA_ALTO,
    VENTANA_MINIMA_ANCHO,
};

use model::{Model, SharedGit};

pub mod model;
pub mod strings;
mod theme;

/// The model of the interface (stub).
pub fn use_model(git: &SharedGit, state_file: Option<&StateFile>) -> State<Model> {
    use_state(|| Model::load(git.clone(), state_file.cloned()))
}

/// The root component of the window (stub).
pub fn app(git: SharedGit, state_file: Option<StateFile>) -> impl Fn() -> Element + 'static {
    move || {
        use_model(&git, state_file.as_ref());
        banner().into_element()
    }
}

fn banner() -> impl IntoElement {
    rect()
        .expanded()
        .center()
        .background(theme::color(OSCURO.fondo))
        .child(
            label()
                .text(gvade_core::banner())
                .font_size(LETRA_150)
                .color(theme::color(OSCURO.tinta)),
        )
}

/// The main window: opens at the design size and does not shrink below the minimum (Q-100).
pub fn window() -> WindowConfig {
    WindowConfig::new(app(Arc::new(GitCli::default()), StateFile::in_config_dir()))
        .with_title(gvade_core::app_name())
        .with_size(
            f64::from(VENTANA_DISENO_ANCHO),
            f64::from(VENTANA_DISENO_ALTO),
        )
        .with_min_size(
            f64::from(VENTANA_MINIMA_ANCHO),
            f64::from(VENTANA_MINIMA_ALTO),
        )
}

#[cfg(test)]
mod tests {
    use freya::prelude::*;
    use freya_testing::prelude::*;
    use gvade_core::tokens;

    use std::sync::Arc;

    use gvade_core::git::GitCli;

    /// The app with nothing remembered: the welcome screen, and nothing of the person's config.
    fn app() -> impl Fn() -> Element + 'static {
        super::app(Arc::new(GitCli::default()), None)
    }

    #[test]
    fn window_content_shows_the_core_banner() {
        let mut runner = launch_test(app());
        runner.sync_and_update();
        let expected = gvade_core::banner();
        let found = runner
            .find(|_, element| Label::try_downcast(element).filter(|label| label.text == expected));
        assert!(found.is_some(), "banner label missing");
    }

    #[test]
    fn window_opens_at_the_design_size_with_the_minimum_of_the_tokens() {
        // `WindowConfig` keeps its sizes private; its `Debug` output is the only way to read them.
        let config = format!("{:?}", super::window());
        let design = (
            f64::from(tokens::VENTANA_DISENO_ANCHO),
            f64::from(tokens::VENTANA_DISENO_ALTO),
        );
        let minimum = (
            f64::from(tokens::VENTANA_MINIMA_ANCHO),
            f64::from(tokens::VENTANA_MINIMA_ALTO),
        );
        assert!(
            config.contains(&format!(" size: {design:?},")),
            "window size is not the design size: {config}"
        );
        assert!(
            config.contains(&format!("min_size: Some({minimum:?})")),
            "window minimum is missing or differs: {config}"
        );
    }

    #[test]
    fn window_uses_the_dark_theme_colours() {
        let mut runner = launch_test(app());
        runner.sync_and_update();
        let ink = crate::theme::color(gvade_core::tokens::OSCURO.tinta);
        let found = runner.find(|_, element| {
            Label::try_downcast(element)
                .filter(|label| label.text_style_data.color == Some(ink.into()))
        });
        assert!(found.is_some(), "banner label is not in the ink colour");
    }
}
