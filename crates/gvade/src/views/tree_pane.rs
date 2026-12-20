//! The tree pane (Q-86, Q-93): the files of the active workspace, drawing only the rows in sight, or why there are
//! none (Q-97). The shell gives it its size and background.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use freya::prelude::*;
use gvade_core::git::status::Mark;
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_80, LETRA_90, OBJETIVO_TACTIL, OSCURO, Rgba,
};
use gvade_core::tree::{Kind, Move};

use super::widgets::{action, ringed, scroll, scrollbar};
use crate::model::{Model, Status};
use crate::{strings, theme};

/// Deeper rows are indented no further, so that their names keep room in the narrowest pane.
const INDENTED_LEVELS: usize = 8;

#[derive(PartialEq)]
pub struct TreePane;

impl Component for TreePane {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let read = model.read();
        let pane = rect().expanded();
        let Some(session) = read.active() else {
            return pane;
        };
        if let Some(open) = read.opened_session() {
            return pane.child(WorktreeFiles {
                names: open
                    .tree
                    .rows()
                    .iter()
                    .map(|row| {
                        (
                            row.depth,
                            row.path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        )
                    })
                    .collect(),
                error: open.tree_error.clone(),
            });
        }
        let root = session.root.clone();
        match &session.status {
            Status::Missing => {
                let recent = read.state().recent().iter().any(|entry| entry.path == root);
                let why = strings::repository_missing(&root);
                pane.child(Unavailable { root, why, recent })
            }
            Status::Unverified(reason) => {
                let why = strings::repository_unverified(&root, reason);
                let recent = false;
                pane.child(Unavailable { root, why, recent })
            }
            Status::Loading => pane.child(note(strings::LOADING().into(), OSCURO.tinta_2)),
            Status::Ready(_) => pane.child(Files { root }),
        }
    }
}

fn keyed(path: &Path) -> DiffKey {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    DiffKey::U64(hasher.finish())
}

/// The rows of the active tree. Each workspace has its own, with its own scroll.
#[derive(PartialEq)]
struct Files {
    root: PathBuf,
}

impl Component for Files {
    fn render_key(&self) -> DiffKey {
        keyed(&self.root)
    }

    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let wanted = use_state(|| None);
        let scroll_to = use_scroll_controller(ScrollConfig::default);
        let mut viewport = use_state(|| 0.);
        use_provide_context(move || Cursor {
            wanted,
            scroll: scroll_to,
            viewport,
        });
        let read = model.read();
        let pane = rect().expanded();
        let Some(session) = read.active() else {
            return pane;
        };
        let count = session.tree.rows().len();
        let error = session.tree_error.clone();
        let empty = if session.loading {
            strings::LOADING()
        } else {
            strings::NO_FILES()
        };
        let rows = if count == 0 {
            note(empty.into(), OSCURO.tinta_2).into_element()
        } else {
            // brand: allowed, Freya's virtual scroll with a scrollbar of our own
            VirtualScrollView::new_controlled(
                move |item: VirtualItem, _: &()| {
                    // Reading here draws the rows again when they change and their number does not.
                    let read = model.read();
                    let path = read
                        .active()
                        .and_then(|session| session.tree.rows().get(item.index))
                        .map(|row| row.path.clone())
                        .unwrap_or_default();
                    Row {
                        index: item.index,
                        path,
                    }
                    .into()
                },
                scroll_to,
            )
            .length(count)
            .item_size(OBJETIVO_TACTIL)
            .scroll_with_arrows(false)
            .scrollbar(scrollbar)
            .into_element()
        };
        pane.content(Content::Flex)
            .maybe_child(error.map(|why| note(why, OSCURO.tinta)))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .on_sized(move |event: Event<SizedEventData>| {
                        viewport.set_if_modified(event.area.height())
                    })
                    .child(rows),
            )
    }
}

/// Where the arrows take the focus.
#[derive(Clone, Copy)]
struct Cursor {
    /// The path of the row to focus once it is drawn.
    wanted: State<Option<PathBuf>>,
    scroll: ScrollController,
    /// The height the rows are seen through.
    viewport: State<f32>,
}

impl Cursor {
    /// Brings the row of `path`, at `index`, into sight and asks it to take the focus.
    fn go(mut self, index: usize, path: PathBuf) {
        let (top, seen) = (index as f32 * OBJETIVO_TACTIL, *self.viewport.peek());
        let from = -self.scroll.position().y;
        if top < from {
            self.scroll.scroll_to_y(-top as i32);
        } else if top + OBJETIVO_TACTIL > from + seen {
            self.scroll
                .scroll_to_y((seen - top - OBJETIVO_TACTIL).floor() as i32);
        }
        self.wanted.set(Some(path));
    }
}

fn arrow(key: &Key) -> Option<Move> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(Move::Up),
        Key::Named(NamedKey::ArrowDown) => Some(Move::Down),
        Key::Named(NamedKey::ArrowLeft) => Some(Move::Left),
        Key::Named(NamedKey::ArrowRight) => Some(Move::Right),
        _ => None,
    }
}

fn note(text: String, ink: Rgba) -> impl IntoElement {
    rect().width(Size::fill()).padding(ESPACIO_8).child(
        label()
            .text(text)
            .width(Size::fill())
            .font_size(LETRA_80)
            .color(theme::color(ink)),
    )
}

/// What takes the place of the tree of a workspace whose repository cannot be used.
#[derive(PartialEq)]
struct Unavailable {
    root: PathBuf,
    why: String,
    /// Whether it is in the recent list, to be taken out of it.
    recent: bool,
}

impl Component for Unavailable {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let (closed, forgotten) = (self.root.clone(), self.root.clone());
        let close = action(strings::CLOSE(), move || {
            model.write().request_close(&closed);
        })
        .wide();
        let remove = self.recent.then(|| {
            action(strings::REMOVE_FROM_RECENT(), move || {
                model.write().remove_recent(&forgotten)
            })
            .wide()
        });
        scroll(
            rect()
                .width(Size::fill())
                .padding(ESPACIO_4)
                .spacing(ESPACIO_8)
                .child(
                    label()
                        .text(self.why.clone())
                        .width(Size::fill())
                        .font_size(LETRA_80)
                        .color(theme::color(OSCURO.tinta)),
                )
                .child(close)
                .maybe_child(remove),
        )
    }
}

/// The visible row at an index of the active tree. It is known by its path, so that what it holds (the focus) stays
/// with its file when rows appear or go above it.
#[derive(PartialEq)]
struct Row {
    index: usize,
    path: PathBuf,
}

impl Component for Row {
    fn render_key(&self) -> DiffKey {
        keyed(&self.path)
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let mut cursor = use_consume::<Cursor>();
        let named = self.path.clone();
        use_side_effect(move || {
            if cursor.wanted.read().as_ref() == Some(&named) {
                cursor.wanted.set(None);
                a11y_id.request_focus();
            }
        });
        let read = model.read();
        let shown = read.active().and_then(|session| {
            let row = session.tree.rows().get(self.index)?;
            Some((
                row.clone(),
                session.tree.selected_index() == Some(self.index),
                session.tree_mark(&row.path, row.kind),
            ))
        });
        let height = Size::px(OBJETIVO_TACTIL);
        let Some((row, selected, changed)) = shown else {
            return rect().width(Size::fill()).height(height);
        };
        let mark = match row.kind {
            Kind::Folder if row.expanded => strings::FOLDER_OPEN_MARK(),
            Kind::Folder => strings::FOLDER_CLOSED_MARK(),
            Kind::File => "",
        };
        let indent = ESPACIO_8 + row.depth.min(INDENTED_LEVELS) as f32 * ESPACIO_12;
        let path = row.path.clone();
        let own = row.path.clone();
        let line = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(strings::tree_row_name(
                &row.name,
                changed,
                row.kind == Kind::Folder,
            ))
            .width(Size::fill())
            .height(height)
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            // The room at the right is that of the scrollbar.
            .padding((0., ESPACIO_12, 0., indent))
            .on_press(move |_| {
                a11y_id.request_focus();
                model.write().activate_row(&path);
            })
            // This takes the place of the key handler of `on_press`, so it presses the row too (Enter). The arrows
            // move from the row, and are not left to move the focus on their own.
            .on_key_down(move |event: Event<KeyboardEventData>| {
                if event.is_press_event() {
                    a11y_id.request_focus();
                    model.write().activate_row(&own);
                    return;
                }
                let Some(movement) = arrow(&event.key).filter(|_| event.modifiers.is_empty())
                else {
                    return;
                };
                event.stop_propagation();
                event.prevent_default();
                let reached = {
                    let mut model = model.write();
                    model.select_row(&own);
                    model.tree_move(movement);
                    model.active().and_then(|session| {
                        let index = session.tree.selected_index()?;
                        Some((index, session.tree.rows().get(index)?.path.clone()))
                    })
                };
                if let Some((index, path)) = reached {
                    cursor.go(index, path);
                }
            })
            .child(
                rect().width(Size::px(ESPACIO_16)).child(
                    label()
                        .text(mark)
                        .max_lines(1)
                        .font_size(LETRA_90)
                        .color(theme::color(OSCURO.tinta_2)),
                ),
            )
            .child(
                label()
                    .text(row.name)
                    .width(Size::flex(1.))
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .font_size(LETRA_90)
                    .color(theme::color(OSCURO.tinta)),
            )
            .maybe_child(changed.map(|mark| {
                // The letter and the glyph say it; the colour only stresses a conflict.
                let ink = if mark == Mark::Conflicted {
                    OSCURO.peligro
                } else {
                    OSCURO.tinta_2
                };
                label()
                    .text(format!("{} {}", mark.letter(), strings::mark_glyph(mark)))
                    .max_lines(1)
                    .font_size(LETRA_80)
                    .color(theme::color(ink))
            }));
        let line = if selected {
            line.background(theme::color(OSCURO.superficie_2))
        } else {
            line
        };
        ringed(line, focus() == Focus::Keyboard)
    }
}

/// The files of the open session's worktree, read only: the names, indented by their depth.
#[derive(PartialEq)]
struct WorktreeFiles {
    names: Vec<(usize, String)>,
    error: Option<String>,
}

impl Component for WorktreeFiles {
    fn render(&self) -> impl IntoElement {
        if let Some(why) = &self.error {
            return note(why.clone(), OSCURO.tinta_2).into_element();
        }
        let rows: Vec<Element> = self
            .names
            .iter()
            .map(|(depth, name)| {
                let indent = (*depth).min(INDENTED_LEVELS) as f32 * ESPACIO_12;
                rect()
                    .width(Size::fill())
                    .padding((0., ESPACIO_8, 0., ESPACIO_8 + indent))
                    .child(note(name.clone(), OSCURO.tinta))
                    .into_element()
            })
            .collect();
        scroll(rect().width(Size::fill()).children(rows)).into_element()
    }
}
