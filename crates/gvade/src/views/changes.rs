//! The Changes tab of the session pane (T9 done-when 10-13): the file list (status letter, path,
//! `+n -m`) and the unified diff of the selected file, side by side from [`SIDE_BY_SIDE_FROM`] window pixels and
//! stacked below; the session commits sit under the uncommitted changes, folded per commit. Added lines are the done
//! green with `+`, removed lines `peligro` magenta with `-`, hunk headers `tinta-2`, and an accepted hunk carries a
//! glyph and a word. [`ChangesTab`] reads the changes when it opens, when a turn ends, on F5, on window focus and
//! after an action; [`ChangesView`] draws what was read.
//! Under it, the commit box commits what is accepted, with the repo's hooks, off the UI thread.
//!
//! Each uncommitted file and hunk is accepted, taken back or rejected with its buttons or with `a`, `u` and `r` while
//! it has the focus; the last reject can be undone. All of it waits while a turn runs. The view holds no index into
//! the changes: the file shown is remembered by its commit and path, and a file read whole only counts for the
//! changes it was read from, so a refresh leaves nothing stale.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use freya::prelude::*;
use gvade_core::changes::{
    self, ActionError, BaseFallback, Body, Changes, Checkout, FileChange, Hunk, HunkState,
    LineKind, Source, Status,
};
use gvade_core::commit::{self, CommitError};
use gvade_core::git::{GitCli, Trust};
use gvade_core::tokens::{ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, OSCURO, Rgba};
use gvade_core::trust::TrustProof;

use super::widgets::{action, field, scroll};
use crate::model::{ChangeKind, ChangesStatus, Model};
use crate::{sessions, strings, theme};

/// The height of the output of a failed commit; longer ones scroll.
const OUTPUT_HEIGHT: f32 = 120.;

/// From this window width the file list and the diff sit side by side; below it the diff goes under the list.
pub const SIDE_BY_SIDE_FROM: f32 = 1200.;

fn text(content: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(content)
        .width(Size::fill())
        .font_size(size)
        .color(theme::color(ink))
}

/// The tab of session `id`, whose worktree is `worktree`: it reads the changes off the UI thread.
#[derive(PartialEq)]
pub struct ChangesTab {
    pub id: String,
    pub worktree: PathBuf,
    pub base_commit: String,
    pub base_branch: Option<String>,
}

impl Component for ChangesTab {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let status = model.read().changes_status(&self.id);
        // The changes with the number of files a commit would hold.
        let mut loaded = use_state(|| None::<Result<(Rc<Changes>, usize), String>>);
        let seen = use_hook(|| Rc::new(Cell::new(None::<(u64, bool)>)));
        // The latest read asked for: an older one that ends after it is dropped.
        let latest = use_hook(|| Rc::new(Cell::new(0_u64)));
        let stale = seen
            .replace(Some((status.epoch, status.blocked)))
            .is_none_or(|(epoch, blocked)| epoch != status.epoch || (blocked && !status.blocked));
        if stale {
            let mine = latest.get() + 1;
            latest.set(mine);
            let latest = latest.clone();
            let worktree = self.worktree.clone();
            let base = self.base_commit.clone();
            let branch = self.base_branch.clone();
            let (mut model, id) = (model, self.id.clone());
            // Scoped to this tab: leaving it (another tab, another session) cancels the read, and a read that ends
            // after the tab is gone writes nothing.
            spawn(async move {
                let read = blocking::unblock(move || {
                    let git = GitCli::default();
                    let changes =
                        changes::read(&git, &worktree, &base, branch.as_deref(), Trust::Trusted)
                            .map_err(|error| error.to_string())?;
                    let accepted = commit::accepted_files(&git, &worktree)
                        .map_err(|error| error.to_string())?;
                    let prefill = commit::prefilled_message(&worktree);
                    Ok::<_, String>((changes, accepted, prefill))
                })
                .await;
                if latest.get() == mine
                    && let Some(mut slot) = loaded.try_write()
                {
                    *slot = Some(read.map(|(changes, accepted, prefill)| {
                        if let Some(mut model) = model.try_write() {
                            model.offer_commit_message(&id, prefill);
                        }
                        (Rc::new(changes), accepted)
                    }));
                }
            });
        }
        let mut accepted = None;
        let body = match &*loaded.read() {
            None => text(
                strings::CHANGES_LOADING().to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Err(error)) => {
                text(strings::changes_failed(error), LETRA_85, OSCURO.tinta).into_element()
            }
            Some(Ok((changes, count))) => {
                accepted = Some(*count);
                ChangesView {
                    worktree: self.worktree.clone(),
                    changes: changes.clone(),
                    controls: Some(Controls {
                        model,
                        id: self.id.clone(),
                        status: status.clone(),
                        workspace: false,
                    }),
                }
                .into_element()
            }
        };
        let bar = accepted.map(|accepted| CommitBar {
            controls: Controls {
                model,
                id: self.id.clone(),
                status: status.clone(),
                workspace: false,
            },
            accepted,
            concludes_merge: false,
        });
        rect()
            .expanded()
            .padding(ESPACIO_8)
            .a11y_alt(strings::CHANGES_TAB())
            .content(Content::Flex)
            .spacing(ESPACIO_4)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(body),
            )
            .maybe_child(bar)
    }
}

/// The commit box: the message, how many files are accepted, the Commit button and, after a failed commit, its
/// output.
#[derive(PartialEq)]
struct CommitBar {
    controls: Controls,
    accepted: usize,
    /// A commit would conclude a merge, so it needs nothing accepted.
    concludes_merge: bool,
}

impl Component for CommitBar {
    fn render(&self) -> impl IntoElement {
        let controls = &self.controls;
        let draft = controls.model.read().commit_box(&controls.id);
        let blank = draft.message.trim().is_empty();
        let nothing = self.accepted == 0 && !self.concludes_merge;
        let ready = controls.idle() && !nothing && !blank;
        // Why it waits; a running turn is said above the changes.
        let why = if draft.committing {
            Some(strings::COMMITTING())
        } else if nothing {
            Some(strings::COMMIT_NOTHING())
        } else {
            blank.then_some(strings::COMMIT_BLANK())
        };
        let now = controls.clone();
        let button = action(strings::COMMIT(), move || now.commit())
            .named(strings::COMMIT_NAME().to_owned())
            .disabled(!ready);
        let mut line = rect().horizontal().spacing(ESPACIO_8).child(button).child(
            text(
                strings::accepted_files(self.accepted),
                LETRA_85,
                OSCURO.tinta,
            )
            .width(Size::auto()),
        );
        if let Some(why) = why {
            line = line.child(text(why.to_owned(), LETRA_75, OSCURO.texto_3).width(Size::auto()));
        }
        let failure = draft.failure.map(|output| {
            rect()
                .width(Size::fill())
                .height(Size::px(OUTPUT_HEIGHT))
                .a11y_alt(strings::COMMIT_OUTPUT())
                .child(scroll(rect().width(Size::fill()).child(text(
                    output,
                    LETRA_75,
                    OSCURO.tinta,
                ))))
        });
        rect()
            .width(Size::fill())
            .spacing(ESPACIO_4)
            .a11y_alt(strings::COMMIT_BOX())
            .child(
                rect()
                    .width(Size::fill())
                    // The field keeps its own text: a message the model sets needs a new one.
                    .key(format!("{} {}", controls.id, draft.revision))
                    .child(CommitMessage {
                        controls: controls.clone(),
                        ready,
                        committing: draft.committing,
                    }),
            )
            .child(line)
            .maybe_child(failure)
    }
}

/// The field of the commit box: Enter commits, Shift+Enter breaks the line, and its keys stay in it.
#[derive(PartialEq)]
struct CommitMessage {
    controls: Controls,
    ready: bool,
    committing: bool,
}

impl Component for CommitMessage {
    fn render(&self) -> impl IntoElement {
        let mut model = self.controls.model;
        let id = self.controls.id.clone();
        let value = use_state(|| model.peek().commit_box(&id).message);
        use_side_effect(move || {
            let typed = value.read().clone();
            if model.peek().commit_box(&id).message != typed {
                model.write().set_commit_message(&id, typed);
            }
        });
        let controls = self.controls.clone();
        field(strings::COMMIT_MESSAGE(), value, move |typed: String| {
            let (mut model, id) = (controls.model, controls.id.clone());
            model.write().set_commit_message(&id, typed);
            controls.commit();
        })
        .multiline(!self.ready, || {})
        .disabled(self.committing)
    }
}

/// Which file is selected: an uncommitted one, or one of a session commit (by its sha), by its path.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Pick {
    commit: Option<String>,
    path: PathBuf,
}

impl Pick {
    fn find<'a>(&self, changes: &'a Changes) -> Option<&'a FileChange> {
        let files = match &self.commit {
            None => &changes.uncommitted,
            Some(sha) => {
                let commits = &changes.commits.commits;
                &commits.iter().find(|commit| &commit.sha == sha)?.files
            }
        };
        files.iter().find(|file| file.path == self.path)
    }
}

/// What the buttons and keys of the tab act through; without it the changes are read-only.
#[derive(Clone, PartialEq)]
pub struct Controls {
    pub model: State<Model>,
    pub id: String,
    pub status: ChangesStatus,
    /// The checkout is the workspace's own, not a session's worktree: its rejects go to `workspace-rejected`.
    pub workspace: bool,
}

impl Controls {
    fn idle(&self) -> bool {
        !self.status.blocked && !self.status.busy && !self.status.removing && !self.status.untrusted
    }

    /// Runs `act` off the UI thread; the model refuses it while a turn runs or another action is on its way.
    fn run(&self, act: Act) {
        let (mut model, id) = (self.model, self.id.clone());
        let Some((worktree, session)) = model.write().begin_change(&id) else {
            return;
        };
        let (gate, workspace) = model.read().session_trust(&id);
        let is_workspace = self.workspace;
        // Of the window, not of the button: it ends and is taken in even if the tab is left meanwhile.
        spawn_in_window(async move {
            let kind = act.kind();
            // The gate is asked off the UI thread too: it hashes the trusted files.
            let result = blocking::unblock(move || {
                let trust = sessions::git_trust(&gate, &workspace, &worktree)?;
                let checkout = if is_workspace {
                    Checkout::Workspace
                } else {
                    Checkout::Session(&session)
                };
                act.run(&GitCli::default(), trust, &worktree, checkout)
            })
            .await;
            if let Some(mut model) = model.try_write() {
                model.finish_change(&id, kind, result);
            }
        });
    }

    /// Commits what is accepted with the message of the box, off the UI thread; the model refuses it as it does any
    /// other action.
    fn commit(&self) {
        let (mut model, id) = (self.model, self.id.clone());
        let Some((worktree, message)) = model.write().begin_commit(&id) else {
            return;
        };
        let (gate, workspace) = model.read().session_trust(&id);
        spawn_in_window(async move {
            let result = blocking::unblock(move || {
                let trust = match sessions::git_trust(&gate, &workspace, &worktree) {
                    Ok(trust) => trust,
                    Err(error) => return Err(error.to_string()),
                };
                match commit::commit(&GitCli::default(), trust, &worktree, &message) {
                    Ok(_) => Ok(()),
                    // The hook's own words, with nothing before them.
                    Err(CommitError::Refused { output }) => Err(output),
                    Err(error) => Err(error.to_string()),
                }
            })
            .await;
            if let Some(mut model) = model.try_write() {
                model.finish_commit(&id, result);
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Accept,
    TakeBack,
    Reject,
}

/// Each action with its word and its key.
fn verbs() -> [(Verb, &'static str, &'static str); 3] {
    [
        (Verb::Accept, strings::ACCEPT(), "a"),
        (Verb::TakeBack, strings::TAKE_BACK(), "u"),
        (Verb::Reject, strings::REJECT(), "r"),
    ]
}

/// A file, or one of its hunks by its place in it.
#[derive(Clone, PartialEq)]
struct Target {
    file: Rc<FileChange>,
    hunk: Option<usize>,
}

impl Target {
    fn hunk(&self) -> Option<&Hunk> {
        match (&self.file.body, self.hunk) {
            (Body::Text(hunks), Some(index)) => hunks.get(index),
            _ => None,
        }
    }

    /// Whether `verb` has something to do here. A file with no hunks to tell (binary, too large) offers all.
    fn offers(&self, verb: Verb) -> bool {
        let untracked = self.file.status == Status::Untracked;
        let wanted = if verb == Verb::TakeBack {
            HunkState::Accepted
        } else {
            HunkState::Pending
        };
        if self.file.status == Status::Conflicted {
            false
        } else if self.hunk.is_some() {
            !untracked && self.hunk().is_some_and(|hunk| hunk.state == wanted)
        } else if untracked {
            verb != Verb::TakeBack
        } else {
            match &self.file.body {
                Body::Text(hunks) if !hunks.is_empty() => {
                    hunks.iter().any(|hunk| hunk.state == wanted)
                }
                _ => true,
            }
        }
    }
}

enum Act {
    On(Verb, Box<FileChange>, Option<Hunk>),
    Undo,
}

impl Act {
    fn on(verb: Verb, target: &Target) -> Self {
        Self::On(
            verb,
            Box::new((*target.file).clone()),
            target.hunk().cloned(),
        )
    }

    fn kind(&self) -> ChangeKind {
        match self {
            Self::On(Verb::Reject, ..) => ChangeKind::Reject,
            Self::On(..) => ChangeKind::Other,
            Self::Undo => ChangeKind::Undo,
        }
    }

    fn run(
        &self,
        git: &GitCli,
        trust: TrustProof,
        worktree: &Path,
        checkout: Checkout<'_>,
    ) -> Result<(), ActionError> {
        match self {
            Self::On(Verb::Accept, file, None) => changes::accept_file(git, trust, worktree, file),
            Self::On(Verb::Accept, file, Some(hunk)) => {
                changes::accept_hunk(git, trust, worktree, file, hunk)
            }
            Self::On(Verb::TakeBack, file, None) => {
                changes::take_back_file(git, trust, worktree, file)
            }
            Self::On(Verb::TakeBack, file, Some(hunk)) => {
                changes::take_back_hunk(git, trust, worktree, file, hunk)
            }
            Self::On(Verb::Reject, file, None) => {
                changes::reject_file(git, trust, worktree, checkout, file).map(drop)
            }
            Self::On(Verb::Reject, file, Some(hunk)) => {
                changes::reject_hunk(git, trust, worktree, checkout, file, hunk).map(drop)
            }
            Self::Undo => changes::undo_last_reject(git, trust, worktree, checkout).map(drop),
        }
    }
}

/// The three buttons of a file or hunk; `hunk` is its name when they are of a hunk.
fn buttons(controls: &Controls, target: &Target, hunk: Option<&str>) -> Element {
    let path = target.file.path.to_string_lossy().into_owned();
    let mut row = rect().horizontal().spacing(ESPACIO_8);
    for (verb, word, _) in verbs() {
        let name = match hunk {
            Some(hunk) => strings::hunk_action_name(word, hunk, &path),
            None => strings::file_action_name(word, &path),
        };
        let (controls_now, target_now) = (controls.clone(), target.clone());
        let press = move || controls_now.run(Act::on(verb, &target_now));
        row = row.child(
            action(word, press)
                .named(name)
                .disabled(!controls.idle() || !target.offers(verb)),
        );
    }
    row.into_element()
}

/// A file or hunk that takes the focus: while it, or a button of it, has it, `a`, `u` and `r` act on its target.
#[derive(PartialEq)]
struct Focusable {
    name: String,
    keys: Option<(Controls, Target)>,
    /// The file a press selects.
    select: Option<(State<Option<Pick>>, Pick)>,
    chosen: bool,
    body: Element,
}

impl Component for Focusable {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let select = self.select.clone();
        let keys = self.keys.clone();
        let mut area = rect()
            .width(Size::fill())
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_alt(self.name.clone())
            .padding((ESPACIO_4, ESPACIO_8))
            .on_press(move |_| {
                a11y_id.request_focus();
                if let Some((mut selected, pick)) = select.clone() {
                    selected.set(Some(pick));
                }
            })
            .on_key_down(move |event: Event<KeyboardEventData>| {
                let (Some((controls, target)), Key::Character(typed)) = (&keys, &event.key) else {
                    return;
                };
                let found = verbs()
                    .into_iter()
                    .find(|(_, _, key)| typed.eq_ignore_ascii_case(key));
                if let Some((verb, ..)) = found
                    && event.modifiers.is_empty()
                {
                    event.stop_propagation();
                    if target.offers(verb) {
                        controls.run(Act::on(verb, target));
                    }
                }
            })
            .child(rect().width(Size::fill()).child(self.body.clone()));
        if self.select.is_some() {
            area = area.a11y_role(AccessibilityRole::Button);
        }
        if self.chosen {
            area = area.background(theme::color(OSCURO.superficie_2));
        }
        if focus() != Focus::Not {
            area = area.border(Border::new().fill(theme::color(OSCURO.tinta_2)).width(1.));
        }
        area
    }
}

/// A file read whole on "Show anyway": the file, `None` when it is no longer changed, or why it failed.
type Whole = Result<Option<FileChange>, String>;

/// What the tab shows of changes already read.
#[derive(PartialEq)]
pub struct ChangesView {
    pub worktree: PathBuf,
    pub changes: Rc<Changes>,
    pub controls: Option<Controls>,
}

impl Component for ChangesView {
    fn render(&self) -> impl IntoElement {
        let window = Platform::get().current_window();
        let wide = window.root_size.read().width >= SIDE_BY_SIDE_FROM;
        let selected = use_state(|| None::<Pick>);
        let open = use_state(HashSet::<String>::new);
        // Each with the changes it was read from: after a refresh it no longer counts.
        let whole = use_state(HashMap::<Pick, (Rc<Changes>, Whole)>::new);
        let loading = use_state(HashSet::<Pick>::new);
        let changes = &self.changes;

        let mut rows = vec![section(strings::UNCOMMITTED_CHANGES())];
        if changes.uncommitted.is_empty() {
            rows.push(
                text(
                    strings::NO_UNCOMMITTED().to_owned(),
                    LETRA_85,
                    OSCURO.texto_3,
                )
                .into_element(),
            );
        }
        // The file shown: the one picked while it is still changed, else the first.
        let uncommitted = |file: &FileChange| Pick {
            commit: None,
            path: file.path.clone(),
        };
        let picked = selected
            .read()
            .clone()
            .filter(|pick| pick.find(changes).is_some())
            .or_else(|| changes.uncommitted.first().map(uncommitted));
        for file in &changes.uncommitted {
            let keys = self.controls.clone().map(|controls| {
                let target = Target {
                    file: Rc::new(file.clone()),
                    hunk: None,
                };
                (controls, target)
            });
            rows.push(file_row(file, uncommitted(file), &picked, selected, keys));
        }
        let of_workspace = self.controls.as_ref().is_some_and(|c| c.workspace);
        if !of_workspace {
            rows.push(section(strings::SESSION_COMMITS()));
        }
        if let Some(fallback) = changes.commits.fallback.filter(|_| !of_workspace) {
            let gone = fallback == BaseFallback::Gone;
            rows.push(
                text(
                    strings::commits_from_merge_base(gone).to_owned(),
                    LETRA_75,
                    OSCURO.texto_3,
                )
                .into_element(),
            );
        }
        if changes.commits.commits.is_empty() && !of_workspace {
            rows.push(
                text(
                    strings::NO_SESSION_COMMITS().to_owned(),
                    LETRA_85,
                    OSCURO.texto_3,
                )
                .into_element(),
            );
        }
        for commit in &changes.commits.commits {
            let unfolded = open.read().contains(&commit.sha);
            rows.push(commit_row(&commit.sha, &commit.subject, unfolded, open));
            if unfolded {
                for file in &commit.files {
                    let pick = Pick {
                        commit: Some(commit.sha.clone()),
                        path: file.path.clone(),
                    };
                    rows.push(file_row(file, pick, &picked, selected, None));
                }
            }
        }

        let found = picked
            .as_ref()
            .and_then(|pick| Some((pick.clone(), pick.find(changes)?)));
        let lines = match found {
            None => vec![
                text(
                    strings::NO_FILE_SELECTED().to_owned(),
                    LETRA_85,
                    OSCURO.texto_3,
                )
                .into_element(),
            ],
            Some((pick, file)) => {
                // Session commits are read-only.
                let controls = self.controls.as_ref().filter(|_| pick.commit.is_none());
                // An untrusted checkout is read whole as it was listed: without its own filters (finding B2d).
                let trust = match &self.controls {
                    Some(controls) if controls.status.untrusted => Trust::Untrusted,
                    _ => Trust::Trusted,
                };
                let show = ShowAnyway {
                    worktree: self.worktree.clone(),
                    trust,
                    path: file.path.clone(),
                    pick: pick.clone(),
                    of: changes.clone(),
                    whole,
                    loading,
                };
                match whole.read().get(&pick) {
                    Some((of, read)) if Rc::ptr_eq(of, changes) => match read {
                        Ok(Some(read)) => file_diff(read, None, controls),
                        Ok(None) => vec![
                            text(
                                strings::NO_LONGER_CHANGED().to_owned(),
                                LETRA_85,
                                OSCURO.tinta,
                            )
                            .into_element(),
                        ],
                        Err(error) => {
                            // The button stays so the read can be tried again.
                            let mut lines = file_diff(file, Some(show), controls);
                            lines.push(
                                text(strings::changes_failed(error), LETRA_85, OSCURO.tinta)
                                    .into_element(),
                            );
                            lines
                        }
                    },
                    _ => file_diff(file, Some(show), controls),
                }
            }
        };

        let list = rect()
            .a11y_alt(strings::CHANGED_FILES())
            .background(theme::color(OSCURO.superficie))
            .child(scroll(
                rect().width(Size::fill()).spacing(ESPACIO_4).children(rows),
            ));
        let diff = rect()
            .a11y_alt(strings::DIFF())
            .background(theme::color(OSCURO.fondo))
            .child(scroll(
                rect()
                    .width(Size::fill())
                    .padding(ESPACIO_8)
                    .children(lines),
            ));
        let (root, list, diff) = if wide {
            (
                rect().horizontal().content(Content::Flex),
                list.width(Size::percent(35.)).height(Size::fill()),
                diff.width(Size::flex(1.)).height(Size::fill()),
            )
        } else {
            (
                rect().content(Content::Flex),
                list.width(Size::fill()).height(Size::percent(40.)),
                diff.width(Size::fill()).height(Size::flex(1.)),
            )
        };
        let body = root.expanded().spacing(ESPACIO_8).child(list).child(diff);
        // Above the changes: why nothing can be done, the Undo of the last reject and why an action failed.
        let controls = self.controls.as_ref();
        let blocked = controls.filter(|c| c.status.blocked).map(|c| {
            let why = if c.workspace {
                strings::CHANGES_BLOCKED_BY_JOB()
            } else {
                strings::CHANGES_BLOCKED()
            };
            text(why.to_owned(), LETRA_85, OSCURO.tinta_2)
        });
        let removing = controls.filter(|c| c.status.removing).map(|_| {
            rect()
                .width(Size::fill())
                .a11y_alt(strings::CHANGES_REMOVING())
                .child(text(
                    strings::CHANGES_REMOVING().to_owned(),
                    LETRA_85,
                    OSCURO.tinta_2,
                ))
        });
        let undo = controls.filter(|c| c.status.undo).map(|controls| {
            let now = controls.clone();
            action(strings::UNDO_REJECT(), move || now.run(Act::Undo)).disabled(!controls.idle())
        });
        let untrusted = controls.filter(|c| c.status.untrusted).map(|c| {
            let mut model = c.model;
            rect()
                .width(Size::fill())
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(ESPACIO_8)
                .child(
                    text(strings::TRUST_FIRST().to_owned(), LETRA_85, OSCURO.tinta_2)
                        .width(Size::auto()),
                )
                .child(action(strings::TRUST_REPO(), move || {
                    model.write().ask_git_trust()
                }))
        });
        let failed = controls
            .and_then(|c| c.status.error.as_deref())
            .map(|error| text(strings::change_failed(error), LETRA_85, OSCURO.tinta));
        rect()
            .expanded()
            .content(Content::Flex)
            .spacing(ESPACIO_4)
            .maybe_child(blocked)
            .maybe_child(removing)
            .maybe_child(untrusted)
            .maybe_child(undo)
            .maybe_child(failed)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(body),
            )
    }
}

/// The title of a section of the list.
fn section(title: &str) -> Element {
    rect()
        .width(Size::fill())
        .padding((ESPACIO_4, ESPACIO_8))
        .child(text(title.to_owned(), LETRA_75, OSCURO.tinta_2))
        .into_element()
}

/// The `+n -m` of a file: its line counts, or the size of a binary file.
fn counts(file: &FileChange) -> String {
    match &file.body {
        Body::Text(hunks) => {
            let count = |kind| {
                hunks
                    .iter()
                    .flat_map(|hunk| &hunk.lines)
                    .filter(|line| line.kind == kind)
                    .count() as u64
            };
            strings::change_counts(count(LineKind::Added), count(LineKind::Removed))
        }
        Body::Binary { kib } => strings::binary_change(*kib),
        Body::TooLarge { added, removed, .. } => strings::change_counts(*added, *removed),
    }
}

/// One file of the list: its status letter, its path and its counts; pressed, it is the one the diff shows.
fn file_row(
    file: &FileChange,
    pick: Pick,
    picked: &Option<Pick>,
    selected: State<Option<Pick>>,
    keys: Option<(Controls, Target)>,
) -> Element {
    let path = file.path.to_string_lossy().into_owned();
    let counts = counts(file);
    let chosen = picked.as_ref() == Some(&pick);
    let mut name = format!("{} {path}, {counts}", strings::change_word(file.status));
    if chosen {
        name.push_str(", selected");
    }
    let line = rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::Flex)
        .spacing(ESPACIO_8)
        .child(
            text(
                strings::change_letter(file.status).to_owned(),
                LETRA_85,
                OSCURO.tinta_2,
            )
            .width(Size::auto()),
        )
        .child(
            label()
                .text(path)
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .width(Size::flex(1.))
                .font_size(LETRA_85)
                .color(theme::color(OSCURO.tinta)),
        )
        .child(text(counts, LETRA_75, OSCURO.tinta_2).width(Size::auto()));
    rect()
        .width(Size::fill())
        .key(format!("{:?} {}", pick.commit, pick.path.display()))
        .child(Focusable {
            name,
            keys,
            select: Some((selected, pick)),
            chosen,
            body: line.into_element(),
        })
        .into_element()
}

/// A session commit, folded or not; pressed, it unfolds or folds its files.
fn commit_row(
    sha: &str,
    subject: &str,
    unfolded: bool,
    mut open: State<HashSet<String>>,
) -> Element {
    let line = strings::commit_row(sha, subject, unfolded);
    let key = sha.to_owned();
    rect()
        .width(Size::fill())
        .key(key.clone())
        .a11y_focusable(true)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(line.clone())
        .padding((ESPACIO_4, ESPACIO_8))
        .on_press(move |_| {
            let mut open = open.write();
            if !open.remove(&key) {
                open.insert(key.clone());
            }
        })
        .child(
            rect()
                .width(Size::fill())
                .child(text(line, LETRA_85, OSCURO.tinta)),
        )
        .into_element()
}

/// What "Show anyway" needs to read a file past the limits whole.
struct ShowAnyway {
    worktree: PathBuf,
    /// The trust the changes were listed with: an untrusted checkout runs none of its filters or textconv.
    trust: Trust,
    path: PathBuf,
    pick: Pick,
    /// The changes shown when it is asked for.
    of: Rc<Changes>,
    whole: State<HashMap<Pick, (Rc<Changes>, Whole)>>,
    /// The files being read whole: a press while its read runs starts no other.
    loading: State<HashSet<Pick>>,
}

impl ShowAnyway {
    fn button(self) -> Element {
        let ShowAnyway {
            worktree,
            trust,
            path,
            pick,
            of,
            mut whole,
            mut loading,
        } = self;
        let name = format!("{} {}", strings::SHOW_ANYWAY(), path.to_string_lossy());
        action(strings::SHOW_ANYWAY(), move || {
            if !loading.write().insert(pick.clone()) {
                return;
            }
            let (pick, of) = (pick.clone(), of.clone());
            let (worktree, sha, path) = (worktree.clone(), pick.commit.clone(), path.clone());
            spawn_in_window(async move {
                let read = blocking::unblock(move || {
                    let source = match &sha {
                        Some(sha) => Source::Commit(sha),
                        None => Source::Uncommitted,
                    };
                    changes::load_whole(&GitCli::default(), &worktree, source, &path, trust)
                        .map_err(|error| error.to_string())
                })
                .await;
                // The tab may be gone by now (another tab, another session): then the result is dropped.
                if let Some(mut loading) = loading.try_write() {
                    loading.remove(&pick);
                }
                if let Some(mut whole) = whole.try_write() {
                    whole.insert(pick, (of, read));
                }
            });
        })
        .named(name)
        .into_element()
    }
}

/// The diff of one file: its path, its mode and symlink lines, then its hunks or the one line that stands for them.
fn file_diff(
    file: &FileChange,
    show: Option<ShowAnyway>,
    controls: Option<&Controls>,
) -> Vec<Element> {
    let mut lines = vec![
        text(
            file.path.to_string_lossy().into_owned(),
            LETRA_85,
            OSCURO.tinta,
        )
        .into_element(),
    ];
    let shared = controls.map(|controls| (controls, Rc::new(file.clone())));
    if let Some((controls, file)) = &shared {
        let target = Target {
            file: file.clone(),
            hunk: None,
        };
        lines.push(buttons(controls, &target, None));
    }
    if let Some(old) = &file.old_path {
        lines.push(
            text(
                strings::renamed_from(&old.to_string_lossy()),
                LETRA_75,
                OSCURO.tinta_2,
            )
            .into_element(),
        );
    }
    if let Some(mode) = file.mode {
        lines.push(
            text(
                strings::mode_change(mode.old, mode.new),
                LETRA_85,
                OSCURO.tinta_2,
            )
            .into_element(),
        );
    }
    if let Some(link) = &file.symlink {
        let line = strings::symlink_change(link.old_target.as_deref(), link.new_target.as_deref());
        lines.push(text(line, LETRA_85, OSCURO.tinta_2).into_element());
    }
    if file.status == Status::Conflicted {
        lines.push(text(strings::CONFLICTED().to_owned(), LETRA_85, OSCURO.tinta).into_element());
    }
    match &file.body {
        Body::Text(hunks) if hunks.is_empty() => {
            let said =
                file.mode.is_some() || file.symlink.is_some() || file.status == Status::Conflicted;
            if !said {
                lines.push(
                    text(
                        strings::NO_TEXT_CHANGE().to_owned(),
                        LETRA_85,
                        OSCURO.texto_3,
                    )
                    .into_element(),
                );
            }
        }
        Body::Text(hunks) => {
            for (index, hunk) in hunks.iter().enumerate() {
                let mut part = Vec::new();
                let mut header = rect()
                    .width(Size::fill())
                    .horizontal()
                    .spacing(ESPACIO_12)
                    .padding((ESPACIO_8, 0., 0., 0.))
                    .child(
                        label()
                            .text(hunk.header.clone())
                            .font_size(LETRA_85)
                            .color(theme::color(OSCURO.tinta_2)),
                    );
                if hunk.state == HunkState::Accepted {
                    header = header.child(
                        label()
                            .text(strings::HUNK_ACCEPTED())
                            .font_size(LETRA_85)
                            .color(theme::color(OSCURO.tinta)),
                    );
                }
                part.push(header.into_element());
                // An untracked file is accepted or rejected whole.
                let keys = shared
                    .as_ref()
                    .filter(|_| file.status != Status::Untracked)
                    .map(|(controls, file)| {
                        let target = Target {
                            file: file.clone(),
                            hunk: Some(index),
                        };
                        ((*controls).clone(), target)
                    });
                let name = strings::hunk_name(hunk.state == HunkState::Accepted, &hunk.header);
                if let Some((controls, target)) = &keys {
                    part.push(buttons(controls, target, Some(&name)));
                }
                for line in &hunk.lines {
                    let (shown, ink) = match line.kind {
                        LineKind::Added => (format!("+{}", line.text), OSCURO.estado.hecho),
                        LineKind::Removed => (format!("-{}", line.text), OSCURO.peligro),
                        LineKind::Context => (format!(" {}", line.text), OSCURO.tinta),
                        LineKind::NoNewline => (strings::NO_NEWLINE().to_owned(), OSCURO.texto_3),
                    };
                    part.push(text(shown, LETRA_85, ink).into_element());
                }
                let focusable = Focusable {
                    name: name.clone(),
                    keys,
                    select: None,
                    chosen: false,
                    body: rect().width(Size::fill()).children(part).into_element(),
                };
                lines.push(
                    rect()
                        .width(Size::fill())
                        .key(format!("{index} {name}"))
                        .child(focusable)
                        .into_element(),
                );
            }
        }
        Body::Binary { kib } => {
            lines.push(text(strings::binary_change(*kib), LETRA_85, OSCURO.tinta_2).into_element());
        }
        Body::TooLarge {
            added,
            removed,
            bytes,
            lines: count,
        } => {
            let line = strings::too_large(*added, *removed, *count, *bytes);
            lines.push(text(line, LETRA_85, OSCURO.tinta_2).into_element());
            if let Some(show) = show {
                lines.push(show.button());
            }
        }
    }
    lines
}

/// The workspace's Changes view (T11 done-when 11, 13): what the checkout holds uncommitted, with the actions and
/// the commit box of a session's tab. Where the file view is; read off the UI thread as the session's tab is. In an
/// untrusted workspace it reads with `Trust::Untrusted` and acts on nothing.
#[derive(PartialEq)]
pub struct WorkspaceChanges {
    pub root: PathBuf,
}

impl Component for WorkspaceChanges {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let id = Model::workspace_key(&self.root);
        let status = model.read().changes_status(&id);
        let mut loaded = use_state(|| None::<Result<(Rc<Changes>, usize, bool), String>>);
        let seen = use_hook(|| Rc::new(Cell::new(None::<(u64, bool)>)));
        let latest = use_hook(|| Rc::new(Cell::new(0_u64)));
        let stale = seen
            .replace(Some((status.epoch, status.untrusted)))
            .is_none_or(|(epoch, untrusted)| {
                epoch != status.epoch || untrusted != status.untrusted
            });
        if stale {
            let mine = latest.get() + 1;
            latest.set(mine);
            let latest = latest.clone();
            let root = self.root.clone();
            let untrusted = status.untrusted;
            let id = id.clone();
            spawn(async move {
                let read = blocking::unblock(move || {
                    let git = GitCli::default();
                    let trust = if untrusted {
                        Trust::Untrusted
                    } else {
                        Trust::Trusted
                    };
                    let uncommitted = changes::uncommitted(&git, &root, trust)
                        .map_err(|error| error.to_string())?;
                    let (accepted, merge) = if untrusted {
                        (0, false)
                    } else {
                        (
                            commit::accepted_files(&git, &root)
                                .map_err(|error| error.to_string())?,
                            commit::concludes_merge(&git, &root)
                                .map_err(|error| error.to_string())?,
                        )
                    };
                    let prefill = commit::prefilled_message(&root);
                    Ok::<_, String>((uncommitted, accepted, merge, prefill))
                })
                .await;
                if latest.get() == mine
                    && let Some(mut slot) = loaded.try_write()
                {
                    *slot = Some(read.map(|(uncommitted, accepted, merge, prefill)| {
                        if let Some(mut model) = model.try_write() {
                            model.offer_commit_message(&id, prefill);
                        }
                        let changes = Changes {
                            uncommitted,
                            commits: changes::SessionCommits {
                                from: String::new(),
                                fallback: None,
                                commits: Vec::new(),
                            },
                        };
                        (Rc::new(changes), accepted, merge)
                    }));
                }
            });
        }
        let controls = || Controls {
            model,
            id: id.clone(),
            status: status.clone(),
            workspace: true,
        };
        let mut accepted = None;
        let body = match &*loaded.read() {
            None => text(
                strings::CHANGES_LOADING().to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Err(error)) => {
                text(strings::changes_failed(error), LETRA_85, OSCURO.tinta).into_element()
            }
            Some(Ok((changes, count, merge))) => {
                accepted = Some((*count, *merge));
                ChangesView {
                    worktree: self.root.clone(),
                    changes: changes.clone(),
                    controls: Some(controls()),
                }
                .into_element()
            }
        };
        let bar = accepted
            .filter(|_| !status.untrusted)
            .map(|(accepted, concludes_merge)| CommitBar {
                controls: controls(),
                accepted,
                concludes_merge,
            });
        let back = action(strings::CLOSE_CHANGES(), move || {
            model.write().close_changes_view()
        });
        rect()
            .expanded()
            .padding(ESPACIO_8)
            .a11y_alt(strings::WORKSPACE_CHANGES())
            .content(Content::Flex)
            .spacing(ESPACIO_4)
            .child(rect().horizontal().child(back))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .child(body),
            )
            .maybe_child(bar)
    }
}
