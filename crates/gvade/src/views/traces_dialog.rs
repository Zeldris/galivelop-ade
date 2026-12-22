//! The trace view (T19): the traced tasks of the workspace and, for the chosen one, what its rounds did.

use std::time::{SystemTime, UNIX_EPOCH};

use freya::prelude::*;
use gvade_core::time::relative_time;
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OBJETIVO_TACTIL, OSCURO,
    Rgba,
};
use gvade_core::traces::{Event as TraceEvent, Kind, Task, Trace};

use super::widgets::{action, ringed, scrollbar};
use crate::model::{Model, OpenTrace, TracesView};
use crate::{strings, theme};

/// The most characters of one text shown.
const MAX_CHARS: usize = 1500;
/// The most lines of one text shown.
const MAX_LINES: usize = 20;
/// The most events of one trace shown: the last ones.
const MAX_EVENTS: usize = 100;

/// The start of `text` within [`MAX_CHARS`] and [`MAX_LINES`], and whether something was left out.
fn cut(text: &str) -> (&str, bool) {
    let mut lines = 1;
    for (count, (at, char)) in text.char_indices().enumerate() {
        if count == MAX_CHARS || (char == '\n' && lines == MAX_LINES) {
            return (&text[..at], true);
        }
        lines += usize::from(char == '\n');
    }
    (text, false)
}

fn words(text: impl Into<String>, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(LETRA_90)
        .color(theme::color(ink))
}

/// `text` as far as it is shown, saying when it is cut.
fn bounded(body: Rect, text: &str, ink: Rgba) -> Rect {
    let (shown, was_cut) = cut(text);
    body.child(words(shown, ink))
        .maybe_child(was_cut.then(|| words(strings::TRACES_CUT(), OSCURO.texto_3)))
}

fn column() -> Rect {
    rect().width(Size::fill()).spacing(ESPACIO_4)
}

/// One event: what it is, then the texts it carries.
fn event(event: &TraceEvent) -> Rect {
    let (title, texts): (String, Vec<&str>) = match &event.kind {
        Kind::Message { text } => (
            strings::TRACES_MESSAGE().to_owned(),
            text.iter().map(String::as_str).collect(),
        ),
        Kind::Action {
            denied,
            reason,
            kind,
            ..
        } => {
            let title = strings::traces_action(event.kind.action_summary().as_deref());
            let title = if *denied == Some(true) {
                strings::traces_denied(&title, kind.as_deref())
            } else {
                title
            };
            (title, reason.iter().map(String::as_str).collect())
        }
        Kind::PermissionRequest { kind, path } => (
            strings::traces_permission_asked(kind.as_deref(), path.as_deref()),
            Vec::new(),
        ),
        Kind::PermissionResponse {
            kind,
            path,
            allowed,
        } => (
            strings::traces_permission_answered(*allowed, kind.as_deref(), path.as_deref()),
            Vec::new(),
        ),
        Kind::Diff { diff, paths } => {
            let paths = paths.as_deref().unwrap_or_default();
            let diff = diff.as_deref().filter(|diff| !diff.is_empty());
            let title = if paths.is_empty() && diff.is_none() {
                strings::TRACES_NO_CHANGES().to_owned()
            } else {
                strings::traces_changes(paths)
            };
            (title, diff.into_iter().collect())
        }
        Kind::Check {
            exit_code,
            output,
            reason,
        } => (
            strings::traces_check(*exit_code),
            reason.iter().chain(output).map(String::as_str).collect(),
        ),
        Kind::End {
            passed,
            rounds,
            reason,
        } => (
            strings::traces_end(*passed, *rounds),
            reason.iter().map(String::as_str).collect(),
        ),
        Kind::Error { text } => (
            strings::TRACES_ERROR().to_owned(),
            text.iter().map(String::as_str).collect(),
        ),
        Kind::Unknown { name } => (strings::traces_unknown(name), Vec::new()),
    };
    texts
        .into_iter()
        .fold(bounded(column(), &title, OSCURO.tinta), |body, text| {
            bounded(body, text, OSCURO.tinta_2)
        })
}

/// The last [`MAX_EVENTS`] events, under the heading of their round.
fn rounds(trace: &Trace) -> Rect {
    let total: usize = trace.rounds.iter().map(|round| round.events.len()).sum();
    let mut hidden = total.saturating_sub(MAX_EVENTS);
    let mut body = rect()
        .width(Size::fill())
        .spacing(ESPACIO_12)
        .maybe_child((hidden > 0).then(|| words(strings::traces_earlier(hidden), OSCURO.tinta_2)));
    for round in &trace.rounds {
        let skip = hidden.min(round.events.len());
        hidden -= skip;
        if skip == round.events.len() {
            continue;
        }
        let heading = words(strings::traces_round(round.turn), OSCURO.tinta).font_size(LETRA_100);
        body = body.child(
            round.events[skip..]
                .iter()
                .fold(column().spacing(ESPACIO_8).child(heading), |list, one| {
                    list.child(event(one))
                }),
        );
    }
    body
}

/// How the trace's own last `end` event says the task ended; the list's ending may be older than the trace.
fn ending(trace: &Trace) -> String {
    let events = trace.rounds.iter().rev();
    let end = events
        .flat_map(|round| round.events.iter().rev())
        .find_map(|event| match &event.kind {
            Kind::End { passed, reason, .. } => Some((*passed, reason.as_deref())),
            _ => None,
        });
    strings::traces_ending(end)
}

fn chosen(open: &OpenTrace) -> Rect {
    let task = &open.task;
    let body = rect().width(Size::fill()).spacing(ESPACIO_12).child(words(
        strings::traces_task(&task.name, &task.checkout),
        OSCURO.tinta,
    ));
    match &open.trace {
        None => body.child(words(strings::TRACES_LOADING(), OSCURO.tinta_2)),
        Some(Err(error)) => body.child(words(strings::traces_read_error(*error), OSCURO.tinta)),
        Some(Ok(trace)) => {
            let ending = ending(trace);
            let skipped = trace.skipped;
            bounded(body, &ending, OSCURO.tinta_2)
                .maybe_child((skipped > 0).then(|| {
                    words(
                        strings::history_lines_skipped(skipped),
                        OSCURO.estado.fallido,
                    )
                }))
                .maybe_child(
                    trace
                        .partial
                        .then(|| words(strings::TRACES_PARTIAL(), OSCURO.tinta_2)),
                )
                .child(rounds(trace))
        }
    }
}

/// One task of the list: pressing it reads its trace.
#[derive(PartialEq)]
struct TaskRow {
    index: usize,
    name: String,
    ending: String,
}

impl Component for TaskRow {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let index = self.index;
        let row = column()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.name.clone())
            .min_height(Size::px(OBJETIVO_TACTIL))
            .padding(ESPACIO_4)
            .background(theme::color(OSCURO.superficie_2))
            .on_press(move |_| model.write().open_trace(index))
            // One level down, so that the row is named by its alt and not after a text.
            .child(
                column()
                    .child(words(self.name.clone(), OSCURO.tinta))
                    .child(words(self.ending.clone(), OSCURO.tinta_2)),
            );
        ringed(row, focus() == Focus::Keyboard)
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.index)
    }
}

fn row(index: usize, task: &Task, now: SystemTime) -> TaskRow {
    let end = task
        .end
        .as_ref()
        .map(|end| (end.passed, end.reason.as_deref()));
    let ending = strings::traces_ending(end);
    let (ending, was_cut) = cut(&ending);
    let more = if was_cut { "…" } else { "" };
    // A time before 1970 is as good as unknown.
    let age = strings::ago(relative_time(task.modified.max(UNIX_EPOCH), now));
    TaskRow {
        index,
        name: strings::traces_task(&task.name, &task.checkout),
        ending: format!("{ending}{more} · {age}"),
    }
}

fn list(view: &TracesView) -> Rect {
    let body = column().spacing(ESPACIO_8);
    match &view.list {
        None => body.child(words(strings::TRACES_LOADING(), OSCURO.tinta_2)),
        Some(Err(error)) => body.child(words(strings::traces_error(error), OSCURO.tinta)),
        Some(Ok(list)) if list.tasks.is_empty() => {
            body.child(words(strings::TRACES_EMPTY(), OSCURO.tinta_2))
        }
        Some(Ok(list)) => {
            let now = SystemTime::now();
            let tasks = list.tasks.iter().enumerate();
            tasks
                .fold(body, |body, (index, task)| {
                    body.child(row(index, task, now))
                })
                .maybe_child(
                    list.more
                        .then(|| words(strings::TRACES_MORE(), OSCURO.tinta_2)),
                )
        }
    }
}

#[derive(PartialEq)]
pub struct TracesDialog;

impl Component for TracesDialog {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let read = model.read();
        let Some(view) = read.traces() else {
            return rect().into_element();
        };
        let (content, key) = match &view.open {
            Some(open) => (chosen(open), "trace"),
            None => (list(view), "list"),
        };
        let back = view.open.is_some().then(|| {
            action(strings::TRACES_BACK(), move || {
                model.write().back_to_traces()
            })
        });
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::TRACES_TITLE())
            .width(Size::px(720.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().close_traces();
                }
            })
            .child(words(strings::TRACES_TITLE(), OSCURO.tinta).font_size(LETRA_100))
            .child(words(strings::TRACES_BY_FOLDER(), OSCURO.texto_3))
            .child(
                // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to a cap
                ScrollView::new()
                    .key(key)
                    .scrollbar(scrollbar)
                    .height(Size::Inner)
                    .max_height(Size::px(OBJETIVO_TACTIL * 10.))
                    .child(content),
            )
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .maybe_child(back)
                    .child(action(strings::PROVIDERS_REFRESH(), move || {
                        model.write().refresh_traces()
                    }))
                    .child(action(strings::CLOSE(), move || {
                        model.write().close_traces()
                    })),
            );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_between_characters_and_lines() {
        assert_eq!(cut("corto\nñ"), ("corto\nñ", false));
        let exact = "ñ".repeat(MAX_CHARS);
        assert_eq!(cut(&exact), (exact.as_str(), false));
        let long = format!("{exact}€");
        assert_eq!(cut(&long), (exact.as_str(), true));
        let lines = vec!["é"; MAX_LINES].join("\n");
        assert_eq!(cut(&lines), (lines.as_str(), false));
        assert_eq!(cut(&format!("{lines}\nmás")), (lines.as_str(), true));
    }
}
