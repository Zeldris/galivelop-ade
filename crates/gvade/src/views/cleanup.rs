//! The cleanup view (T7 done-when 19, the listing): the ended sessions of the active workspace with branch, base and
//! the state of each, and the worktrees nobody recorded, marked. Read only; Esc closes it.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OBJETIVO_TACTIL, OSCURO,
};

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
            .a11y_alt(strings::CLEANUP_DIALOG)
            .width(Size::px(560.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().close_cleanup();
                }
            })
            .child(text(strings::CLEANUP_DIALOG, LETRA_100, OSCURO.tinta));
        // The list scrolls in what the window leaves, so the title and Close stay in sight.
        let height = Platform::get().current_window().root_size.read().height;
        let room = (height - OBJETIVO_TACTIL * 4.).max(OBJETIVO_TACTIL);
        let mut list = rect().width(Size::fill()).spacing(ESPACIO_12);
        if view.loading {
            list = list.child(text(strings::CLEANUP_LOADING, LETRA_90, OSCURO.tinta_2));
        } else if view.rows.is_empty() {
            list = list.child(text(strings::CLEANUP_NONE, LETRA_90, OSCURO.tinta_2));
        }
        for row in &view.rows {
            let (state, ink) = match &row.status {
                Ok(status) => (strings::cleanup_state(status), OSCURO.tinta),
                Err(error) => (error.clone(), OSCURO.estado.fallido),
            };
            list = list.child(text(
                &strings::cleanup_row(&row.name, &row.branch, &row.base, &state),
                LETRA_90,
                ink,
            ));
        }
        if !view.unrecorded.is_empty() {
            list = list.child(text(strings::CLEANUP_UNRECORDED, LETRA_90, OSCURO.tinta_2));
        }
        for item in &view.unrecorded {
            list = list.child(text(
                &strings::cleanup_unrecorded(item),
                LETRA_90,
                OSCURO.tinta,
            ));
        }
        if let Some(error) = &view.error {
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
        card = card.child(
            rect()
                .horizontal()
                .spacing(ESPACIO_8)
                .child(action(strings::CLEANUP_CLOSE, move || {
                    model.write().close_cleanup()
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
