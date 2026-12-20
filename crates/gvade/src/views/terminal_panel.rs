//! The terminal panel (T10): at the bottom of the workspace column, above the job strip. A title line with the
//! name of the place, and the terminal of that place.

use freya::clipboard::Clipboard;
use freya::prelude::*;
use freya::terminal::{
    CommandBuilder, PtyBackend, SelectionType, Terminal, TerminalBackend, TerminalHandle,
    TerminalId, TerminalMouseButton,
};
use gvade_core::terminal::{Place, shell_command_from_env};
use gvade_core::tokens::{
    ESPACIO_8, FUENTE_DATOS, LETRA_85, OBJETIVO_TACTIL, OSCURO, Terminal as Brand,
};

use super::keyboard::window_key;
use super::panel_handle::PanelHandle;
use super::widgets::action;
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

/// The accessibility node of the terminal, provided by the window so that its shortcuts know whether it has the focus.
#[derive(Clone, Copy, PartialEq)]
pub struct TerminalFocus(pub AccessibilityId);

/// What the terminal does with a key it has the focus for (Q-295).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKey {
    /// Goes to the shell.
    Shell,
    /// Ctrl+Shift+C: copies the selection to the clipboard.
    Copy,
    /// Ctrl+Shift+V: pastes the clipboard into the shell.
    Paste,
    /// AltGr (Windows reports it as Ctrl+Alt) on a printable character: the character itself goes to the shell.
    Text,
    /// Stays the window's (Ctrl+`, Ctrl+Tab, Ctrl+Shift+Tab): the shell never sees it.
    Window,
}

/// What `key` (physical `code`) with `modifiers` is while the terminal has the focus.
pub fn terminal_key(key: &Key, code: Code, modifiers: Modifiers) -> TerminalKey {
    if window_key(key, code, modifiers, true).is_some() {
        return TerminalKey::Window;
    }
    let alt_gr = modifiers.contains(Modifiers::CONTROL | Modifiers::ALT)
        && !modifiers.contains(Modifiers::META);
    if alt_gr
        && matches!(key, Key::Character(text) if text.chars().all(|c| !c.is_control()) && !text.is_empty())
    {
        return TerminalKey::Text;
    }
    let chord = modifiers.contains(Modifiers::CONTROL | Modifiers::SHIFT)
        && !modifiers.intersects(Modifiers::ALT | Modifiers::META);
    match key {
        Key::Character(letter) if chord && letter.eq_ignore_ascii_case("c") => TerminalKey::Copy,
        Key::Character(letter) if chord && letter.eq_ignore_ascii_case("v") => TerminalKey::Paste,
        _ => TerminalKey::Shell,
    }
}

/// Whether `key` restarts the terminal: Enter, once the shell ended and with nothing held (Q-298).
pub fn restarts(key: &Key, modifiers: Modifiers, ended: bool) -> bool {
    ended && *key == Key::Named(NamedKey::Enter) && modifiers.is_empty()
}

/// The URL a Ctrl+click opens: only `http` and `https`.
pub fn openable(uri: &str) -> bool {
    uri.starts_with("http://") || uri.starts_with("https://")
}

/// The terminal of `handle` with its keys, focus, selection, copy, paste and links.
fn interactive(
    handle: TerminalHandle,
    brand: Brand,
    id: AccessibilityId,
    mut cell: State<(f32, f32)>,
    mut held: State<Modifiers>,
    ended: State<bool>,
    restart: impl Fn() + 'static,
) -> Terminal {
    let at = move |x: f64, y: f64| {
        let (width, line) = *cell.peek();
        (y as f32 / line.max(1.), x as f32 / width.max(1.))
    };
    let keys = handle.clone();
    let down = handle.clone();
    let moved = handle.clone();
    let up = handle.clone();
    let released = handle.clone();
    let wheel = handle.clone();
    styled(handle, brand)
        .a11y_id(id)
        .a11y_focusable(true)
        .on_measured(move |size: (f32, f32)| cell.set(size))
        .on_global_key_down(move |event: Event<KeyboardEventData>| {
            held.set(event.modifiers);
            keys.shift_pressed(event.modifiers.contains(Modifiers::SHIFT));
        })
        .on_global_key_up(move |event: Event<KeyboardEventData>| {
            held.set(event.modifiers);
            up.shift_pressed(event.modifiers.contains(Modifiers::SHIFT));
        })
        .on_key_down({
            let shell = down.clone();
            move |event: Event<KeyboardEventData>| {
                if restarts(&event.key, event.modifiers, *ended.peek()) {
                    restart();
                    return;
                }
                match terminal_key(&event.key, event.code, event.modifiers) {
                    TerminalKey::Shell => drop(shell.write_key(&event.key, event.modifiers)),
                    TerminalKey::Text => {
                        if let Key::Character(text) = &event.key {
                            drop(shell.write(text.as_bytes()));
                        }
                    }
                    TerminalKey::Copy => {
                        if let Some(text) = shell.get_selected_text() {
                            drop(Clipboard::set(text));
                        }
                    }
                    TerminalKey::Paste => {
                        if let Ok(text) = Clipboard::get() {
                            drop(shell.paste(&text));
                        }
                    }
                    TerminalKey::Window => {}
                }
            }
        })
        .on_pointer_down(move |event: Event<PointerEventData>| {
            id.request_focus();
            let place = event.element_location();
            let (row, col) = at(place.x, place.y);
            let open = held.peek().contains(Modifiers::CONTROL);
            match down.hyperlink_at(row, col) {
                Some(uri) if open && openable(&uri) => Platform::get().open_url(uri),
                _ => down.mouse_down(row, col, TerminalMouseButton::Left, SelectionType::Simple),
            }
        })
        .on_pointer_move(move |event: Event<PointerEventData>| {
            let place = event.element_location();
            let (row, col) = at(place.x, place.y);
            moved.mouse_move(row, col);
        })
        .on_pointer_press({
            let over = released.clone();
            move |event: Event<PointerEventData>| {
                let place = event.element_location();
                let (row, col) = at(place.x, place.y);
                over.mouse_up(row, col, TerminalMouseButton::Left);
            }
        })
        // A release anywhere ends the drag, not only over the terminal.
        .on_global_pointer_up(move |_: Event<PointerEventData>| released.release())
        .on_wheel(move |event: Event<WheelEventData>| {
            let place = event.element_location;
            let (row, col) = at(place.x, place.y);
            wheel.wheel(event.delta_y, row, col);
        })
}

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

/// The terminal of `place`, over its last screen once the shell ended, with the line and the Restart action.
#[derive(PartialEq)]
struct Live {
    place: Place,
    handle: TerminalHandle,
    focus: AccessibilityId,
    cell: State<(f32, f32)>,
    held: State<Modifiers>,
    /// The place whose terminal takes the focus when it mounts: the one the panel opens with, or restarts.
    wants_focus: State<Option<Place>>,
    /// The height the terminal and, once the shell ended, its notice share.
    room: f32,
}

impl Component for Live {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        // The terminal the panel opens with takes the focus, so typing starts without a click (Q-305). Another place's
        // mounts this view too, and must not take the focus from where the person types.
        let (focus, mut wants_focus, shown) = (self.focus, self.wants_focus, self.place.clone());
        use_side_effect(move || {
            if wants_focus.write().take().as_ref() == Some(&shown) {
                focus.request_focus();
            }
        });
        // The notifier of `closed()` keeps one wake-up that the first waiter consumes: a panel that mounts again after
        // the end asks the handle itself (a write fails once its backend is gone).
        let mut ended = use_state(|| self.handle.write(&[]).is_err());
        let closing = self.handle.clone();
        use_future(move || {
            let closing = closing.clone();
            async move {
                closing.closed().await;
                ended.set(true);
            }
        });
        let place = self.place.clone();
        let restart = move || {
            let (mut model, mut wants_focus) = (model, wants_focus);
            wants_focus.set(Some(place.clone()));
            let started = start(&place);
            model.write().add_terminal(place.clone(), started);
        };
        let terminal = interactive(
            self.handle.clone(),
            OSCURO.terminal,
            self.focus,
            self.cell,
            self.held,
            ended,
            restart.clone(),
        );
        let notice =
            (*ended.read()).then(|| notice_bar(strings::SHELL_ENDED().to_owned(), restart));
        rect()
            .expanded()
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(if *ended.read() {
                        (self.room - OBJETIVO_TACTIL - 2. * ESPACIO_8).max(0.)
                    } else {
                        self.room
                    }))
                    .overflow(Overflow::Clip)
                    .child(terminal),
            )
            .maybe_child(notice)
    }
}

/// A line of `text` with the Restart action.
fn notice_bar(text: String, restart: impl Fn() + 'static) -> impl IntoElement {
    rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_8)
        .padding(ESPACIO_8)
        .child(
            label()
                .text(text)
                .font_size(LETRA_85)
                .color(theme::color(OSCURO.terminal.foreground)),
        )
        .child(action(strings::RESTART(), restart))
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
        // A window that provides none (a test that mounts the workspace alone) gets a node of its own.
        let own = use_a11y();
        let focus = try_consume_context::<TerminalFocus>().map_or(own, |given| given.0);
        let cell = use_state(|| (8.0_f32, 16.0_f32));
        let held = use_state(Modifiers::empty);
        let wants_focus = use_state(move || model.peek().terminal_place().map(|(place, _)| place));
        let dragged = use_state(|| None::<f32>);
        let saved = model.read().state().terminal_height();
        let wanted =
            (*dragged.read()).unwrap_or(saved.map_or(START_HEIGHT, |height| height as f32));
        let shown = fitted(wanted, *self.column.read(), *self.room.read());
        let (name, terminal) = {
            let model = model.read();
            match model.terminal_place() {
                Some((place, name)) => (
                    name.to_owned(),
                    model
                        .terminal(&place)
                        .cloned()
                        .map(|started| (place, started)),
                ),
                None => (strings::NO_TERMINAL_PLACE().to_owned(), None),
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
        let content = terminal.map(|(place, started)| match started {
            // Keyed by the terminal, so a restart mounts a new one with its own end to wait for.
            Ok(handle) => rect()
                .key(format!("{:?}", handle.id()))
                .expanded()
                .child(Live {
                    place,
                    handle,
                    focus,
                    cell,
                    held,
                    wants_focus,
                    room: (shown - OBJETIVO_TACTIL).max(0.),
                })
                .into_element(),
            Err(why) => notice_bar(format!("{} {why}", strings::TERMINAL_FAILED()), move || {
                let (mut model, mut wants_focus) = (model, wants_focus);
                wants_focus.set(Some(place.clone()));
                let started = start(&place);
                model.write().add_terminal(place.clone(), started);
            })
            .into_element(),
        });
        let body = rect()
            .width(Size::fill())
            .height(Size::px((shown - OBJETIVO_TACTIL).max(0.)))
            .background(theme::color(OSCURO.terminal.background))
            .maybe_child(content);
        rect()
            .a11y_alt(strings::TERMINAL_PANEL())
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
