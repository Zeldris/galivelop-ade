//! The workflow band (T5, Q-119, Q-120): under the workspace header, where the work stands, read from the repo's own
//! workflow files with each scan. Folded it is one line; open it shows every field, takes at most half the window
//! height and scrolls on its own. Read-only.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, OBJETIVO_TACTIL, OSCURO, Rgba,
};
use gvade_core::workflow::WorkflowCard;

use super::widgets::{action, scrollbar};
use crate::model::{Model, Status};
use crate::{strings, theme};

/// Whether the active workspace shows the band: it is ready, uses the workflow and has read its card.
pub fn is_shown(model: &Model) -> bool {
    model.active().is_some_and(|open| {
        matches!(&open.status, Status::Ready(workspace) if workspace.uses_workflow)
            && open.card.is_some()
    })
}

/// The folded line: the task, the next step and the counts that are known, apart by a dot.
pub fn summary(card: &WorkflowCard) -> String {
    let parts = [
        card.task.clone(),
        card.next_step.clone(),
        Some(strings::open_questions(card.open_questions.len())),
        card.pending.map(strings::pending),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|part| !part.trim().is_empty())
        .collect();
    parts.join(" \u{b7} ")
}

/// A configured path that is shown on one line: every control character, the line breaks and tabs among them, is a
/// space.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[derive(PartialEq)]
pub struct WorkflowBand;

impl Component for WorkflowBand {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let Some(open) = read.active() else {
            return rect();
        };
        let Some(card) = &open.card else {
            return rect();
        };
        let band_open = open.band_open;
        let window = Platform::get().current_window();
        let height = window.root_size.read().height;

        let text = summary(card);
        let text = if text.is_empty() {
            strings::BAND_EMPTY.to_string()
        } else {
            text
        };
        let toggle = if band_open {
            strings::BAND_FOLD
        } else {
            strings::BAND_OPEN
        };
        let line = rect()
            .width(Size::fill())
            .height(Size::px(OBJETIVO_TACTIL))
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_12)
            .padding((0., ESPACIO_12))
            .child(
                rect()
                    .width(Size::flex(1.))
                    .height(Size::fill())
                    .main_align(Alignment::Center)
                    .on_press(move |_| model.write().toggle_band())
                    .child(text_line(text, LETRA_85, OSCURO.tinta).width(Size::fill())),
            )
            .child(action(toggle, move || model.write().toggle_band()));

        // The line is always there: the details have what the half of the window leaves.
        let room = (height / 2. - OBJETIVO_TACTIL).max(0.);
        let details = band_open.then(|| {
            rect().a11y_alt(strings::BAND_DETAILS).child(
                // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to the room
                ScrollView::new()
                    .scrollbar(scrollbar)
                    .height(Size::Inner)
                    .max_height(Size::px(room))
                    .child(Details(card.clone())),
            )
        });
        rect()
            .width(Size::fill())
            .border(
                Border::new()
                    .fill(theme::color(OSCURO.filete))
                    .width(ESPACIO_1)
                    .alignment(BorderAlignment::Inner),
            )
            .child(line)
            .maybe_child(details)
    }
}

/// Every field of the card.
#[derive(PartialEq)]
struct Details(WorkflowCard);

impl Component for Details {
    fn render(&self) -> impl IntoElement {
        let card = &self.0;
        let known = [
            (strings::TASK, &card.task),
            (strings::NEXT_STEP, &card.next_step),
            (strings::CHECK, &card.check),
            (strings::LAST_STABLE_POINT, &card.last_stable_point),
        ];
        let mut body = rect()
            .width(Size::fill())
            .padding((ESPACIO_4, ESPACIO_12))
            .spacing(ESPACIO_8);
        for (name, value) in known {
            if let Some(value) = value {
                body = body.child(field(name.to_string(), value.clone()));
            }
        }
        for row in &card.other_rows {
            body = body.child(field(row.label.clone(), row.value.clone()));
        }
        if !card.branch_rows.is_empty() {
            body = body.child(title(strings::BRANCHES));
        }
        for row in &card.branch_rows {
            body = body.child(field(
                format!("{} \u{b7} {}", row.label, row.branch),
                row.value.clone(),
            ));
        }
        if !card.open_questions.is_empty() {
            body = body.child(title(strings::OPEN_QUESTIONS));
        }
        for question in &card.open_questions {
            let mut text = format!("{}: {}", question.id, question.question);
            if let Some(recommendation) = &question.recommendation {
                text.push_str(" \u{2192} ");
                text.push_str(recommendation);
            }
            body = body.child(wrapped(text, LETRA_85, OSCURO.tinta));
        }
        if !card.notices.is_empty() {
            body = body.child(title(strings::NOTICES));
        }
        for notice in &card.notices {
            let mut notice = notice.clone();
            notice.path = one_line(&notice.path);
            body = body
                .child(text_line(notice.to_string(), LETRA_85, OSCURO.tinta_2).width(Size::fill()));
        }
        body
    }
}

fn title(text: &'static str) -> Label {
    wrapped(text.to_string(), LETRA_75, OSCURO.texto_3)
}

fn field(name: String, value: String) -> impl IntoElement {
    rect()
        .width(Size::fill())
        .child(wrapped(name, LETRA_75, OSCURO.tinta_2))
        .child(wrapped(value, LETRA_85, OSCURO.tinta))
}

fn wrapped(text: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(text)
        .width(Size::fill())
        .font_size(size)
        .color(theme::color(ink))
}

/// One line of text, cut with an ellipsis.
fn text_line(text: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(text)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .font_size(size)
        .color(theme::color(ink))
}
