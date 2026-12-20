//! What the header's git buttons ask (T11 done-when 13): the confirmation of a bring in whose branches diverged, the
//! branch menu and the Git menu. The job strip of done-when 14 says what runs and how it ended.

use freya::prelude::*;
use gvade_core::tokens::{
    ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_85, LETRA_90, LETRA_100, OSCURO, Rgba,
};

use super::widgets::{action, field, scroll};
use crate::model::{GitAction, Model, Status};
use crate::{strings, theme};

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
            .a11y_alt(strings::MERGE_DIALOG())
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
                strings::MERGE_DIALOG().to_owned(),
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
                    .child(action(strings::MERGE_YES(), move || {
                        model.write().confirm_merge()
                    }))
                    .child(action(strings::CANCEL(), move || {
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

/// The branch menu (T11 done-when 13): the branches in the groups the core gives, and what can be done to them.
#[derive(PartialEq)]
pub struct BranchMenu;

impl Component for BranchMenu {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let name = use_state(String::new);
        let read = model.read();
        let Some(open) = read.active().filter(|open| open.actions.menu_open) else {
            return rect().into_element();
        };
        let git = open.git.as_ref();
        let trusted = git.is_some_and(|git| git.trusted);
        let merging = git
            .and_then(|git| git.status.as_ref().ok())
            .is_some_and(|status| status.merging);
        let blocked = !trusted || merging || open.actions.running.is_some();
        let workflow = matches!(&open.status, Status::Ready(workspace) if workspace.uses_workflow);
        let item = |text: String, what: GitAction| {
            action(text, move || model.write().run_git(what.clone())).disabled(blocked)
        };
        let title = |words: &str| text(words.to_owned(), LETRA_85, OSCURO.tinta_2);
        let mut list = rect().width(Size::fill()).spacing(ESPACIO_8);
        match git.map(|git| &git.branches) {
            Some(Ok(branches)) => {
                list = list.child(title(strings::BRANCHES_LOCAL()));
                for branch in &branches.local {
                    let row = rect()
                        .horizontal()
                        .spacing(ESPACIO_8)
                        .cross_align(Alignment::Center)
                        .child(text(branch.name.clone(), LETRA_90, OSCURO.tinta));
                    let row = if branch.current {
                        row
                    } else {
                        row.child(item(
                            strings::switch_to(&branch.name),
                            GitAction::Switch(branch.name.clone()),
                        ))
                        .child(item(
                            strings::delete_named(&branch.name),
                            GitAction::DeleteBranch(branch.name.clone()),
                        ))
                    };
                    list = list.child(row);
                }
                if !branches.remote_only.is_empty() {
                    list = list.child(title(strings::BRANCHES_REMOTE()));
                }
                for branch in &branches.remote_only {
                    let full = format!("{}/{}", branch.remote, branch.name);
                    let row = rect()
                        .horizontal()
                        .spacing(ESPACIO_8)
                        .cross_align(Alignment::Center)
                        .child(text(full.clone(), LETRA_90, OSCURO.tinta));
                    // A session's branch on a remote is not switched to here.
                    let row = if branch.session {
                        row.child(text(
                            strings::SESSION_BRANCH_NOTE().to_owned(),
                            LETRA_85,
                            OSCURO.tinta_2,
                        ))
                    } else {
                        row.child(item(
                            strings::switch_to(&full),
                            GitAction::SwitchRemote {
                                remote: branch.remote.clone(),
                                name: branch.name.clone(),
                            },
                        ))
                    };
                    list = list.child(row);
                }
                if !branches.sessions.is_empty() {
                    list = list.child(title(strings::BRANCHES_SESSIONS()));
                }
                for branch in &branches.sessions {
                    list = list.child(
                        rect()
                            .horizontal()
                            .spacing(ESPACIO_8)
                            .child(text(branch.name.clone(), LETRA_90, OSCURO.tinta))
                            .child(text(
                                strings::SESSION_BRANCH_NOTE().to_owned(),
                                LETRA_85,
                                OSCURO.tinta_2,
                            )),
                    );
                }
            }
            Some(Err(why)) => list = list.child(title(why)),
            None => {}
        }
        let create = {
            let create = move || {
                let typed = name.peek().trim().to_owned();
                if !typed.is_empty() && !blocked {
                    model.write().run_git(GitAction::CreateBranch(typed));
                }
            };
            let mut on_enter = create;
            rect()
                .horizontal()
                .spacing(ESPACIO_8)
                .cross_align(Alignment::Center)
                .child(
                    field(strings::BRANCH_NAME_FIELD(), name, move |_| on_enter())
                        .disabled(blocked),
                )
                .child(action(strings::CREATE_BRANCH(), create).disabled(blocked))
        };
        let a11y_id = use_a11y();
        let mut card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::BRANCH_MENU_DIALOG())
            .width(Size::px(520.))
            .height(Size::px(480.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().toggle_branch_menu();
                }
            })
            .child(text(
                strings::BRANCH_MENU_DIALOG().to_owned(),
                LETRA_100,
                OSCURO.tinta,
            ))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(scroll(list)),
            )
            .child(create);
        if workflow {
            card = card.child(item(
                strings::BRING_IN_PROTECTED().to_owned(),
                GitAction::BringInProtected,
            ));
        }
        if !trusted {
            card = card.child(text(
                strings::TRUST_FIRST().to_owned(),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        }
        card = card.child(action(strings::CANCEL(), move || {
            model.write().toggle_branch_menu()
        }));
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .width(Size::fill())
            .height(Size::fill())
            .layer(Layer::Overlay)
            .cross_align(Alignment::Center)
            .padding((48., 0.))
            .child(card)
            .into_element()
    }
}

/// The Git menu of a narrow header (T11 done-when 13): the three buttons the header has no room for.
#[derive(PartialEq)]
pub struct GitMenu;

impl Component for GitMenu {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let Some(open) = read.active().filter(|open| open.actions.git_menu_open) else {
            return rect().into_element();
        };
        let git = open.git.as_ref();
        let trusted = git.is_some_and(|git| git.trusted);
        let merging = git
            .and_then(|git| git.status.as_ref().ok())
            .is_some_and(|status| status.merging);
        let blocked = !trusted || merging || open.actions.running.is_some();
        let item = |name: &'static str, what: GitAction| {
            action(name, move || model.write().run_git(what.clone())).disabled(blocked)
        };
        let a11y_id = use_a11y();
        let mut card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::GIT_MENU_DIALOG())
            .width(Size::px(320.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().toggle_git_menu();
                }
            })
            .child(text(
                strings::GIT_MENU_DIALOG().to_owned(),
                LETRA_100,
                OSCURO.tinta,
            ))
            .child(item(strings::FETCH(), GitAction::Fetch))
            .child(item(strings::BRING_IN(), GitAction::BringIn))
            .child(item(strings::PUSH(), GitAction::Push))
            .child(action(
                super::header::pulls_button_text(read.github()),
                move || {
                    let mut model = model.write();
                    model.toggle_git_menu();
                    model.open_pulls_view();
                },
            ));
        if !trusted {
            card = card.child(text(
                strings::TRUST_FIRST().to_owned(),
                LETRA_85,
                OSCURO.tinta_2,
            ));
        }
        card = card.child(action(strings::CANCEL(), move || {
            model.write().toggle_git_menu()
        }));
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

/// The list of the CI's checks of the last pushed commit, each with its link (T12 done-when 8).
#[derive(PartialEq)]
pub struct CiList;

impl Component for CiList {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let Some(github) = read.github().filter(|github| github.ci_open) else {
            return rect().into_element();
        };
        let mut list = rect().width(Size::fill()).spacing(ESPACIO_8);
        match github.ci.data.as_ref() {
            Some(ci) if !ci.checks.is_empty() => {
                for check in &ci.checks {
                    let mut words =
                        format!("{}: {}", check.name, strings::check_state(check.state));
                    if check.ignored {
                        words = format!("{words} ({})", strings::CI_IGNORED());
                    }
                    let mut row = rect()
                        .horizontal()
                        .spacing(ESPACIO_8)
                        .cross_align(Alignment::Center)
                        .child(text(words, LETRA_90, OSCURO.tinta));
                    if let Some(url) = check
                        .url
                        .clone()
                        .filter(|url| super::terminal_panel::openable(url))
                    {
                        row = row
                            .child(text(url.clone(), LETRA_85, OSCURO.tinta_2))
                            .child(action(strings::CI_OPEN_LINK(), move || {
                                Platform::get().open_url(url.clone())
                            }));
                    }
                    list = list.child(row);
                }
            }
            _ => {
                list = list.child(text(
                    strings::ci_list_empty(&github.shown(std::time::Instant::now())),
                    LETRA_90,
                    OSCURO.tinta_2,
                ))
            }
        }
        if let Some(why) = &github.ci.error {
            list = list.child(text(strings::ci_read_failed(why), LETRA_85, OSCURO.tinta_2));
        }
        let a11y_id = use_a11y();
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::CI_LIST())
            .width(Size::px(520.))
            .height(Size::px(360.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().toggle_ci_list();
                }
            })
            .child(text(strings::CI_LIST().to_owned(), LETRA_100, OSCURO.tinta))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(scroll(list)),
            )
            .child(action(strings::CANCEL(), move || {
                model.write().toggle_ci_list()
            }));
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .width(Size::fill())
            .height(Size::fill())
            .layer(Layer::Overlay)
            .cross_align(Alignment::Center)
            .padding((48., 0.))
            .child(card)
            .into_element()
    }
}
