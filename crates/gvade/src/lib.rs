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
use sessions::TrustGate;
use views::dialog::FolderPicker;
use views::keyboard;
use views::welcome::Welcome;
use views::workspace::Workspace;

pub mod github;
pub mod github_create;
pub mod github_login;
pub mod github_pulls;
pub mod lang;
pub mod model;
pub mod sessions;
pub mod strings;
mod theme;
pub mod views;

/// The model of the interface, loaded once from `state_file` and provided to every view below as `State<Model>`. The
/// jobs it queues, at load and after any later change, run off the UI thread and their answers come back to it (Q-92).
pub fn use_model(git: &SharedGit, state_file: Option<&StateFile>) -> State<Model> {
    use_model_with_exit(git, state_file, None)
}

fn use_model_with_exit(
    git: &SharedGit,
    state_file: Option<&StateFile>,
    exit: Option<ExitGate>,
) -> State<Model> {
    let model = use_state(|| Model::load(git.clone(), state_file.cloned()));
    use_provide_context(move || model);
    use_side_effect(move || run_jobs(model));
    use_session_ticks(model, exit);
    model
}

/// How long an exit ask may go unhandled before the window closes anyway (the app hung).
const EXIT_VALVE: std::time::Duration = std::time::Duration::from_secs(3);

/// The bridge between the window's close button and the app (T7 done-when 8 and 17): the close hook records the ask
/// and keeps the window open; the app's tick takes it and asks the model.
#[derive(Clone, Default)]
pub struct ExitGate(std::rc::Rc<std::cell::Cell<Option<std::time::Instant>>>);

impl ExitGate {
    /// The window's close button: keep it open while the app handles the ask, unless an earlier ask went
    /// unhandled for [`EXIT_VALVE`].
    pub fn on_close(&self) -> bool {
        match self.0.get() {
            Some(asked) if asked.elapsed() >= EXIT_VALVE => true,
            Some(_) => false,
            None => {
                self.0.set(Some(std::time::Instant::now()));
                false
            }
        }
    }

    /// Takes the pending ask, if any.
    pub fn take(&self) -> bool {
        self.0.take().is_some()
    }
}

/// How often the events of the running sessions are read into the model.
const SESSION_TICK: std::time::Duration = std::time::Duration::from_millis(250);

fn use_session_ticks(mut model: State<Model>, exit: Option<ExitGate>) {
    let focused = Platform::get().current_window().is_app_focused;
    use_hook(move || {
        spawn_in_window(async move {
            loop {
                blocking::unblock(|| std::thread::sleep(SESSION_TICK)).await;
                if let Some(gate) = &exit {
                    if gate.take() {
                        model.write().request_exit();
                    }
                    if model.peek().exit_ready() {
                        Platform::get().exit();
                        return;
                    }
                }
                // A pending CI is read again every 30 s while the window has the focus (Q-317).
                let now = std::time::Instant::now();
                if model.peek().github_due(now, *focused.peek()) {
                    model.write().github_poll(now, true);
                }
                // The one-time code the login printed.
                if model.peek().login_code_ready() {
                    model.write().login_poll();
                }
                // The lines a git job streamed since the last tick.
                if model.peek().git_output_changed() {
                    model
                        .into_writable()
                        .write_if(|mut model| model.pump_git_output());
                }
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
    app_in(
        git,
        state_file,
        FolderPicker::native(),
        false,
        None,
        None,
        TrustGate::Off,
    )
}

/// [`app`] with the folder dialog it is given.
pub fn app_with(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
) -> impl Fn() -> Element + 'static {
    app_in(git, state_file, picker, false, None, None, TrustGate::Off)
}

/// [`app_with`] with the trust gate it is given.
pub fn app_trusting(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
    trust: TrustGate,
) -> impl Fn() -> Element + 'static {
    app_in(git, state_file, picker, false, None, None, trust)
}

/// [`app_with`] offering `agents` in the new-session dialog instead of those found on the `PATH`.
pub fn app_offering(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
    agents: Vec<gvade_core::agent::offered::Offered>,
) -> impl Fn() -> Element + 'static {
    app_in(
        git,
        state_file,
        picker,
        false,
        Some(agents),
        None,
        TrustGate::Off,
    )
}

/// `retitle` keeps the title of a real window as the model says; a headless run has no window to retitle.
fn app_in(
    git: SharedGit,
    state_file: Option<StateFile>,
    picker: FolderPicker,
    retitle: bool,
    agents: Option<Vec<gvade_core::agent::offered::Offered>>,
    exit: Option<ExitGate>,
    trust: TrustGate,
) -> impl Fn() -> Element + 'static {
    move || {
        use_provide_context(|| picker.clone());
        let mut model = use_model_with_exit(&git, state_file.as_ref(), exit.clone());
        let given = agents.clone();
        let gate = trust.clone();
        use_hook(move || {
            model.write().set_trust(gate);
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
        // The terminal's node: the window's shortcuts ask whether it has the focus.
        let terminal_id = use_a11y();
        use_provide_context(|| views::terminal_panel::TerminalFocus(terminal_id));
        let picker = picker.clone();
        let on_key = move |event: Event<KeyboardEventData>| {
            let in_terminal = terminal_id.is_focused();
            if let Some(wanted) =
                keyboard::window_key(&event.key, event.code, event.modifiers, in_terminal)
            {
                if wanted == keyboard::Shortcut::ToggleTerminal {
                    terminal_id.request_unfocus();
                }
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
                (model.read().screen() == Screen::Workspace
                    && model
                        .read()
                        .active()
                        .is_some_and(|open| open.actions.menu_open))
                .then_some(views::git_actions::BranchMenu),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace
                    && model
                        .read()
                        .active()
                        .is_some_and(|open| open.actions.git_menu_open))
                .then_some(views::git_actions::GitMenu),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace
                    && model.read().github_dialog().is_some())
                .then_some(views::github_dialog::GithubDialog),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace
                    && model.read().github().is_some_and(|github| github.ci_open))
                .then_some(views::git_actions::CiList),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace
                    && model
                        .read()
                        .active()
                        .is_some_and(|open| open.actions.diverged.is_some()))
                .then_some(views::git_actions::MergeConfirm),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace && model.read().providers().is_some())
                    .then_some(views::providers_dialog::ProvidersDialog),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace && model.read().gpu().is_some())
                    .then_some(views::gpu_dialog::GpuDialog),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace && model.read().traces().is_some())
                    .then_some(views::traces_dialog::TracesDialog),
            )
            // Over the new-session dialog: the start it holds back waits for the person's trust.
            .maybe_child(
                model
                    .read()
                    .trust_dialog()
                    .is_some()
                    .then_some(views::trust::TrustDialogView),
            )
            .maybe_child(
                (model.read().screen() == Screen::Workspace && model.read().cleanup().is_some())
                    .then_some(views::cleanup::CleanupView),
            )
            // One dialog for both: with a close and an exit pending, it asks about the close first.
            .maybe_child(
                (model.read().pending_close().is_some() || model.read().pending_exit().is_some())
                    .then_some(views::close_confirm::CloseConfirm),
            )
            .into_element()
    }
}

/// The main window: opens at the design size and does not shrink below the minimum (Q-100).
pub fn window() -> WindowConfig {
    let gate = ExitGate::default();
    let hook = gate.clone();
    let state_file = StateFile::in_config_dir();
    let trust = sessions::trust_gate(state_file.as_ref());
    WindowConfig::new(app_in(
        Arc::new(GitCli::default()),
        state_file,
        FolderPicker::native(),
        true,
        None,
        Some(gate),
        trust,
    ))
    .with_on_close(move |_, _| {
        if hook.on_close() {
            CloseDecision::Close
        } else {
            CloseDecision::KeepOpen
        }
    })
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
