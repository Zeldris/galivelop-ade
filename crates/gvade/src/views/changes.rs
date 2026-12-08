//! The Changes tab of the session pane (T9 done-when 10-11), read-only: the file list (status letter, path,
//! `+n -m`) and the unified diff of the selected file, side by side from [`SIDE_BY_SIDE_FROM`] window pixels and
//! stacked below; the session commits sit under the uncommitted changes, folded per commit. Added lines are the done
//! green with `+`, removed lines `peligro` magenta with `-`, hunk headers `tinta-2`, and an accepted hunk carries a
//! glyph and a word. [`ChangesTab`] reads the changes when it opens; [`ChangesView`] draws what was read.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use freya::prelude::*;
use gvade_core::changes::{
    self, BaseFallback, Body, Changes, FileChange, HunkState, LineKind, Source, Status,
};
use gvade_core::git::GitCli;
use gvade_core::tokens::{ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, OSCURO, Rgba};

use super::widgets::{action, scroll};
use crate::{strings, theme};

/// From this window width the file list and the diff sit side by side; below it the diff goes under the list.
pub const SIDE_BY_SIDE_FROM: f32 = 1200.;

fn text(content: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(content)
        .width(Size::fill())
        .font_size(size)
        .color(theme::color(ink))
}

/// The tab of a session whose worktree is `worktree`: it reads the changes off the UI thread when it opens.
#[derive(PartialEq)]
pub struct ChangesTab {
    pub worktree: PathBuf,
    pub base_commit: String,
    pub base_branch: Option<String>,
}

impl Component for ChangesTab {
    fn render(&self) -> impl IntoElement {
        let mut loaded = use_state(|| None::<Result<Rc<Changes>, String>>);
        let worktree = self.worktree.clone();
        let base = self.base_commit.clone();
        let branch = self.base_branch.clone();
        // Scoped to this tab: leaving it (another tab, another session) cancels the read, and a read that ends after
        // the tab is gone writes nothing.
        use_hook(move || {
            spawn(async move {
                let read = blocking::unblock(move || {
                    changes::read(&GitCli::default(), &worktree, &base, branch.as_deref())
                        .map_err(|error| error.to_string())
                })
                .await;
                if let Some(mut slot) = loaded.try_write() {
                    *slot = Some(read.map(Rc::new));
                }
            });
        });
        let body = match &*loaded.read() {
            None => text(
                strings::CHANGES_LOADING.to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Err(error)) => {
                text(strings::changes_failed(error), LETRA_85, OSCURO.tinta).into_element()
            }
            Some(Ok(changes)) => ChangesView {
                worktree: self.worktree.clone(),
                changes: changes.clone(),
            }
            .into_element(),
        };
        rect()
            .expanded()
            .padding(ESPACIO_8)
            .a11y_alt(strings::CHANGES_TAB)
            .child(body)
    }
}

/// Which file is selected: an uncommitted one, or one of a session commit.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pick {
    Uncommitted(usize),
    Commit(usize, usize),
}

/// A file read whole on "Show anyway": the file, `None` when it is no longer changed, or why it failed.
type Whole = Result<Option<FileChange>, String>;

/// What the tab shows of changes already read.
#[derive(PartialEq)]
pub struct ChangesView {
    pub worktree: PathBuf,
    pub changes: Rc<Changes>,
}

impl Component for ChangesView {
    fn render(&self) -> impl IntoElement {
        let window = Platform::get().current_window();
        let wide = window.root_size.read().width >= SIDE_BY_SIDE_FROM;
        let first = (!self.changes.uncommitted.is_empty()).then_some(Pick::Uncommitted(0));
        let selected = use_state(|| first);
        let open = use_state(HashSet::<usize>::new);
        let whole = use_state(HashMap::<Pick, Whole>::new);
        let loading = use_state(HashSet::<Pick>::new);
        let changes = &self.changes;

        let mut rows = vec![section(strings::UNCOMMITTED_CHANGES)];
        if changes.uncommitted.is_empty() {
            rows.push(
                text(strings::NO_UNCOMMITTED.to_owned(), LETRA_85, OSCURO.texto_3).into_element(),
            );
        }
        for (index, file) in changes.uncommitted.iter().enumerate() {
            rows.push(file_row(file, Pick::Uncommitted(index), selected));
        }
        rows.push(section(strings::SESSION_COMMITS));
        if let Some(fallback) = changes.commits.fallback {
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
        if changes.commits.commits.is_empty() {
            rows.push(
                text(
                    strings::NO_SESSION_COMMITS.to_owned(),
                    LETRA_85,
                    OSCURO.texto_3,
                )
                .into_element(),
            );
        }
        for (c, commit) in changes.commits.commits.iter().enumerate() {
            let unfolded = open.read().contains(&c);
            rows.push(commit_row(c, &commit.sha, &commit.subject, unfolded, open));
            if unfolded {
                for (f, file) in commit.files.iter().enumerate() {
                    rows.push(file_row(file, Pick::Commit(c, f), selected));
                }
            }
        }

        let picked = *selected.read();
        let lines = match picked {
            None => vec![
                text(
                    strings::NO_FILE_SELECTED.to_owned(),
                    LETRA_85,
                    OSCURO.texto_3,
                )
                .into_element(),
            ],
            Some(pick) => {
                let (file, sha) = match pick {
                    Pick::Uncommitted(index) => (&changes.uncommitted[index], None),
                    Pick::Commit(c, f) => {
                        let commit = &changes.commits.commits[c];
                        (&commit.files[f], Some(commit.sha.clone()))
                    }
                };
                let show = ShowAnyway {
                    worktree: self.worktree.clone(),
                    sha,
                    path: file.path.clone(),
                    pick,
                    whole,
                    loading,
                };
                match whole.read().get(&pick) {
                    Some(Ok(Some(read))) => file_diff(read, None),
                    Some(Ok(None)) => vec![
                        text(
                            strings::NO_LONGER_CHANGED.to_owned(),
                            LETRA_85,
                            OSCURO.tinta,
                        )
                        .into_element(),
                    ],
                    Some(Err(error)) => {
                        // The button stays so the read can be tried again.
                        let mut lines = file_diff(file, Some(show));
                        lines.push(
                            text(strings::changes_failed(error), LETRA_85, OSCURO.tinta)
                                .into_element(),
                        );
                        lines
                    }
                    None => file_diff(file, Some(show)),
                }
            }
        };

        let list = rect()
            .a11y_alt(strings::CHANGED_FILES)
            .background(theme::color(OSCURO.superficie))
            .child(scroll(
                rect().width(Size::fill()).spacing(ESPACIO_4).children(rows),
            ));
        let diff = rect()
            .a11y_alt(strings::DIFF)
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
        root.expanded().spacing(ESPACIO_8).child(list).child(diff)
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
fn file_row(file: &FileChange, pick: Pick, mut selected: State<Option<Pick>>) -> Element {
    let path = file.path.to_string_lossy().into_owned();
    let counts = counts(file);
    let chosen = *selected.read() == Some(pick);
    let mut name = format!("{} {path}, {counts}", strings::change_word(file.status));
    if chosen {
        name.push_str(", selected");
    }
    let row = rect()
        .width(Size::fill())
        .a11y_focusable(true)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(name)
        .padding((ESPACIO_4, ESPACIO_8))
        .on_press(move |_| selected.set(Some(pick)))
        .child(
            rect()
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
                .child(text(counts, LETRA_75, OSCURO.tinta_2).width(Size::auto())),
        );
    if chosen {
        row.background(theme::color(OSCURO.superficie_2))
            .into_element()
    } else {
        row.into_element()
    }
}

/// A session commit, folded or not; pressed, it unfolds or folds its files.
fn commit_row(
    index: usize,
    sha: &str,
    subject: &str,
    unfolded: bool,
    mut open: State<HashSet<usize>>,
) -> Element {
    let line = strings::commit_row(sha, subject, unfolded);
    rect()
        .width(Size::fill())
        .a11y_focusable(true)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(line.clone())
        .padding((ESPACIO_4, ESPACIO_8))
        .on_press(move |_| {
            let mut open = open.write();
            if !open.remove(&index) {
                open.insert(index);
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
    /// The commit the file belongs to, `None` for the uncommitted changes.
    sha: Option<String>,
    path: PathBuf,
    pick: Pick,
    whole: State<HashMap<Pick, Whole>>,
    /// The files being read whole: a press while its read runs starts no other.
    loading: State<HashSet<Pick>>,
}

impl ShowAnyway {
    fn button(self) -> Element {
        let ShowAnyway {
            worktree,
            sha,
            path,
            pick,
            mut whole,
            mut loading,
        } = self;
        let name = format!("{} {}", strings::SHOW_ANYWAY, path.to_string_lossy());
        action(strings::SHOW_ANYWAY, move || {
            if !loading.write().insert(pick) {
                return;
            }
            let (worktree, sha, path) = (worktree.clone(), sha.clone(), path.clone());
            spawn_in_window(async move {
                let read = blocking::unblock(move || {
                    let source = match &sha {
                        Some(sha) => Source::Commit(sha),
                        None => Source::Uncommitted,
                    };
                    changes::load_whole(&GitCli::default(), &worktree, source, &path)
                        .map_err(|error| error.to_string())
                })
                .await;
                // The tab may be gone by now (another tab, another session): then the result is dropped.
                if let Some(mut loading) = loading.try_write() {
                    loading.remove(&pick);
                }
                if let Some(mut whole) = whole.try_write() {
                    whole.insert(pick, read);
                }
            });
        })
        .named(name)
        .into_element()
    }
}

/// The diff of one file: its path, its mode and symlink lines, then its hunks or the one line that stands for them.
fn file_diff(file: &FileChange, show: Option<ShowAnyway>) -> Vec<Element> {
    let mut lines = vec![
        text(
            file.path.to_string_lossy().into_owned(),
            LETRA_85,
            OSCURO.tinta,
        )
        .into_element(),
    ];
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
        lines.push(text(strings::CONFLICTED.to_owned(), LETRA_85, OSCURO.tinta).into_element());
    }
    match &file.body {
        Body::Text(hunks) if hunks.is_empty() => {
            let said =
                file.mode.is_some() || file.symlink.is_some() || file.status == Status::Conflicted;
            if !said {
                lines.push(
                    text(strings::NO_TEXT_CHANGE.to_owned(), LETRA_85, OSCURO.texto_3)
                        .into_element(),
                );
            }
        }
        Body::Text(hunks) => {
            for hunk in hunks {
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
                            .text(strings::HUNK_ACCEPTED)
                            .font_size(LETRA_85)
                            .color(theme::color(OSCURO.tinta)),
                    );
                }
                lines.push(header.into_element());
                for line in &hunk.lines {
                    let (shown, ink) = match line.kind {
                        LineKind::Added => (format!("+{}", line.text), OSCURO.estado.hecho),
                        LineKind::Removed => (format!("-{}", line.text), OSCURO.peligro),
                        LineKind::Context => (format!(" {}", line.text), OSCURO.tinta),
                        LineKind::NoNewline => (strings::NO_NEWLINE.to_owned(), OSCURO.texto_3),
                    };
                    lines.push(text(shown, LETRA_85, ink).into_element());
                }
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
