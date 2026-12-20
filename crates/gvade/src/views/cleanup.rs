//! The cleanup view (T7 done-when 19, the listing): the ended sessions of the active workspace with branch, base and
//! the state of each, and the worktrees nobody recorded, marked. An ended session can be removed; a refused removal
//! asks again before forcing it; while the session's changes are being acted on or committed, it is neither removed nor
//! forgotten, and the view says why. One with its worktree can be opened on its changes. One whose worktree is gone can
//! be forgotten, and a lock left by a `gvade` that is no longer running can be unlocked. Esc drops the question, else
//! closes the view.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OBJETIVO_TACTIL, OSCURO,
};

use super::merge_box::MergeBox;
use super::widgets::{action, scrollbar};
use crate::model::Model;
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct CleanupView;

impl Component for CleanupView {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let Some(view) = model.read().cleanup().cloned() else {
            return rect().into_element();
        };
        let a11y_id = use_a11y();
        let mut card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::CLEANUP_DIALOG())
            .width(Size::px(560.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().escape_cleanup();
                }
            })
            .child(text(strings::CLEANUP_DIALOG(), LETRA_100, OSCURO.tinta));
        // The list scrolls in what the window leaves, so the title and Close stay in sight.
        let height = Platform::get().current_window().root_size.read().height;
        let room = (height - OBJETIVO_TACTIL * 4.).max(OBJETIVO_TACTIL);
        let mut list = rect().width(Size::fill()).spacing(ESPACIO_12);
        let removing = model.read().removing();
        let unlocking = model.read().unlocking();
        if let Some(ask) = &view.confirm {
            list = list.child(text(&ask.text, LETRA_90, OSCURO.tinta));
        }
        // The session the question is about, while its changes keep it from being removed.
        let asked_busy = view
            .confirm
            .as_ref()
            .filter(|ask| model.read().changes_status(&ask.id).busy)
            .and_then(|ask| view.rows.iter().find(|row| row.id == ask.id))
            .map(|row| row.name.clone());
        if let Some(name) = &asked_busy {
            list = list.child(text(&strings::cleanup_busy(name), LETRA_90, OSCURO.tinta_2));
        }
        let asking = view.confirm.is_some();
        let rows = if asking { &[][..] } else { &view.rows[..] };
        if view.loading {
            list = list.child(text(strings::CLEANUP_LOADING(), LETRA_90, OSCURO.tinta_2));
        } else if view.rows.is_empty() && !asking {
            list = list.child(text(strings::CLEANUP_NONE(), LETRA_90, OSCURO.tinta_2));
        }
        for row in rows {
            let (state, ink) = match &row.status {
                Ok(status) => (
                    match row.pull {
                        Some(number) => strings::cleanup_state_pulled(status, number),
                        None => strings::cleanup_state(status),
                    },
                    OSCURO.tinta,
                ),
                Err(error) => (error.clone(), OSCURO.estado.fallido),
            };
            list = list.child(text(
                &strings::cleanup_row(&row.name, &row.branch, &row.base, &state),
                LETRA_90,
                ink,
            ));
            let busy = model.read().changes_status(&row.id).busy;
            if model.read().session_terminal_alive(&row.id) {
                list = list.child(text(
                    &strings::cleanup_terminal_ends(&row.name),
                    LETRA_90,
                    OSCURO.tinta_2,
                ));
            }
            if busy {
                list = list.child(text(
                    &strings::cleanup_busy(&row.name),
                    LETRA_90,
                    OSCURO.tinta_2,
                ));
            }
            if row.has_worktree {
                let id = row.id.clone();
                list = list.child(
                    action(strings::CLEANUP_CHANGES(), move || {
                        model.write().show_changes(&id)
                    })
                    .named(strings::cleanup_changes_named(&row.name))
                    .disabled(removing),
                );
            }
            // Merging needs the session's branch: a record whose branch is gone has nothing to merge.
            let merging = model.read().merge_open() == Some(row.id.as_str());
            let id = row.id.clone();
            list = list.child(
                action(
                    if merging {
                        strings::CANCEL_MERGE()
                    } else {
                        strings::MERGE_SESSION()
                    },
                    move || model.write().toggle_merge_box(&id),
                )
                .named(strings::merge_row_named(&row.name))
                .disabled(removing),
            );
            if merging {
                list = list.child(rect().key(row.id.clone()).child(MergeBox {
                    id: row.id.clone(),
                    name: row.name.clone(),
                }));
            }
            let id = row.id.clone();
            list = list.child(
                action(strings::CLEANUP_REMOVE(), move || {
                    model.write().remove_session(&id)
                })
                .named(if busy {
                    strings::cleanup_remove_busy_named(&row.name)
                } else {
                    strings::cleanup_remove_named(&row.name)
                })
                .disabled(removing || busy),
            );
            if row.gone {
                let id = row.id.clone();
                list = list.child(
                    action(strings::CLEANUP_FORGET(), move || {
                        model.write().forget_session(&id)
                    })
                    .named(if busy {
                        strings::cleanup_forget_busy_named(&row.name)
                    } else {
                        strings::cleanup_forget_named(&row.name)
                    })
                    .disabled(removing || busy),
                );
            }
        }
        if !view.unrecorded.is_empty() && !asking {
            list = list.child(text(
                strings::CLEANUP_UNRECORDED(),
                LETRA_90,
                OSCURO.tinta_2,
            ));
        }
        for item in view.unrecorded.iter().filter(|_| !asking) {
            list = list.child(text(
                &strings::cleanup_unrecorded(item),
                LETRA_90,
                OSCURO.tinta,
            ));
        }
        if !view.stale.is_empty() && !asking {
            list = list.child(text(strings::CLEANUP_STALE(), LETRA_90, OSCURO.tinta_2));
        }
        for lock in view.stale.iter().filter(|_| !asking) {
            list = list.child(text(
                &strings::cleanup_stale(&lock.worktree, lock.pid),
                LETRA_90,
                OSCURO.tinta,
            ));
            let worktree = lock.worktree.clone();
            list = list.child(
                action(strings::CLEANUP_UNLOCK(), move || {
                    model.write().unlock_stale_lock(&worktree)
                })
                .named(strings::cleanup_unlock_named(&lock.worktree))
                .disabled(unlocking),
            );
        }
        for error in view.error.iter().chain(&view.refused) {
            list = list.child(text(error, LETRA_90, OSCURO.estado.fallido));
        }
        card = card.child(
            // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to the room
            ScrollView::new()
                .scrollbar(scrollbar)
                .height(Size::Inner)
                .max_height(Size::px(room))
                .child(list),
        );
        let mut buttons = rect().horizontal().spacing(ESPACIO_8);
        if let Some(ask) = &view.confirm {
            let id = ask.id.clone();
            let mut force = action(strings::CLEANUP_FORCE(), move || {
                model.write().confirm_removal(&id)
            });
            if let Some(name) = &asked_busy {
                force = force
                    .named(strings::cleanup_force_busy_named(name))
                    .disabled(true);
            }
            buttons = buttons
                .child(action(strings::CANCEL(), move || {
                    model.write().escape_cleanup()
                }))
                .child(force);
        } else {
            buttons = buttons.child(action(strings::CLEANUP_CLOSE(), move || {
                model.write().close_cleanup()
            }));
        }
        card = card.child(buttons);
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .expanded()
            .layer(Layer::Overlay)
            .center()
            .child(card)
            .into_element()
    }
}

fn text(text: &str, size: f32, ink: gvade_core::tokens::Rgba) -> Label {
    label()
        .text(text.to_owned())
        .font_size(size)
        .color(theme::color(ink))
}
