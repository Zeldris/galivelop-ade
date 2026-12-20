//! The trust dialog (T8 done-when 10, Q-210): the files the agents read in the workspace, per agent, each marked new,
//! changed or gone, and the links that leave it with their message. No session starts here until the person trusts
//! the list; Esc or Cancel starts nothing.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OBJETIVO_TACTIL, OSCURO,
};

use super::widgets::{action, scrollbar};
use crate::model::Model;
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct TrustDialogView;

impl Component for TrustDialogView {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let Some(dialog) = model.read().trust_dialog().cloned() else {
            return rect().into_element();
        };
        let accept = if model.read().trust_dialog_starts() {
            strings::TRUST_ACCEPT()
        } else {
            strings::TRUST_ONLY()
        };
        let a11y_id = use_a11y();
        let mut list = rect().spacing(ESPACIO_8);
        if dialog.agents.is_empty() && dialog.gone.is_empty() {
            list = list.child(text(strings::TRUST_NO_FILES(), LETRA_90, OSCURO.tinta_2));
        }
        for (agent, lines) in &dialog.agents {
            list = list.child(text(agent, LETRA_90, OSCURO.tinta));
            for line in lines {
                list = list.child(text(
                    &strings::trust_line(&line.path, line.change),
                    LETRA_90,
                    OSCURO.tinta_2,
                ));
                for note in &line.notes {
                    list = list.child(text(note, LETRA_90, OSCURO.estado.fallido));
                }
            }
        }
        if !dialog.gone.is_empty() {
            list = list.child(text(strings::TRUST_GONE(), LETRA_90, OSCURO.tinta));
            for path in &dialog.gone {
                list = list.child(text(
                    &strings::trust_line(path, Some(gvade_core::trust::Change::Gone)),
                    LETRA_90,
                    OSCURO.tinta_2,
                ));
            }
        }
        if !dialog.worktree.is_empty() || !dialog.worktree_gone.is_empty() {
            list = list.child(text(strings::TRUST_WORKTREE(), LETRA_100, OSCURO.tinta));
        }
        for (agent, lines) in &dialog.worktree {
            list = list.child(text(agent, LETRA_90, OSCURO.tinta));
            for line in lines {
                list = list.child(text(
                    &strings::trust_line(&line.path, line.change),
                    LETRA_90,
                    OSCURO.tinta_2,
                ));
                for note in &line.notes {
                    list = list.child(text(note, LETRA_90, OSCURO.estado.fallido));
                }
            }
        }
        for path in &dialog.worktree_gone {
            list = list.child(text(
                &strings::trust_line(path, Some(gvade_core::trust::Change::Gone)),
                LETRA_90,
                OSCURO.tinta_2,
            ));
        }
        let mut card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::TRUST_DIALOG())
            .width(Size::px(560.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().cancel_trust();
                }
            })
            .child(text(strings::TRUST_DIALOG(), LETRA_100, OSCURO.tinta))
            .child(text(
                &strings::trust_workspace(&dialog.workspace),
                LETRA_90,
                OSCURO.tinta_2,
            ))
            .child(text(
                if dialog.changed {
                    strings::TRUST_CHANGED()
                } else {
                    strings::TRUST_NOT_TRUSTED()
                },
                LETRA_90,
                OSCURO.tinta,
            ))
            .child(text(strings::TRUST_GIT(), LETRA_90, OSCURO.tinta_2));
        if let Some(warning) = &dialog.warning {
            card = card.child(text(warning, LETRA_90, OSCURO.estado.fallido));
        }
        card = card
            .child(
                // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to a cap
                ScrollView::new()
                    .scrollbar(scrollbar)
                    .height(Size::Inner)
                    .max_height(Size::px(OBJETIVO_TACTIL * 8.))
                    .child(list),
            )
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .child(action(accept, move || model.write().trust_workspace()))
                    .child(action(strings::CANCEL(), move || {
                        model.write().cancel_trust()
                    })),
            );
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
