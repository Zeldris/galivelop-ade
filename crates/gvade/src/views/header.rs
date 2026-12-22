//! The workspace header (Q-95, Q-274): the name, the branch or short sha, the workflow mark, the path dimmed, what git
//! says of the checkout and the refresh button.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_6, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, LETRA_100, OSCURO, Rgba,
};

use super::widgets::action;
use crate::model::{GitAction, Model, Status};
use crate::{strings, theme};

/// Under this window width Fetch, Bring in and Push fold into one Git menu (T11 done-when 13).
pub const GIT_MENU_CORTE_ANCHO: f32 = 1200.;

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
                    strings::WORKFLOW().to_string(),
                    LETRA_75,
                    OSCURO.tinta_2,
                ))
        });
        let head_text = super::head_or_status(&open.status);
        let head = if open.git.as_ref().is_some_and(|git| git.status.is_ok()) {
            // The branch name opens the branch menu.
            rect()
                .max_width(Size::percent(35.))
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(strings::BRANCH_MENU())
                .on_press(move |_| model.write().toggle_branch_menu())
                .child(line(head_text, LETRA_85, OSCURO.tinta))
        } else {
            rect()
                .max_width(Size::percent(35.))
                .child(line(head_text, LETRA_85, OSCURO.tinta_2))
        };
        // Each part has its share of the line, so that a long one cuts itself and pushes nothing out.
        let github = read.github();
        let ci = github
            .filter(|github| github.repo.data.is_some())
            .map(|github| {
                let shown = github.shown(std::time::Instant::now());
                rect()
                    .a11y_focusable(true)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(strings::ci_spoken(&shown))
                    .on_press(move |_| model.write().toggle_ci_list())
                    .child(line(strings::ci_mark(&shown), LETRA_85, OSCURO.tinta))
            });
        // Why GitHub is out of reach, short; the long text is its name (the header is tight).
        let chip = github
            .and_then(|github| github.availability())
            .and_then(|availability| match availability {
                crate::github::Availability::Ready => None,
                crate::github::Availability::GhMissing => {
                    Some((strings::GH_CHIP_MISSING(), strings::GH_CHIP_MISSING_NAME()))
                }
                crate::github::Availability::SignedOut => Some((
                    strings::GH_CHIP_SIGNED_OUT(),
                    strings::GH_CHIP_SIGNED_OUT_NAME(),
                )),
                crate::github::Availability::NoRepo(_) => {
                    Some((strings::GH_CHIP_NO_REPO(), strings::GH_CHIP_NO_REPO_NAME()))
                }
            })
            .map(|(short, name)| {
                action(short, move || model.write().open_github_dialog()).named(name.to_owned())
            });
        // Plain text like the CI mark: a button's height would push the path out of the header.
        let providers = rect()
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(strings::PROVIDERS_TITLE())
            .on_press(move |_| model.write().open_providers())
            .child(line(
                strings::PROVIDERS_BUTTON().to_string(),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        let gpu = rect()
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(strings::GPU_TITLE())
            .on_press(move |_| model.write().open_gpu())
            .child(line(
                strings::GPU_BUTTON().to_string(),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        let traces = rect()
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(strings::TRACES_TITLE())
            .on_press(move |_| model.write().open_traces())
            .child(line(
                strings::TRACES_BUTTON().to_string(),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        let reading = github.is_some_and(|github| github.reading());
        let first = rect()
            .width(Size::fill())
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8)
            .child(line(open.name.clone(), LETRA_100, OSCURO.tinta).max_width(Size::percent(45.)))
            .child(head)
            .maybe_child(mark)
            .maybe_child(ci)
            .maybe_child(chip)
            .child(providers)
            .child(gpu)
            .child(traces);
        let words = rect()
            .width(Size::flex(1.))
            .overflow(Overflow::Clip)
            .child(first)
            .child(
                line(open.root.display().to_string(), LETRA_75, OSCURO.texto_3).width(Size::fill()),
            );
        let state = open.git.as_ref().map(|git| &git.status);
        let repo = state.and_then(|status| status.as_ref().ok());
        let unread = state
            .and_then(|status| status.as_ref().err())
            .map(|why| line(why.clone(), LETRA_75, OSCURO.tinta_2).max_width(Size::percent(30.)));
        let merging = repo.filter(|repo| repo.merging).map(|_| {
            line(
                strings::MERGE_IN_PROGRESS().to_string(),
                LETRA_85,
                OSCURO.tinta,
            )
        });
        let sync = repo
            .and_then(|repo| repo.upstream.as_ref())
            .filter(|upstream| !upstream.gone)
            .map(|upstream| {
                rect()
                    .a11y_alt(strings::ahead_behind_spoken(
                        &upstream.name,
                        upstream.ahead,
                        upstream.behind,
                    ))
                    .child(line(
                        strings::ahead_behind(upstream.ahead, upstream.behind),
                        LETRA_85,
                        OSCURO.tinta_2,
                    ))
            });
        let trusted = open.git.as_ref().is_some_and(|git| git.trusted);
        // With a merge in progress only its abort and a commit are allowed (Q-268).
        let blocked = !trusted || repo.is_some_and(|repo| repo.merging);
        let button = |text, action_of: GitAction, disabled| {
            action(text, move || model.write().run_git(action_of.clone())).disabled(disabled)
        };
        let abort = repo
            .filter(|repo| repo.merging)
            .map(|_| button(strings::ABORT_MERGE(), GitAction::AbortMerge, !trusted));
        let narrow = Platform::get().current_window().root_size.read().width < GIT_MENU_CORTE_ANCHO;
        let buttons = repo.map(|_| {
            if narrow {
                return rect().child(action(strings::GIT_MENU(), move || {
                    model.write().toggle_git_menu()
                }));
            }
            // With a notice in the row (untrusted, merge in progress) there is no room for the long text next to
            // the branch menu: the button is cut short and keeps its full name. It stays, as the view is read-only
            // and holds the trust offer of the create form.
            let pulls = if blocked
                && github.is_none_or(|github| {
                    github.branch_pull.data.as_ref().is_none_or(Option::is_none)
                }) {
                action(strings::PULLS_BUTTON_SHORT(), move || {
                    model.write().open_pulls_view()
                })
                .named(strings::PULLS_BUTTON().to_owned())
            } else {
                action(pulls_button_text(github), move || {
                    model.write().open_pulls_view()
                })
            };
            rect()
                .horizontal()
                .spacing(ESPACIO_6)
                .child(button(strings::FETCH(), GitAction::Fetch, blocked))
                .child(button(strings::BRING_IN(), GitAction::BringIn, blocked))
                .child(button(strings::PUSH(), GitAction::Push, blocked))
                .child(pulls)
        });
        let untrusted = repo.filter(|_| !trusted).map(|_| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(ESPACIO_6)
                .child(line(
                    strings::TRUST_FIRST().to_string(),
                    LETRA_75,
                    OSCURO.tinta_2,
                ))
                .child(action(strings::TRUST_REPO(), move || {
                    model.write().ask_git_trust()
                }))
        });
        let changes = repo.map(|repo| {
            action(strings::change_count(repo.changes.len()), move || {
                model.write().request_changes_view()
            })
        });
        rect()
            .expanded()
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding((0., ESPACIO_12))
            .spacing(ESPACIO_12)
            .child(words)
            .maybe_child(unread)
            .maybe_child(merging)
            .maybe_child(abort)
            .maybe_child(sync)
            .maybe_child(untrusted)
            .maybe_child(buttons)
            .maybe_child(changes)
            .maybe_child(repo.map(|_| {
                if reading {
                    action(strings::CANCEL_GITHUB_SHORT(), move || {
                        model.write().github_cancel()
                    })
                    .named(strings::CANCEL_GITHUB().to_owned())
                } else {
                    action(strings::REFRESH_GITHUB_SHORT(), move || {
                        model.write().github_refresh()
                    })
                    .named(strings::REFRESH_GITHUB().to_owned())
                }
            }))
            .child(action(strings::REFRESH(), move || model.write().refresh()))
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

/// The Pull requests button's text: "PR #n" when the branch has an open one (Q-322), else "Pull requests".
pub fn pulls_button_text(github: Option<&crate::github::RootGithub>) -> String {
    github
        .and_then(|github| github.branch_pull.data.as_ref())
        .and_then(|pull| pull.as_ref())
        .map_or_else(
            || strings::PULLS_BUTTON().to_owned(),
            |pull| strings::pulls_button_branch(pull.number),
        )
}
