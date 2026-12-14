//! The terminal panel (T10): at the bottom of the workspace column, above the job strip. A title line with the
//! name of the place, and the terminal of that place.

use freya::prelude::*;
use freya::terminal::{
    CommandBuilder, PtyBackend, Terminal, TerminalBackend, TerminalHandle, TerminalId,
};
use gvade_core::terminal::{Place, shell_command_from_env};
use gvade_core::tokens::{
    ESPACIO_8, FUENTE_DATOS, LETRA_85, OBJETIVO_TACTIL, OSCURO, Terminal as Brand,
};

use super::panel_handle::PanelHandle;
use crate::model::Model;
use crate::{strings, theme};

/// The height of the panel until the person drags it.
pub const START_HEIGHT: f32 = 240.;
/// The least height the panel is dragged to.
pub const MIN_HEIGHT: f32 = 120.;
/// The most height the panel is dragged to, as a share of the workspace column.
pub const MAX_SHARE: f32 = 0.7;

/// The lines a terminal keeps above its screen (Q-296).
pub const SCROLLBACK: usize = 5_000;

/// A terminal over `backend`. Its reader runs in the window's root scope, so it outlives the panel.
pub fn open(backend: impl TerminalBackend + 'static) -> Result<TerminalHandle, String> {
    TerminalHandle::new(TerminalId::new(), backend, Some(SCROLLBACK))
        .map_err(|error| error.to_string())
}

/// The shell of `place` on a PTY.
fn start(place: &Place) -> Result<TerminalHandle, String> {
    let shell = shell_command_from_env(place).map_err(|error| error.to_string())?;
    let mut command = CommandBuilder::new(&shell.program);
    command.args(&shell.args);
    command.cwd(&shell.cwd);
    for (name, value) in &shell.env {
        command.env(name, value);
    }
    open(PtyBackend::new(command))
}

/// The terminal of `handle` in the colours of `brand`, a theme's terminal tokens, and the data font.
pub fn styled(handle: TerminalHandle, brand: Brand) -> Terminal {
    let terminal = Terminal::new(handle)
        .palette(theme::terminal_palette(brand))
        .foreground(theme::color(brand.foreground))
        .background(theme::color(brand.background))
        .selection_color(theme::terminal_selection(brand))
        .font_size(LETRA_85);
    // Each family goes before the ones already there: the last one added is the first one tried.
    FUENTE_DATOS
        .iter()
        .rev()
        .fold(terminal, |terminal, family| terminal.font_family(*family))
}

/// `height` kept between [`MIN_HEIGHT`] and [`MAX_SHARE`] of `column`, and within `room`, what the header, the notice,
/// the band and the job strip leave: the strip is never pushed out.
pub fn fitted(height: f32, column: f32, room: f32) -> f32 {
    height
        .clamp(MIN_HEIGHT, (column * MAX_SHARE).max(MIN_HEIGHT))
        .min(room)
}

#[derive(PartialEq)]
pub struct TerminalPanel {
    /// The height of the workspace column.
    pub column: State<f32>,
    /// The height the panel and the panes above it share.
    pub room: State<f32>,
}

impl Component for TerminalPanel {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        // A place's terminal starts the first time it is shown, outside the write borrow of the model.
        use_side_effect(move || {
            let missing = {
                let model = model.read();
                model
                    .terminal_place()
                    .map(|(place, _)| place)
                    .filter(|place| model.terminal(place).is_none())
            };
            if let Some(place) = missing {
                let started = start(&place);
                model.write().add_terminal(place, started);
            }
        });
        let dragged = use_state(|| None::<f32>);
        let saved = model.read().state().terminal_height();
        let wanted =
            (*dragged.read()).unwrap_or(saved.map_or(START_HEIGHT, |height| height as f32));
        let shown = fitted(wanted, *self.column.read(), *self.room.read());
        let (name, terminal) = {
            let model = model.read();
            match model.terminal_place() {
                Some((place, name)) => (name.to_owned(), model.terminal(&place).cloned()),
                None => (strings::NO_TERMINAL_PLACE.to_owned(), None),
            }
        };
        let title = rect()
            .width(Size::fill())
            .height(Size::px(OBJETIVO_TACTIL))
            .padding((0., ESPACIO_8))
            .main_align(Alignment::Center)
            .child(
                label()
                    .text(name)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .font_size(LETRA_85)
                    .color(theme::color(OSCURO.tinta)),
            );
        let content = terminal.map(|started| match started {
            Ok(handle) => styled(handle, OSCURO.terminal).into_element(),
            Err(why) => label()
                .text(format!("{} {why}", strings::TERMINAL_FAILED))
                .margin(ESPACIO_8)
                .font_size(LETRA_85)
                .color(theme::color(OSCURO.terminal.foreground))
                .into_element(),
        });
        let body = rect()
            .expanded()
            .background(theme::color(OSCURO.terminal.background))
            .maybe_child(content);
        rect()
            .a11y_alt(strings::TERMINAL_PANEL)
            .width(Size::fill())
            .height(Size::px(shown))
            .overflow(Overflow::Clip)
            .background(theme::color(OSCURO.superficie))
            .child(title)
            .child(body)
            .child(PanelHandle {
                shown,
                dragged,
                column: self.column,
                room: self.room,
            })
    }
}
