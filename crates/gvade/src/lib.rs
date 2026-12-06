//! Galivelop ADE desktop shell: views and input only; the domain lives in `gvade-core`.
use std::sync::Arc;

use freya::prelude::*;
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::tokens::{
    ARBOL_ANCHO, FUENTE_DATOS, OSCURO, VENTANA_DISENO_ALTO, VENTANA_DISENO_ANCHO,
    VENTANA_MINIMA_ALTO, VENTANA_MINIMA_ANCHO,
};

use model::{Model, Screen, SharedGit};
use views::dialog::FolderPicker;
use views::keyboard;
use views::welcome::Welcome;
use views::workspace::Workspace;

pub mod model;
pub mod sessions;
pub mod strings;
mod theme;
pub mod views;

/// The model of the interface, loaded once from `state_file` and provided to every view below as `State<Model>`. The
/// jobs it queues, at load and after any later change, run off the UI thread and their answers come back to it (Q-92).
pub fn use_model(git: &SharedGit, state_file: Option<&StateFile>) -> State<Model> {
    let model = use_state(|| Model::load(git.clone(), state_file.cloned()));
    use_provide_context(move || model);
    use_side_effect(move || run_jobs(model));
    use_session_ticks(model);
    model
}

/// How often the events of the running sessions are read into the model.
const SESSION_TICK: std::time::Duration = std::time::Duration::from_millis(250);

fn use_session_ticks(model: State<Model>) {
    use_hook(move || {
        spawn_in_window(async move {
            loop {
                blocking::unblock(|| std::thread::sleep(SESSION_TICK)).await;
                // Peeking does not subscribe: only a tick that finds sessions writes.
                if model.peek().has_live_sessions() {
                    // Notifies only when the pump changed something.
                    model
                        .into_writable()
                        .write_if(|mut model| model.pump_sessions());
                }
            }
        });
    });
}

fn run_jobs(mut model: State<Model>) {
    // Reading subscribes to the model; it is written only when there is something to take.
    if !model.read().has_jobs() {
        return;
    }
    let jobs = model.write().take_jobs();
    for job in jobs {
        spawn_in_window(async move {
            let outcome = blocking::unblock(move || job.run()).await;
            model.write().apply(outcome);
        });
    }
}

/// Keeps the window's title as the model says: it counts the sessions that need input.
fn use_window_title(model: State<Model>) {
    use_side_effect(move || {
        let title = model.read().window_title();
        Platform::get().set_window_title(Platform::window_id(), title);
    });
}

/// The root component of the window, over the `git` and the state file it is given.
pub fn app(git: SharedGit, state_file: Option<StateFile>) -> impl Fn() -> Element + 'static {
    app_in(git, state_file, FolderPicker::native(), false, None)
}

/// [`app`] with the folder dialog it is given.
pub fn app_with(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
) -> impl Fn() -> Element + 'static {
    app_in(git, state_file, picker, false, None)
}

/// [`app_with`] offering `agents` in the new-session dialog instead of those found on the `PATH`.
pub fn app_offering(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
    agents: Vec<gvade_core::agent::offered::Offered>,
) -> impl Fn() -> Element + 'static {
    app_in(git, state_file, picker, false, Some(agents))
}

/// `retitle` keeps the title of a real window as the model says; a headless run has no window to retitle.
fn app_in(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
    retitle: bool,
    agents: Option<Vec<gvade_core::agent::offered::Offered>>,
) -> impl Fn() -> Element + 'static {
    move || {
        use_provide_context(|| picker.clone());
        let mut model = use_model(&git, state_file.as_ref());
        let given = agents.clone();
        use_hook(move || {
            if let Some(agents) = given {
                model.write().set_agents(agents);
            }
        });
        // Held here so that they outlive a visit to the welcome screen.
        let tree_width = use_state(|| ARBOL_ANCHO);
        let tree_hidden = use_state(|| false);
        keyboard::use_refresh_on_focus(model);
        if retitle {
            use_window_title(model);
        }
        let picker = picker.clone();
        let on_key = move |event: Event<KeyboardEventData>| {
            if let Some(wanted) = keyboard::shortcut(&event.key, event.modifiers) {
                keyboard::run(wanted, model, &picker, tree_hidden);
            }
        };
        let screen = match model.read().screen() {
            Screen::Welcome => Welcome.into_element(),
            Screen::Workspace => Workspace {
                tree_width,
                tree_hidden,
            }
            .into_element(),
        };
        let root = rect()
            .expanded()
            .background(theme::color(OSCURO.fondo))
            .color(theme::color(OSCURO.tinta))
            .on_global_key_down(on_key);
        FUENTE_DATOS
            .iter()
            .fold(root, |root, family| root.font_family(*family))
            .child(screen)
            .maybe_child(
                (model.read().screen() == Screen::Workspace
                    && model.read().new_session().is_some())
                .then_some(views::new_session::NewSessionDialog),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace && model.read().cleanup().is_some())
                    .then_some(views::cleanup::CleanupView),
            )
            .maybe_child(
                model
                    .read()
                    .pending_close()
                    .is_some()
                    .then_some(views::close_confirm::CloseConfirm),
            )
            .into_element()
    }
}

/// The main window: opens at the design size and does not shrink below the minimum (Q-100).
pub fn window() -> WindowConfig {
    WindowConfig::new(app_in(
        Arc::new(GitCli::default()),
        StateFile::in_config_dir(),
        FolderPicker::native(),
        true,
        None,
    ))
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
