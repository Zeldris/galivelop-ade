//! What the header's git buttons say back (T11 done-when 13): one line with the operation that runs or how the last
//! one ended, and the confirmation of a bring in whose branches diverged. The job strip of done-when 14 takes the
//! line's place.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_85, LETRA_90, LETRA_100, OSCURO, Rgba,
};

use super::widgets::action;
use crate::model::Model;
use crate::{strings, theme};

/// The active workspace's line; nothing before its first operation.
#[derive(PartialEq)]
pub struct GitLine;

impl Component for GitLine {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let words = model.read().active().and_then(|open| {
            let actions = &open.actions;
            actions
                .result
                .as_ref()
                .map(strings::git_result)
                .or_else(|| actions.running.map(strings::git_running))
        });
        rect().width(Size::fill()).maybe_child(words.map(|words| {
            rect()
                .width(Size::fill())
                .padding(ESPACIO_8)
                .background(theme::color(OSCURO.superficie_2))
                .child(
                    text(words, LETRA_85, OSCURO.tinta)
                        .width(Size::fill())
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis),
                )
        }))
    }
}

/// Asks before the merge commit; Esc or Cancel merges nothing.
#[derive(PartialEq)]
pub struct MergeConfirm;

impl Component for MergeConfirm {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let Some((ahead, behind)) = model
            .read()
            .active()
            .and_then(|open| open.actions.diverged.as_ref().map(|d| (d.ahead, d.behind)))
        else {
            return rect().into_element();
        };
        let a11y_id = use_a11y();
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::MERGE_DIALOG)
            .width(Size::px(420.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().cancel_merge();
                }
            })
            .child(text(
                strings::MERGE_DIALOG.to_owned(),
                LETRA_100,
                OSCURO.tinta,
            ))
            .child(text(
                strings::merge_diverged(ahead, behind),
                LETRA_90,
                OSCURO.tinta_2,
            ))
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .child(action(strings::MERGE_YES, move || {
                        model.write().confirm_merge()
                    }))
                    .child(action(strings::CANCEL, move || {
                        model.write().cancel_merge()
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

fn text(text: String, size: f32, ink: Rgba) -> Label {
    label().text(text).font_size(size).color(theme::color(ink))
}
