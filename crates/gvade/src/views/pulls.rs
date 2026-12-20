//! The Pull requests view, list part (T12 B3a, Q-309 to Q-311): where the file view is, the repo's pull requests
//! with the Open / Closed switch, the current branch's one first and marked, and beside it the pane where the
//! detail of one will go. Under [`DETAIL_MIN_WIDTH`] only the list shows.

use freya::prelude::*;
use gvade_core::github::Repo;
use gvade_core::github::pulls::{PullDetail, PullRequest};
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_85, LETRA_90, LETRA_100, OSCURO,
    Rgba,
};
use std::time::{SystemTime, UNIX_EPOCH};

use super::header::GIT_MENU_CORTE_ANCHO;
use super::pull_form::PullForm;
use super::widgets::{action, scroll};
use crate::github_pulls::{PullsShown, ordered, pull_page};
use crate::model::Model;
use crate::{strings, theme};

/// Under this window width the list shows alone, as the header folds its buttons.
pub const DETAIL_MIN_WIDTH: f32 = GIT_MENU_CORTE_ANCHO;

fn words(text: impl Into<String>, size: f32, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .font_size(size)
        .color(theme::color(ink))
}

/// One row: number, title, author, head and base, draft, state, checks and review; the current branch's is marked.
fn row(pull: &PullRequest, current: bool, repo: Option<&Repo>, mut model: State<Model>) -> Rect {
    let number = pull.number;
    let page = repo.and_then(|repo| pull_page(repo, number).ok());
    let mut top = rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_8)
        .child(words(
            strings::pull_number(number),
            LETRA_100,
            OSCURO.tinta_2,
        ))
        .child(words(pull.title.clone(), LETRA_100, OSCURO.tinta).width(Size::flex(1.)));
    if current {
        top = top.child(words(strings::PULLS_CURRENT(), LETRA_85, OSCURO.tinta));
    }
    let mut facts = rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_12)
        .child(words(
            strings::pull_by(&pull.author),
            LETRA_85,
            OSCURO.tinta_2,
        ))
        .child(words(
            strings::pull_branches(&pull.head, &pull.base),
            LETRA_85,
            OSCURO.tinta_2,
        ));
    if pull.draft {
        facts = facts.child(words(strings::PULLS_DRAFT(), LETRA_85, OSCURO.tinta));
    }
    facts = facts
        .child(words(
            strings::pull_state(pull.state),
            LETRA_85,
            OSCURO.tinta,
        ))
        .child(words(
            strings::pull_checks(&pull.checks),
            LETRA_85,
            OSCURO.tinta,
        ))
        .child(words(
            strings::pull_review(pull.review),
            LETRA_85,
            OSCURO.tinta,
        ));
    let open = action(strings::PULLS_BROWSER(), move || {
        if let Some(url) = &page {
            Platform::get().open_url(url.clone());
        }
    })
    .named(strings::pull_browser_name(number))
    .disabled(repo.is_none());
    rect()
        .key(number)
        .a11y_focusable(true)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(strings::pull_row_name(number))
        .on_press(move |_| model.write().select_pull(Some(number)))
        .width(Size::fill())
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_8)
        .padding(ESPACIO_8)
        .border(
            Border::new()
                .fill(theme::color(OSCURO.filete))
                .width(ESPACIO_1),
        )
        .child(
            rect()
                .width(Size::flex(1.))
                .spacing(ESPACIO_4)
                .overflow(Overflow::Clip)
                .child(top)
                .child(facts),
        )
        .child(open)
}

/// The time of a read as the clock of UTC.
fn clock(at: SystemTime) -> String {
    let seconds = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!(
        "{:02}:{:02} UTC",
        seconds % 86_400 / 3600,
        seconds % 3600 / 60
    )
}

/// A block of text that wraps, for what is long (the description is plain text, as written).
fn plain(text: impl Into<String>, size: f32, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(size)
        .color(theme::color(ink))
}

fn section(title: String, lines: impl IntoIterator<Item = String>, none: &'static str) -> Rect {
    let mut block =
        rect()
            .width(Size::fill())
            .spacing(ESPACIO_4)
            .child(words(title, LETRA_100, OSCURO.tinta));
    let mut any = false;
    for line in lines {
        any = true;
        block = block.child(plain(line, LETRA_85, OSCURO.tinta_2));
    }
    if !any {
        block = block.child(plain(none, LETRA_85, OSCURO.tinta_2));
    }
    block
}

/// The detail of one pull request: what was read of it, or its summary and the read on its way or failed.
fn detail_pane(
    number: u64,
    summary: Option<&PullRequest>,
    read: Option<&crate::github::Read<PullDetail>>,
    reading: bool,
    repo: Option<&Repo>,
    narrow: bool,
    mut model: State<Model>,
) -> Rect {
    let data = read.and_then(|read| read.data.as_ref());
    let summary = data.map(|data| &data.summary).or(summary);
    let page = repo.and_then(|repo| pull_page(repo, number).ok());
    let mut top = rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_8);
    if narrow {
        top = top.child(action(strings::PULLS_DETAIL_BACK(), move || {
            model.write().select_pull(None)
        }));
    }
    top = top
        .child(words(
            strings::pull_number(number),
            LETRA_100,
            OSCURO.tinta_2,
        ))
        .child(
            words(
                summary.map(|pull| pull.title.clone()).unwrap_or_default(),
                LETRA_100,
                OSCURO.tinta,
            )
            .width(Size::flex(1.)),
        )
        .child(
            action(strings::PULLS_BROWSER(), move || {
                if let Some(url) = &page {
                    Platform::get().open_url(url.clone());
                }
            })
            .named(strings::pull_browser_name(number))
            .disabled(repo.is_none()),
        );
    let mut body = rect()
        .width(Size::fill())
        .spacing(ESPACIO_12)
        .padding(ESPACIO_16)
        .child(top);
    if let Some(pull) = summary {
        let mut facts = rect()
            .width(Size::fill())
            .horizontal()
            .spacing(ESPACIO_12)
            .child(words(
                strings::pull_by(&pull.author),
                LETRA_85,
                OSCURO.tinta_2,
            ))
            .child(words(
                strings::pull_branches(&pull.head, &pull.base),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        if pull.draft {
            facts = facts.child(words(strings::PULLS_DRAFT(), LETRA_85, OSCURO.tinta));
        }
        facts = facts
            .child(words(
                strings::pull_state(pull.state),
                LETRA_85,
                OSCURO.tinta,
            ))
            .child(words(
                strings::pull_review(pull.review),
                LETRA_85,
                OSCURO.tinta,
            ));
        body = body.child(facts);
    }
    if let Some(why) = read.and_then(|read| read.error.as_ref()) {
        let at = read.and_then(|read| read.at).map(clock);
        body = body.child(plain(
            strings::pull_detail_failed(why, at.as_deref()),
            LETRA_90,
            OSCURO.estado.fallido,
        ));
    }
    match data {
        Some(data) => {
            body = body
                .child(words(
                    strings::pull_mergeable(data.mergeable),
                    LETRA_90,
                    OSCURO.tinta,
                ))
                .child(words(
                    strings::pull_checks(&data.summary.checks),
                    LETRA_90,
                    OSCURO.tinta,
                ))
                .child(
                    rect()
                        .width(Size::fill())
                        .spacing(ESPACIO_4)
                        .child(words(strings::PULLS_DESCRIPTION(), LETRA_100, OSCURO.tinta))
                        .child(if data.body.trim().is_empty() {
                            plain(strings::PULLS_NO_DESCRIPTION(), LETRA_85, OSCURO.tinta_2)
                        } else {
                            plain(data.body.clone(), LETRA_85, OSCURO.tinta_2)
                        }),
                )
                .child(section(
                    strings::pull_checks_title(data.checks.len()),
                    data.checks.iter().map(strings::pull_check_line),
                    strings::PULLS_NO_CHECKS(),
                ))
                .child(section(
                    strings::pull_commits_title(data.commits.len()),
                    data.commits.iter().map(strings::pull_commit_line),
                    "",
                ))
                .child(section(
                    strings::pull_files_title(data.files.len()),
                    data.files.iter().map(strings::pull_file_line),
                    "",
                ));
        }
        None if reading => {
            body = body.child(words(
                strings::PULLS_DETAIL_READING(),
                LETRA_90,
                OSCURO.tinta_2,
            ));
        }
        None => {}
    }
    rect()
        .a11y_alt(strings::PULLS_DETAIL())
        .width(if narrow { Size::fill() } else { Size::flex(9.) })
        .overflow(Overflow::Clip)
        .height(Size::fill())
        .border(
            Border::new()
                .fill(theme::color(OSCURO.filete))
                .width(ESPACIO_1),
        )
        .child(scroll(body))
}

#[derive(PartialEq)]
pub struct PullsView;

impl Component for PullsView {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let github = read.github();
        let view = read.pulls();
        let shown = view.map(|one| one.shown).unwrap_or_default();
        let repo = github.and_then(|github| github.repo.data.clone());
        let branch_pull = github
            .and_then(|github| github.branch_pull.data.as_ref())
            .and_then(|pull| pull.as_ref());
        let (list, error, reading) = match shown {
            PullsShown::Open => (
                github.and_then(|github| github.pulls.data.as_deref()),
                github.and_then(|github| github.pulls.error.clone()),
                github.is_none_or(|github| github.reading()),
            ),
            PullsShown::Closed => (
                view.and_then(|one| one.closed.data.as_deref()),
                view.and_then(|one| one.closed.error.clone()),
                view.is_some_and(|one| one.reading()),
            ),
        };
        let switch = |text: &'static str, name: &'static str, which: PullsShown| {
            let mark = if shown == which { "\u{2713} " } else { "" };
            action(format!("{mark}{text}"), move || {
                model.write().set_pulls_shown(which)
            })
            .named(format!(
                "{name}{}",
                if shown == which { " (shown)" } else { "" }
            ))
        };
        let bar = rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8)
            .child(words(strings::PULLS_VIEW(), LETRA_100, OSCURO.tinta).width(Size::flex(1.)))
            .child(switch(
                strings::PULLS_OPEN(),
                strings::PULLS_OPEN_NAME(),
                PullsShown::Open,
            ))
            .child(switch(
                strings::PULLS_CLOSED(),
                strings::PULLS_CLOSED_NAME(),
                PullsShown::Closed,
            ))
            .child(
                action(strings::PULLS_REFRESH(), move || {
                    model.write().pulls_refresh()
                })
                .named(strings::PULLS_REFRESH_NAME().to_owned()),
            )
            .child(
                action(strings::PULL_NEW(), move || {
                    model.write().open_create_form()
                })
                .named(strings::PULL_NEW_NAME().to_owned()),
            )
            .child(action(strings::PULLS_BACK(), move || {
                model.write().close_pulls_view()
            }));
        let mut rows = rect().width(Size::fill()).spacing(ESPACIO_8);
        let rows_of = match (shown, list) {
            (PullsShown::Open, Some(list)) => ordered(list, branch_pull),
            (PullsShown::Closed, Some(list)) => list.to_vec(),
            // Nothing read yet: the branch's own, if it is known, is still the first.
            (PullsShown::Open, None) => branch_pull.cloned().into_iter().collect(),
            (PullsShown::Closed, None) => Vec::new(),
        };
        for pull in &rows_of {
            let current = shown == PullsShown::Open
                && branch_pull.is_some_and(|own| own.number == pull.number);
            rows = rows.child(row(pull, current, repo.as_ref(), model));
        }
        if let Some(why) = &error {
            rows = rows.child(words(
                strings::pulls_read_failed(why),
                LETRA_90,
                OSCURO.estado.fallido,
            ));
        }
        if rows_of.is_empty() && error.is_none() {
            let text = match (reading, shown) {
                (true, _) => strings::PULLS_READING(),
                (false, PullsShown::Open) => strings::PULLS_NONE_OPEN(),
                // "None" only after a successful read: an unread list is not an empty one.
                (false, PullsShown::Closed) if list.is_none() => strings::PULLS_READING(),
                (false, PullsShown::Closed) => strings::PULLS_NONE_CLOSED(),
            };
            rows = rows.child(words(text, LETRA_90, OSCURO.tinta_2));
        }
        let wide = Platform::get().current_window().root_size.read().width >= DETAIL_MIN_WIDTH;
        let selected = view.and_then(|one| one.selected);
        let detail = selected.map(|number| {
            let summary = rows_of
                .iter()
                .find(|pull| pull.number == number)
                .or(branch_pull.filter(|own| own.number == number));
            detail_pane(
                number,
                summary,
                view.and_then(|one| one.details.get(&number)),
                view.is_some_and(|one| one.reading_detail()),
                repo.as_ref(),
                !wide,
                model,
            )
        });
        // The create form takes the detail's place.
        let creating = view.is_some() && read.create_form().is_some_and(|form| form.open);
        let detail = if creating {
            Some(PullForm { narrow: !wide }.into_element())
        } else {
            detail.map(IntoElement::into_element)
        };
        // Under 1200 px one pane at a time: the detail (or the form) replaces the list.
        if !wide && let Some(detail) = detail {
            return rect().expanded().child(detail);
        }
        let left = rect()
            .width(if wide { Size::flex(11.) } else { Size::fill() })
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .padding(ESPACIO_8)
            .child(scroll(rows));
        let right = wide.then(|| {
            detail.unwrap_or_else(|| {
                rect()
                    .a11y_alt(strings::PULLS_DETAIL())
                    .width(Size::flex(9.))
                    .height(Size::fill())
                    .center()
                    .border(
                        Border::new()
                            .fill(theme::color(OSCURO.filete))
                            .width(ESPACIO_1),
                    )
                    .child(words(strings::PULLS_SELECT(), LETRA_100, OSCURO.tinta_2))
                    .into_element()
            })
        });
        // The bar spans both panes, so its buttons always have room.
        rect()
            .expanded()
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .child(bar)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .horizontal()
                    .content(Content::Flex)
                    .child(left)
                    .maybe_child(right),
            )
    }
}
