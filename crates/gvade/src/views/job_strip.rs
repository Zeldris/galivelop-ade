//! The job strip (T11 done-when 14, Q-270): at the bottom of the workspace screen, one line with the name of the git
//! job and whether it runs or how it ended; open, the job's output scrolled to its end and Cancel. The result stays
//! until the next job. After a merge job that failed once it merged, the line offers Undo merge.

use std::cell::Cell;
use std::rc::Rc;

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_8, ESPACIO_72, LETRA_75, LETRA_85, OSCURO};

use super::widgets::{action, scrollbar};
use crate::model::{GitAction, Model};
use crate::{strings, theme};

/// The height of the open output: a few lines, so that the strip leaves the file view room at 960 x 600.
const OUTPUT_HEIGHT: f32 = ESPACIO_72 * 2.;

/// The active workspace's strip; before its first job it holds only the Terminal button.
#[derive(PartialEq)]
pub struct JobStrip;

impl Component for JobStrip {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let mut scroll = use_scroll_controller(ScrollConfig::default);
        let seen = use_hook(|| Rc::new(Cell::new(0_u64)));
        let read = model.read();
        let Some(open) = read.active() else {
            return idle(model);
        };
        let actions = &open.actions;
        let words = actions
            .result
            .as_ref()
            .map(strings::git_result)
            .or_else(|| actions.running.as_ref().map(strings::git_running));
        let Some(words) = words else {
            drop(read);
            return idle(model);
        };
        let running = actions.running.is_some();
        let opened = actions.strip_open;
        let undoable = !running
            && actions
                .result
                .as_ref()
                .is_some_and(|result| result.undoable);
        let busy = running;
        let lines = actions.output.lines();
        // Only output that grew moves the view: a render for another reason leaves where it is. The count of lines
        // ever written grows after the kept ones reach their cap.
        let total = actions.output.total();
        if opened && seen.replace(total) != total {
            scroll.scroll_to(ScrollPosition::End, Direction::Vertical);
        }
        drop(read);

        let toggle = action(
            if opened {
                strings::HIDE_OUTPUT()
            } else {
                strings::SHOW_OUTPUT()
            },
            move || {
                seen.set(0);
                model.write().toggle_job_strip()
            },
        );
        let line = rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8)
            .child(
                label()
                    .text(words)
                    .width(Size::flex(1.))
                    .max_lines(2)
                    .text_overflow(TextOverflow::Ellipsis)
                    .font_size(LETRA_85)
                    .color(theme::color(OSCURO.tinta)),
            )
            .child(toggle)
            .maybe_child(
                (opened && busy)
                    .then(|| action(strings::CANCEL_JOB(), move || model.write().cancel_git())),
            )
            .maybe_child(undoable.then(|| {
                action(strings::UNDO_MERGE(), move || {
                    model.write().run_git(GitAction::UndoMerge)
                })
            }))
            .child(terminal_button(model));
        let output = opened.then(|| {
            let body = if lines.is_empty() {
                vec![
                    label()
                        .text(strings::NO_OUTPUT())
                        .font_size(LETRA_75)
                        .color(theme::color(OSCURO.tinta_2)),
                ]
            } else {
                lines
                    .into_iter()
                    .map(|text| {
                        label()
                            .text(text)
                            .width(Size::fill())
                            .font_size(LETRA_75)
                            .color(theme::color(OSCURO.tinta))
                    })
                    .collect()
            };
            rect()
                .a11y_alt(strings::JOB_OUTPUT())
                .width(Size::fill())
                .height(Size::px(OUTPUT_HEIGHT))
                .overflow(Overflow::Clip)
                .background(theme::color(OSCURO.fondo))
                .child(
                    // brand: allowed, Freya's controlled scroll (to follow the end) with the brand's scrollbar
                    ScrollView::new_controlled(scroll)
                        .scrollbar(scrollbar)
                        .child(rect().width(Size::fill()).padding(ESPACIO_8).children(body)),
                )
        });
        rect()
            .a11y_alt(strings::JOB_STRIP())
            .width(Size::fill())
            .padding(ESPACIO_8)
            .spacing(ESPACIO_8)
            .background(theme::color(OSCURO.superficie_2))
            .child(line)
            .maybe_child(output)
            .into_element()
    }
}

/// The strip with no job to tell of: only the Terminal button, at its right end. Not named as the job strip.
fn idle(model: State<Model>) -> Element {
    rect()
        .width(Size::fill())
        .horizontal()
        .main_align(Alignment::End)
        .padding(ESPACIO_8)
        .background(theme::color(OSCURO.superficie_2))
        .child(terminal_button(model))
        .into_element()
}

fn terminal_button(mut model: State<Model>) -> impl IntoElement {
    action(strings::TERMINAL(), move || model.write().toggle_terminal())
}
