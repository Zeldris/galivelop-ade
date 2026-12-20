//! The workspaces sidebar (Q-81, Q-93, Q-94): each open workspace with its branch, the active one marked with the
//! accent bar, and the entry that goes to the welcome screen. Folded, it is a strip of initials with name and branch in
//! a tooltip. The tooltip and the context menu are our own: those of Freya are not themed from the tokens.

use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use freya::prelude::*;
use gvade_core::tokens::{
    ACENTO_VIVO, BARRA_LATERAL_ANCHO, ESPACIO_1, ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_32,
    ESPACIO_56, LETRA_75, LETRA_85, LETRA_90, OBJETIVO_TACTIL, OSCURO, Rgba,
};
use gvade_core::workspace::initials;

use super::widgets::{ringed, scroll};
use crate::model::Model;
use crate::sessions::Shown;
use crate::{strings, theme};

/// How long a finger stays on an entry for its release to open the context menu instead of switching.
const LONG_PRESS: Duration = Duration::from_millis(500);

#[derive(PartialEq)]
pub struct Sidebar {
    /// Whether only the strip of initials fits.
    pub folded: bool,
}

impl Component for Sidebar {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let folded = self.folded;
        let entries: Vec<Entry> = {
            let read = model.read();
            let active = read.active().map(|open| open.root.clone());
            read.workspaces()
                .map(|open| {
                    let running = read.running_sessions(&open.root);
                    let head = super::head_or_status(&open.status);
                    Entry {
                        active: active.as_ref() == Some(&open.root),
                        root: open.root.clone(),
                        name: open.name.clone(),
                        head: if running == 0 {
                            head
                        } else {
                            format!("{head} \u{b7} {}", strings::running_sessions(running))
                        },
                        folded,
                    }
                })
                .collect()
        };
        let mut list = rect().width(Size::fill());
        for entry in entries {
            let lines: Vec<SessionLine> = if folded {
                Vec::new()
            } else {
                model
                    .read()
                    .session_rows(&entry.root)
                    .into_iter()
                    .map(|row| SessionLine {
                        id: row.id,
                        name: row.name,
                        shown: row.shown,
                    })
                    .collect()
            };
            let ready = model.read().workspaces().any(|open| {
                open.root == entry.root && matches!(open.status, crate::model::Status::Ready(_))
            });
            let (entry_root, entry_name) = (entry.root.clone(), entry.name.clone());
            list = list.child(entry);
            for line in lines {
                list = list.child(line);
            }
            if ready && !folded {
                list = list.child(NewSessionEntry {
                    root: entry_root.clone(),
                    name: entry_name.clone(),
                });
                list = list.child(CleanupEntry {
                    root: entry_root,
                    name: entry_name,
                });
            }
        }

        let title = (!folded).then(|| {
            rect()
                .width(Size::fill())
                .height(Size::px(ESPACIO_56))
                .padding((0., ESPACIO_12))
                .main_align(Alignment::Center)
                .child(line(strings::SIDEBAR(), LETRA_85, OSCURO.tinta_2))
        });

        rect()
            .expanded()
            .content(Content::Flex)
            .maybe_child(title)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(scroll(list)),
            )
            .child(OpenEntry {
                folded,
                on_press: EventHandler::new(move |()| model.write().show_welcome()),
            })
    }
}

/// The entry at the bottom that goes to the welcome screen.
#[derive(PartialEq)]
struct OpenEntry {
    folded: bool,
    on_press: EventHandler<()>,
}

impl Component for OpenEntry {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let on_press = self.on_press.clone();
        let size = if self.folded { LETRA_75 } else { LETRA_90 };
        ringed(
            rect()
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(strings::OPEN_ENTRY())
                .width(Size::fill())
                .height(Size::px(ESPACIO_56))
                .center()
                .on_press(move |_| on_press.call(())),
            focus() == Focus::Keyboard,
        )
        .child(line(strings::OPEN(), size, OSCURO.tinta))
    }
}

/// The entry under a workspace's sessions that opens the new-session dialog.
#[derive(PartialEq)]
struct NewSessionEntry {
    root: PathBuf,
    name: String,
}

impl Component for NewSessionEntry {
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        ("new", &self.root).hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let root = self.root.clone();
        ringed(
            rect()
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(strings::new_session_in(&self.name))
                .width(Size::fill())
                .height(Size::px(ESPACIO_32))
                .padding((0., ESPACIO_12))
                .main_align(Alignment::Center)
                .on_press(move |_| model.write().open_new_session(&root)),
            focus() == Focus::Keyboard,
        )
        .child(line(strings::NEW_SESSION_SIGN(), LETRA_85, OSCURO.tinta_2))
    }
}

/// The entry under a workspace's sessions that opens the cleanup view.
#[derive(PartialEq)]
struct CleanupEntry {
    root: PathBuf,
    name: String,
}

impl Component for CleanupEntry {
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        ("cleanup", &self.root).hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let root = self.root.clone();
        ringed(
            rect()
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(strings::cleanup_in(&self.name))
                .width(Size::fill())
                .height(Size::px(ESPACIO_32))
                .padding((0., ESPACIO_12))
                .main_align(Alignment::Center)
                .on_press(move |_| model.write().open_cleanup(&root)),
            focus() == Focus::Keyboard,
        )
        .child(line(strings::CLEANUP_SIGN(), LETRA_85, OSCURO.tinta_2))
    }
}

/// One session under its workspace: the state's icon in the state's colour (none once it ended), and its name.
#[derive(PartialEq)]
struct SessionLine {
    id: String,
    name: String,
    shown: Shown,
}

impl Component for SessionLine {
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        self.id.hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let id = self.id.clone();
        let glyph = self.shown.glyph().unwrap_or("");
        rect()
            .on_press(move |_| model.write().open_session(&id))
            .width(Size::fill())
            .height(Size::px(ESPACIO_32))
            .horizontal()
            .cross_align(Alignment::Center)
            .padding((0., ESPACIO_12))
            .spacing(ESPACIO_8)
            .a11y_alt(format!(
                "{}, {}",
                self.name,
                strings::session_state(self.shown)
            ))
            .child(rect().width(Size::px(ESPACIO_12)).child(line(
                glyph,
                LETRA_75,
                self.shown.color(),
            )))
            .child(line(self.name.clone(), LETRA_85, OSCURO.tinta_2))
    }
}

/// One open workspace.
#[derive(PartialEq)]
struct Entry {
    root: PathBuf,
    name: String,
    /// The branch or short sha, or why there is none.
    head: String,
    active: bool,
    folded: bool,
}

impl Component for Entry {
    // Keyed by the repository, so that what one entry holds does not pass to another when one closes.
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        self.root.hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let mut hovered = use_state(|| false);
        let mut menu = use_state(|| false);
        // By touch: when the finger came down on the entry, and whether the last tap on it still holds it near.
        let mut touched_at = use_state(|| None::<Instant>);
        let mut tapped = use_state(|| false);
        let mut menu_area = use_state(Area::default);
        let body_id = use_a11y();
        let body_focus = use_focus(body_id);
        let close_id = use_a11y();
        let close_focus = use_focus(close_id);

        let keyboard = body_focus() == Focus::Keyboard;
        // A finger leaves no hover behind: after a tap the close button stays until a press elsewhere.
        let near =
            *hovered.read() || *tapped.read() || keyboard || close_focus() == Focus::Keyboard;
        let open_menu = *menu.read();
        let folded = self.folded;

        let mut bar = rect().width(Size::px(ESPACIO_4)).height(Size::fill());
        if self.active {
            bar = bar
                .a11y_alt(strings::ACTIVE_WORKSPACE())
                .background(theme::color(ACENTO_VIVO));
        }

        let root = self.root.clone();
        let pressed = self.root.clone();
        let mut body = ringed(
            rect()
                .a11y_id(body_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(self.name.clone())
                .width(Size::flex(1.))
                .height(Size::fill())
                .overflow(Overflow::Clip)
                .main_align(Alignment::Center)
                .on_pointer_down(move |event: Event<PointerEventData>| {
                    if matches!(*event.data(), PointerEventData::Touch(_)) {
                        touched_at.set(Some(Instant::now()));
                    }
                })
                // A finger that drags scrolls the list, which cancels the press: that is no long press either.
                .on_press(move |event: Event<PressEventData>| {
                    if matches!(*event.data(), PressEventData::Touch(_)) {
                        let since = *touched_at.peek();
                        if since.is_some_and(|since| since.elapsed() >= LONG_PRESS) {
                            menu.set(true);
                            return;
                        }
                        tapped.set(true);
                    }
                    model.write().switch(&root);
                })
                // This takes the place of the key handler of `on_press`, so it presses the entry too (Enter).
                .on_key_down(move |event: Event<KeyboardEventData>| {
                    if event.is_press_event() {
                        model.write().switch(&pressed);
                        return;
                    }
                    let shifted = event.modifiers.contains(Modifiers::SHIFT);
                    if event.key == Key::Named(NamedKey::ContextMenu)
                        || (shifted && event.key == Key::Named(NamedKey::F10))
                    {
                        menu.set(true);
                    }
                }),
            keyboard,
        );
        body = if folded {
            body.cross_align(Alignment::Center).child(line(
                initials(&self.name),
                LETRA_90,
                OSCURO.tinta,
            ))
        } else {
            body.padding((0., ESPACIO_8))
                .child(line(self.name.clone(), LETRA_90, OSCURO.tinta))
                .child(line(self.head.clone(), LETRA_75, OSCURO.tinta_2))
        };

        // The strip has no room for a button beside the initials; the context menu has the action there.
        let close = (near && !folded).then(|| {
            let root = self.root.clone();
            rect()
                .height(Size::fill())
                .padding((0., ESPACIO_4))
                .main_align(Alignment::Center)
                .child(
                    rect()
                        .a11y_id(close_id)
                        .a11y_focusable(true)
                        .a11y_role(AccessibilityRole::Button)
                        .a11y_alt(strings::close_workspace(&self.name))
                        .width(Size::px(OBJETIVO_TACTIL))
                        .height(Size::px(OBJETIVO_TACTIL))
                        .center()
                        .background(theme::chamfer(
                            OSCURO.superficie,
                            close_focus() == Focus::Keyboard,
                        ))
                        .on_press(move |_| {
                            model.write().request_close(&root);
                        })
                        .child(line(strings::CLOSE_SIGN(), LETRA_90, OSCURO.tinta)),
                )
        });

        let tooltip = (folded && !open_menu && (*hovered.read() || keyboard)).then(|| {
            floating()
                .position(Position::new_absolute().left(ESPACIO_56).top(0.))
                .interactive(Interactive::No)
                .padding(ESPACIO_8)
                .child(wrapped(self.name.clone(), LETRA_85, OSCURO.tinta))
                .child(wrapped(self.head.clone(), LETRA_75, OSCURO.tinta_2))
        });

        let context = open_menu.then(|| {
            let root = self.root.clone();
            let left = if folded { ESPACIO_56 } else { ESPACIO_12 };
            // Within the height of the entry, so that it never leaves the window.
            floating()
                .position(Position::new_absolute().left(left).top(ESPACIO_4))
                .padding(ESPACIO_1)
                .on_sized(move |event: Event<SizedEventData>| menu_area.set(event.area))
                // Closed by a release outside it. Nothing is prevented: that would take the release from the whole
                // window, where a drag may be waiting for it.
                .on_global_pointer_up(move |event: Event<PointerEventData>| {
                    let at = event.global_location().to_f32();
                    if !menu_area.peek().contains(at.cast_unit()) {
                        menu.set(false);
                    }
                })
                .on_global_key_down(move |event: Event<KeyboardEventData>| {
                    if matches!(event.key, Key::Named(NamedKey::Escape | NamedKey::Tab)) {
                        menu.set(false);
                    }
                })
                .child(MenuItem {
                    on_dismiss: EventHandler::new(move |()| {
                        menu.set(false);
                        body_id.request_focus();
                    }),
                    on_press: EventHandler::new(move |()| {
                        menu.set(false);
                        {
                            model.write().request_close(&root);
                        };
                    }),
                })
        });

        rect()
            .width(Size::fill())
            .height(Size::px(ESPACIO_56))
            .horizontal()
            .content(Content::Flex)
            .on_pointer_over(move |_| hovered.set_if_modified(true))
            .on_pointer_out(move |_| hovered.set_if_modified(false))
            .on_global_pointer_down(move |_: Event<PointerEventData>| {
                if !*hovered.peek() {
                    tapped.set_if_modified(false);
                }
            })
            .on_pointer_press(move |event: Event<PointerEventData>| {
                if event.data().button() == Some(MouseButton::Right) {
                    menu.set(true);
                }
            })
            .child(bar)
            .child(body)
            .maybe_child(close)
            .maybe_child(tooltip)
            .maybe_child(context)
    }
}

/// The only item of a workspace's context menu; it takes the focus when the menu opens.
#[derive(PartialEq)]
struct MenuItem {
    on_press: EventHandler<()>,
    /// Escape or Tab on it.
    on_dismiss: EventHandler<()>,
}

impl Component for MenuItem {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let on_press = self.on_press.clone();
        let (pressed, on_dismiss) = (self.on_press.clone(), self.on_dismiss.clone());
        ringed(
            rect()
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(strings::CLOSE_WORKSPACE())
                .width(Size::fill())
                .height(Size::px(OBJETIVO_TACTIL))
                .padding((0., ESPACIO_12))
                .main_align(Alignment::Center)
                .on_press(move |_| on_press.call(()))
                // This takes the place of the key handler of `on_press`, so it presses the item too (Enter).
                .on_key_down(move |event: Event<KeyboardEventData>| {
                    if event.is_press_event() {
                        pressed.call(());
                    } else if matches!(event.key, Key::Named(NamedKey::Escape | NamedKey::Tab))
                        && !event.modifiers.contains(Modifiers::CONTROL)
                    {
                        // Not left to Tab, which would move the focus on from here.
                        event.stop_propagation();
                        event.prevent_default();
                        on_dismiss.call(());
                    }
                }),
            focus() == Focus::Keyboard,
        )
        .child(line(strings::CLOSE_WORKSPACE(), LETRA_90, OSCURO.tinta))
    }
}

/// A square panel over everything else, with the shadow of the brand.
fn floating() -> Rect {
    rect()
        .width(Size::px(BARRA_LATERAL_ANCHO))
        .layer(Layer::Overlay)
        .background(theme::color(OSCURO.superficie))
        .border(
            Border::new()
                .fill(theme::color(OSCURO.filete))
                .width(ESPACIO_1),
        )
        // brand: allowed, the shadow of the sombra token
        .shadow(theme::shadow(OSCURO.sombra))
}

/// One line of text, cut with an ellipsis.
fn line(text: impl Into<Cow<'static, str>>, size: f32, ink: Rgba) -> Label {
    wrapped(text, size, ink)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
}

fn wrapped(text: impl Into<Cow<'static, str>>, size: f32, ink: Rgba) -> Label {
    label().text(text).font_size(size).color(theme::color(ink))
}
