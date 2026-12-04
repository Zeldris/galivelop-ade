//! The tree pane (Q-86, Q-93): the files of the active workspace, drawing only the rows in sight, or why there are
//! none (Q-97). The shell gives it its size and background.

use std::path::PathBuf;

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_2, ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_80, LETRA_90, OBJETIVO_TACTIL,
    OSCURO, Rgba,
};
use gvade_core::tree::Kind;

use super::widgets::{action, scroll, scrollbar};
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
            Status::Loading => pane.child(note(strings::LOADING.into(), OSCURO.tinta_2)),
            Status::Ready(_) => {
                let count = session.tree.rows().len();
                let error = session.tree_error.clone();
                let empty = if session.loading {
                    strings::LOADING
                } else {
                    strings::NO_FILES
                };
                let rows = if count == 0 {
                    note(empty.into(), OSCURO.tinta_2).into_element()
                } else {
                    // brand: allowed, Freya's virtual scroll with a scrollbar of our own
                    VirtualScrollView::new(|item: VirtualItem, _: &()| Row(item.index).into())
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
                            .child(rows),
                    )
            }
        }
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
        let close = action(strings::CLOSE, move || model.write().close(&closed)).wide();
        let remove = self.recent.then(|| {
            action(strings::REMOVE_FROM_RECENT, move || {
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

/// The visible row at an index of the active tree.
#[derive(PartialEq)]
struct Row(usize);

impl Component for Row {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.0 as u64)
    }

    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let read = model.read();
        let shown = read.active().and_then(|session| {
            let row = session.tree.rows().get(self.0)?;
            Some((row.clone(), session.tree.selected_index() == Some(self.0)))
        });
        let height = Size::px(OBJETIVO_TACTIL);
        let Some((row, selected)) = shown else {
            return rect().width(Size::fill()).height(height);
        };
        let mark = match row.kind {
            Kind::Folder if row.expanded => strings::FOLDER_OPEN_MARK,
            Kind::Folder => strings::FOLDER_CLOSED_MARK,
            Kind::File => "",
        };
        let indent = ESPACIO_8 + row.depth.min(INDENTED_LEVELS) as f32 * ESPACIO_12;
        let path = row.path.clone();
        let line = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(row.name.clone())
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
            );
        let line = if selected {
            line.background(theme::color(OSCURO.superficie_2))
        } else {
            line
        };
        if focus() == Focus::Keyboard {
            line.border(
                Border::new()
                    .fill(theme::color(OSCURO.acento_texto))
                    .width(ESPACIO_2)
                    .alignment(BorderAlignment::Inner),
            )
        } else {
            line
        }
    }
}
