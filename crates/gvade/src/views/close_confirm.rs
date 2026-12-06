//! The close confirmation (T7 done-when 8 and 17): a workspace with a turn running or a permission request held is
//! closed only after a yes; Esc or No keeps everything.

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OSCURO};

use super::widgets::action;
use crate::model::Model;
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct CloseConfirm;

impl Component for CloseConfirm {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let Some((root, running)) = model
            .read()
            .pending_close()
            .map(|(root, running)| (root.to_path_buf(), running))
        else {
            return rect().into_element();
        };
        let name = root.file_name().map_or_else(
            || root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let a11y_id = use_a11y();
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::CLOSE_CONFIRM_DIALOG)
            .width(Size::px(420.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().cancel_close();
                }
            })
            .child(text(strings::CLOSE_CONFIRM_DIALOG, LETRA_100, OSCURO.tinta))
            .child(text(
                &strings::close_confirm(&name, running),
                LETRA_90,
                OSCURO.tinta_2,
            ))
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .child(action(strings::CLOSE_YES, move || {
                        model.write().confirm_close()
                    }))
                    .child(action(strings::CLOSE_NO, move || {
                        model.write().cancel_close()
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
