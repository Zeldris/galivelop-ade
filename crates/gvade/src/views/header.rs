//! The workspace header (Q-95): the name, the branch or short sha, the workflow mark, the path dimmed and the refresh
//! button.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_6, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, LETRA_100, OSCURO, Rgba,
};

use super::widgets::action;
use crate::model::{Model, Status};
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct Header;

impl Component for Header {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let Some(open) = read.active() else {
            return rect();
        };
        let workflow = matches!(&open.status, Status::Ready(workspace) if workspace.uses_workflow);
        let mark = workflow.then(|| {
            rect()
                .padding((0., ESPACIO_6))
                .border(
                    Border::new()
                        .fill(theme::color(OSCURO.filete))
                        .width(ESPACIO_1),
                )
                .child(line(
                    strings::WORKFLOW.to_string(),
                    LETRA_75,
                    OSCURO.tinta_2,
                ))
        });
        // Each part has its share of the line, so that a long one cuts itself and pushes nothing out.
        let first = rect()
            .width(Size::fill())
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8)
            .child(line(open.name.clone(), LETRA_100, OSCURO.tinta).max_width(Size::percent(45.)))
            .child(
                line(
                    super::head_or_status(&open.status),
                    LETRA_85,
                    OSCURO.tinta_2,
                )
                .max_width(Size::percent(35.)),
            )
            .maybe_child(mark);
        let words = rect()
            .width(Size::flex(1.))
            .overflow(Overflow::Clip)
            .child(first)
            .child(
                line(open.root.display().to_string(), LETRA_75, OSCURO.texto_3).width(Size::fill()),
            );
        rect()
            .expanded()
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding((0., ESPACIO_12))
            .spacing(ESPACIO_12)
            .child(words)
            .child(action(strings::REFRESH, move || model.write().refresh()))
    }
}

/// One line of text, cut with an ellipsis.
fn line(text: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(text)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .font_size(size)
        .color(theme::color(ink))
}
