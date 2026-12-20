//! The welcome screen (Q-83, Q-90, Q-92, Q-98): the recent repositories, those of each repos folder, and the ways to
//! open another. It is the only screen over the grid.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use freya::prelude::*;
use gvade_core::repos::RepoEntry;
use gvade_core::time::relative_time;
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_8, ESPACIO_12, ESPACIO_24, FUENTE_TITULOS, LETRA_90, LETRA_100, LETRA_150,
    LETRA_225, OBJETIVO_TACTIL, OSCURO, Rgba, VENTANA_MINIMA_ANCHO,
};
use gvade_core::welcome::{FolderSection, RecentItem};

use super::dialog::FolderPicker;
use super::widgets::{action, field, ringed, scroll};
use crate::model::{FolderReport, Model};
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct Welcome;

impl Component for Welcome {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let picker = use_consume::<FolderPicker>();
        let filter = use_state(String::new);
        let path = use_state(String::new);

        let read = model.read();
        let all = read.welcome();
        let wanted = filter.read().clone();
        let shown = all.filtered(&wanted);
        let filtering = !wanted.is_empty();
        let now = SystemTime::now();

        let mut page = rect()
            .width(Size::fill())
            .max_width(Size::px(VENTANA_MINIMA_ANCHO))
            .padding(ESPACIO_24)
            .spacing(ESPACIO_12)
            .child(titles(
                label()
                    .text(gvade_core::banner())
                    .font_size(LETRA_225)
                    .color(theme::color(OSCURO.tinta)),
            ));

        for (index, notice) in read.notices().iter().enumerate() {
            page = page.child(
                row()
                    .background(theme::color(OSCURO.superficie_2))
                    .padding(ESPACIO_8)
                    .child(line_wrapped(notice.clone()))
                    .child(action(strings::DISMISS(), move || {
                        model.write().dismiss_notice(index)
                    })),
            );
        }

        let open_picker = picker.clone();
        page = page
            .child(
                row()
                    .child(action(strings::OPEN_FOLDER(), move || {
                        open_folder(model, &open_picker)
                    }))
                    .child(rect().width(Size::flex(1.)).child(field(
                        strings::PATH_FIELD(),
                        path,
                        move |text| open_typed(model, &text),
                    )))
                    .child(action(strings::OPEN(), move || {
                        let text = path.peek().clone();
                        open_typed(model, &text)
                    })),
            )
            .child(field(strings::FILTER_FIELD(), filter, move |text| {
                let found = model
                    .peek()
                    .welcome()
                    .filtered(&text)
                    .single_match()
                    .map(Path::to_path_buf);
                if let Some(found) = found {
                    open_known(model, &found);
                }
            }))
            .child(row().child(title(strings::RECENT().to_string())));

        for item in &shown.recent {
            page = page.child(recent_entry(model, item));
        }
        if shown.recent.is_empty() {
            page = page.child(quiet(if filtering && !all.recent.is_empty() {
                strings::NO_MATCH()
            } else {
                strings::NO_RECENT()
            }));
        }

        for section in &shown.folders {
            page = folder_section(page, model, &picker, &read, section, filtering, now);
        }
        if all.folders.is_empty() {
            let picker = picker.clone();
            page = page.child(row().child(action(strings::ADD_REPOS_FOLDER(), move || {
                add_folder(model, &picker)
            })));
        }

        rect().expanded().background(theme::grid()).child(scroll(
            rect()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .child(page),
        ))
    }
}

/// Asks for a folder and opens it ("Open folder" and Ctrl+O).
pub(super) fn open_folder(model: State<Model>, picker: &FolderPicker) {
    ask(picker, move |folder| open(model, &folder));
}

/// Asks for a folder and gives it to `then`, without holding the interface; nothing while a dialog is open.
fn ask(picker: &FolderPicker, then: impl FnOnce(PathBuf) + 'static) {
    let Some(picking) = picker.pick() else { return };
    spawn_in_window(async move {
        if let Some(folder) = picking.await {
            then(folder);
        }
    });
}

fn add_folder(mut model: State<Model>, picker: &FolderPicker) {
    ask(picker, move |folder| model.write().add_repos_folder(folder));
}

fn open(mut model: State<Model>, path: &Path) {
    let result = model.write().open_or_add_folder(path);
    if let Err(message) = result {
        model.write().notify(message);
    }
}

fn open_typed(model: State<Model>, text: &str) {
    let text = text.trim();
    if !text.is_empty() {
        open(model, Path::new(text));
    }
}

fn open_known(mut model: State<Model>, root: &Path) {
    let result = model.write().open_known(root);
    if let Err(message) = result {
        model.write().notify(message);
    }
}

fn row() -> Rect {
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(ESPACIO_8)
}

fn title(text: String) -> Rect {
    let text = line(text, Size::fill(), LETRA_150, OSCURO.tinta);
    rect().width(Size::flex(1.)).child(titles(text))
}

/// `label` in the typeface of the headings.
fn titles(label: Label) -> Label {
    FUENTE_TITULOS
        .iter()
        .fold(label, |label, family| label.font_family(*family))
}

/// A secondary text that wraps.
fn quiet(text: impl Into<String>) -> Label {
    label()
        .text(text.into())
        .width(Size::fill())
        .font_size(LETRA_90)
        .color(theme::color(OSCURO.tinta_2))
}

/// The text of a notice, wrapping in what its button leaves.
fn line_wrapped(text: String) -> Label {
    label()
        .text(text)
        .width(Size::flex(1.))
        .font_size(LETRA_100)
        .color(theme::color(OSCURO.tinta))
}

/// One line of text, cut with an ellipsis.
fn line(text: String, width: Size, size: f32, ink: Rgba) -> Label {
    label()
        .text(text)
        .width(width)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .font_size(size)
        .color(theme::color(ink))
}

/// A short secondary text that keeps its own width.
fn mark(text: impl Into<String>, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .max_lines(1)
        .font_size(LETRA_90)
        .color(theme::color(ink))
}

/// The body of the entry named `name`.
fn body(name: &str) -> Rect {
    rect()
        .width(Size::flex(1.))
        .min_height(Size::px(OBJETIVO_TACTIL))
        .padding((ESPACIO_8, ESPACIO_12))
        .spacing(ESPACIO_1)
        .a11y_alt(name.to_string())
}

/// The body of an entry that opens the repository at `root`.
#[derive(PartialEq)]
struct Pressable {
    name: String,
    root: PathBuf,
    lines: [Element; 2],
}

impl Component for Pressable {
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        self.root.hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let root = self.root.clone();
        ringed(
            body(&self.name)
                .children(self.lines.clone())
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .on_press(move |_| open_known(model, &root)),
            focus() == Focus::Keyboard,
        )
    }
}

fn pressable(name: &str, root: PathBuf, lines: [Element; 2]) -> Element {
    Pressable {
        name: name.to_string(),
        root,
        lines,
    }
    .into()
}

fn entry(body: impl Into<Element>) -> Rect {
    row()
        .background(theme::color(OSCURO.superficie))
        .child(body.into())
}

fn recent_entry(mut model: State<Model>, item: &RecentItem) -> Rect {
    let path = item.entry.path.clone();
    let (ink, second) = if item.missing {
        (OSCURO.texto_3, OSCURO.texto_3)
    } else {
        (OSCURO.tinta, OSCURO.tinta_2)
    };
    let name = &item.entry.name;
    let mut heading = row().child(line(name.clone(), Size::flex(1.), LETRA_100, ink));
    if item.entry.uses_workflow {
        heading = heading.child(mark(strings::WORKFLOW(), OSCURO.acento_texto));
    }
    if item.missing {
        heading = heading.child(mark(strings::MISSING(), ink));
    }
    let root = (!item.missing).then(|| path.clone());
    let location = line(path.display().to_string(), Size::fill(), LETRA_90, second);
    let lines: [Element; 2] = [heading.into(), location.into()];
    let shown = match root {
        Some(root) => entry(pressable(name, root, lines)),
        None => entry(body(name).children(lines)),
    };
    if item.missing {
        shown.child(action(strings::REMOVE(), move || {
            model.write().remove_recent(&path)
        }))
    } else {
        shown
    }
}

fn repo_entry(repo: &RepoEntry, now: SystemTime) -> Rect {
    let age = repo.last_commit.map_or_else(
        || strings::NO_COMMITS().to_string(),
        |then| strings::ago(relative_time(then, now)),
    );
    let head = strings::head(&repo.head);
    let name = line(repo.name.clone(), Size::fill(), LETRA_100, OSCURO.tinta);
    let latest = row()
        .child(line(head, Size::flex(1.), LETRA_90, OSCURO.tinta_2))
        .child(mark(age, OSCURO.tinta_2));
    let lines = [name.into(), latest.into()];
    entry(pressable(&repo.name, repo.path.clone(), lines))
}

fn folder_section(
    mut page: Rect,
    mut model: State<Model>,
    picker: &FolderPicker,
    read: &Model,
    section: &FolderSection,
    filtering: bool,
    now: SystemTime,
) -> Rect {
    let folder = section.folder.to_path_buf();
    let picker = picker.clone();
    let removed = folder.clone();
    page = page.child(
        row()
            .child(title(strings::repos_in(&folder)))
            .child(action(strings::ADD_REPOS_FOLDER(), move || {
                add_folder(model, &picker)
            }))
            .child(action(strings::REMOVE_REPOS_FOLDER(), move || {
                model.write().remove_repos_folder(&removed)
            })),
    );
    for repo in &section.repos {
        page = page.child(repo_entry(repo, now));
    }
    match read.folder_report(&folder) {
        FolderReport::Reading => page.child(quiet(strings::READING())),
        FolderReport::Failed(reason) => {
            page.child(quiet(strings::folder_unreadable(&folder, reason)))
        }
        FolderReport::Read { broken } => {
            if section.repos.is_empty() && broken.is_empty() {
                page = page.child(quiet(if filtering {
                    strings::NO_MATCH()
                } else {
                    strings::NO_REPOS()
                }));
            }
            for repo in broken {
                page = page.child(quiet(strings::broken_repo(repo)));
            }
            page
        }
    }
}
