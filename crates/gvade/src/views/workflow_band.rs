//! The workflow band (T5, Q-119, Q-120): under the workspace header, where the work stands, read from the repo's own
//! workflow files with each scan. Folded it is one line; open it shows every field, takes at most half the window
//! height and scrolls on its own. All it writes is the answer to an open question
//! (T37), through the model.

use std::path::PathBuf;

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_24, LETRA_75, LETRA_85, OBJETIVO_TACTIL,
    OSCURO, Rgba,
};
use gvade_core::workflow::{Question, WorkflowCard};

use super::widgets::{action, field as text_field, scrollbar};
use crate::model::{GitAction, Model, Status};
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

/// The height of the line that says how the last check went, or why Run check is off.
const RESULT_HEIGHT: f32 = ESPACIO_24;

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
        let content = Details {
            root: open.root.clone(),
            busy: card
                .open_questions
                .iter()
                .filter_map(number)
                .filter(|number| open.is_answering(*number))
                .collect(),
            card: card.clone(),
        };
        // Run check (Q-273): the T8 gate and one git job at a time, as the header's buttons.
        let trusted = open.git.as_ref().is_some_and(|git| git.trusted);
        let running = open.actions.running.is_some();
        let reason = if !trusted {
            Some(strings::TRUST_FIRST().to_owned())
        } else if running {
            Some(strings::GIT_JOB_RUNNING().to_owned())
        } else {
            None
        };
        let last = read
            .last_check()
            .map(|report| strings::last_check(&report.commit, &report.line));
        let blocked = reason.is_some();
        let checked = [last, reason]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        let window = Platform::get().current_window();
        let height = window.root_size.read().height;

        let text = summary(card);
        let text = if text.is_empty() {
            strings::BAND_EMPTY().to_string()
        } else {
            text
        };
        let toggle = if band_open {
            strings::BAND_FOLD()
        } else {
            strings::BAND_OPEN()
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
            .child(
                action(strings::RUN_CHECK(), move || {
                    model.write().run_git(GitAction::Check)
                })
                .disabled(blocked),
            )
            .child(action(toggle, move || model.write().toggle_band()));
        let checked_shown = !checked.is_empty();
        let result = checked_shown.then(|| {
            rect()
                .a11y_alt(checked.clone())
                .width(Size::fill())
                .height(Size::px(RESULT_HEIGHT))
                .padding((0., ESPACIO_12))
                .main_align(Alignment::Center)
                .child(
                    label()
                        .text(checked)
                        .width(Size::fill())
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .font_size(LETRA_75)
                        .color(theme::color(OSCURO.tinta_2)),
                )
        });

        // The line is always there: the details have what the half of the window leaves.
        let taken = OBJETIVO_TACTIL + if checked_shown { RESULT_HEIGHT } else { 0. };
        let room = (height / 2. - taken).max(0.);
        let details = band_open.then(|| {
            rect().a11y_alt(strings::BAND_DETAILS()).child(
                // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to the room
                ScrollView::new()
                    .scrollbar(scrollbar)
                    .height(Size::Inner)
                    .max_height(Size::px(room))
                    .child(content),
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
            .maybe_child(result)
            .maybe_child(details)
    }
}

/// Every field of the card.
#[derive(PartialEq)]
struct Details {
    /// The workspace the card is of.
    root: PathBuf,
    /// The numbers of the questions being answered.
    busy: Vec<u64>,
    card: WorkflowCard,
}

impl Component for Details {
    fn render(&self) -> impl IntoElement {
        let card = &self.card;
        let known = [
            (strings::TASK(), &card.task),
            (strings::NEXT_STEP(), &card.next_step),
            (strings::CHECK(), &card.check),
            (strings::LAST_STABLE_POINT(), &card.last_stable_point),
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
            body = body.child(title(strings::BRANCHES()));
        }
        for row in &card.branch_rows {
            body = body.child(field(
                format!("{} \u{b7} {}", row.label, row.branch),
                row.value.clone(),
            ));
        }
        if !card.open_questions.is_empty() {
            body = body.child(title(strings::OPEN_QUESTIONS()));
        }
        if !card.open_questions.is_empty() {
            // Keyed, so that what is typed in a field stays with its question and its workspace.
            let mut questions = rect()
                .key("questions")
                .width(Size::fill())
                .spacing(ESPACIO_8);
            for (index, question) in card.open_questions.iter().enumerate() {
                let before = &card.open_questions[..index];
                let repeat = before.iter().filter(|one| one.id == question.id).count();
                let controls = number(question).map(|number| Answers {
                    root: self.root.clone(),
                    id: question.id.clone(),
                    number,
                    busy: self.busy.contains(&number),
                });
                questions = questions.child(
                    rect()
                        .key((&self.root, &question.id, repeat))
                        .width(Size::fill())
                        .spacing(ESPACIO_4)
                        .child(wrapped(asked(question), LETRA_85, OSCURO.tinta))
                        .maybe_child(controls),
                );
            }
            body = body.child(questions);
        }
        if !card.notices.is_empty() {
            body = body.child(title(strings::NOTICES()));
        }
        for notice in &card.notices {
            let text = strings::workflow_notice(notice, &strings::one_line(&notice.path));
            body = body.child(text_line(text, LETRA_85, OSCURO.tinta_2).width(Size::fill()));
        }
        body
    }
}

/// The question and what is recommended for it.
fn asked(question: &Question) -> String {
    let mut text = format!("{}: {}", question.id, question.question);
    if let Some(recommendation) = &question.recommendation {
        text.push_str(" \u{2192} ");
        text.push_str(recommendation);
    }
    text
}

/// The number in an id such as `Q-12`.
fn number(question: &Question) -> Option<u64> {
    question.id.strip_prefix("Q-")?.parse().ok()
}

/// The controls that answer one question, each answer written on its own.
#[derive(PartialEq)]
struct Answers {
    root: PathBuf,
    id: String,
    number: u64,
    busy: bool,
}

impl Component for Answers {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let typed = use_state(String::new);
        let number = self.number;
        let [ok_root, enter_root, button_root] = [(); 3].map(|()| self.root.clone());
        let ok = action(strings::ANSWER_OK(), move || {
            // The answer is the button's own word.
            model.write().answer(&ok_root, number, strings::ANSWER_OK())
        })
        .named(strings::answer_ok(&self.id))
        .disabled(self.busy);
        let free = text_field(strings::ANSWER_FIELD(), typed, move |text| {
            model.write().answer(&enter_root, number, &text)
        })
        .named(strings::answer_field(&self.id))
        .disabled(self.busy);
        let send = action(strings::ANSWER(), move || {
            let text = typed.peek().clone();
            model.write().answer(&button_root, number, &text)
        })
        .named(strings::answer_button(&self.id))
        .disabled(self.busy);
        rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8)
            .child(ok)
            .child(rect().width(Size::flex(1.)).child(free))
            .child(send)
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
