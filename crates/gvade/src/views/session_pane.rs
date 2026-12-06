//! The session pane (T7 done-when 14, 17): where the file view is, the transcript of the open session as plain
//! wrapped text, a tool call on one line, the plan as a checklist and thoughts folded under one line. It follows the
//! end unless the person scrolled up. The session's header is [`SessionHeader`].

use freya::prelude::*;
use gvade_core::session::transcript::{Entry, ToolEntry};
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, LETRA_100, OSCURO, Rgba,
};

use super::widgets::{action, field, scrollbar};
use crate::model::{Model, Sent, SessionView};
use crate::{strings, theme};

fn text(content: String, size: f32, ink: Rgba) -> Label {
    label()
        .text(content)
        .width(Size::fill())
        .font_size(size)
        .color(theme::color(ink))
}

use std::cell::Cell;
use std::rc::Rc;

/// The pane of the open session.
#[derive(PartialEq)]
pub struct SessionPane;

impl Component for SessionPane {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let mut scroll = use_scroll_controller(ScrollConfig::default);
        let mut following = use_state(|| true);
        let view = {
            let read = model.read();
            read.opened_session()
                .and_then(|open| read.session_view(&open.id))
        };
        let Some(view) = view else {
            return rect().expanded();
        };
        if let Some(note) = view.note() {
            return rect()
                .expanded()
                .a11y_alt(strings::SESSION_PANE)
                .padding(ESPACIO_12)
                .child(text(note.to_owned(), LETRA_85, OSCURO.texto_3));
        }
        // Only a transcript that changed moves the view: a render for another reason leaves where it is.
        let seen = use_hook(|| Rc::new(Cell::new(0_u64)));
        let version = view.transcript.version();
        if seen.replace(version) != version && *following.peek() {
            scroll.scroll_to(ScrollPosition::End, Direction::Vertical);
        }
        let input = SessionInput {
            id: view.record.id.clone(),
            running: view.turn_running,
        };
        let rows: Vec<Element> = view.transcript.entries().iter().map(entry).collect();
        let jump =
            (!*following.read()).then(|| action(strings::FOLLOW_END, move || following.set(true)));
        let log = rect()
            .width(Size::fill())
            .height(Size::flex(1.))
            .on_wheel(move |event: Event<WheelEventData>| {
                if event.delta_y > 0. {
                    following.set(false);
                }
            })
            .child(
                // brand: allowed, Freya's controlled scroll (to follow the end) with the brand's scrollbar
                ScrollView::new_controlled(scroll)
                    .scrollbar(scrollbar)
                    .spacing(ESPACIO_8)
                    .children(rows),
            )
            .maybe_child(jump);
        rect()
            .expanded()
            .a11y_alt(strings::SESSION_PANE)
            .child(log)
            .child(
                rect()
                    .width(Size::fill())
                    .key(view.record.id.clone())
                    .child(input),
            )
    }
}

/// The input box at the bottom: it stays writable while a turn runs, Send waits for it to end and Stop cancels it.
#[derive(PartialEq)]
struct SessionInput {
    id: String,
    running: bool,
}

impl Component for SessionInput {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let mut value = use_state(String::new);
        let running = self.running;
        let id = self.id.clone();
        // Sends the text; the box empties only when the agent took it (a refused or busy send keeps the words).
        let mut send = {
            let id = id.clone();
            move |text: String| {
                if model.write().send_prompt(&id, &text) == Sent::Sent {
                    value.set(String::new());
                }
            }
        };
        let on_enter = send.clone();
        let stop = move || {
            model.write().cancel_turn(&id);
        };
        let on_interrupt = stop.clone();
        let blank = value.read().trim().is_empty();
        let mut buttons = rect().horizontal().spacing(ESPACIO_8).child(
            action(strings::SEND, move || {
                let text = value.peek().clone();
                send(text);
            })
            .disabled(running || blank),
        );
        if running {
            buttons = buttons.child(action(strings::STOP, stop)).child(
                text(strings::TURN_RUNNING.to_owned(), LETRA_75, OSCURO.texto_3)
                    .width(Size::auto()),
            );
        }
        rect()
            .width(Size::fill())
            .padding(ESPACIO_8)
            .spacing(ESPACIO_4)
            .child(field(strings::SESSION_INPUT, value, on_enter).multiline(running, on_interrupt))
            .child(buttons)
    }
}

/// One entry, as plain text.
fn entry(entry: &Entry) -> Element {
    let body = match entry {
        Entry::User(words) => text(format!("> {words}"), LETRA_85, OSCURO.tinta_2).into_element(),
        Entry::Agent(words) => text(words.clone(), LETRA_85, OSCURO.tinta).into_element(),
        Entry::Thought(words) => Thought(words.clone()).into_element(),
        Entry::Tool(tool) => tool_line(tool),
        Entry::Trimmed(count) => {
            text(strings::history_trimmed(*count), LETRA_75, OSCURO.texto_3).into_element()
        }
        Entry::Plan(items) => {
            let mut list = rect().width(Size::fill()).child(text(
                strings::PLAN.to_owned(),
                LETRA_75,
                OSCURO.tinta_2,
            ));
            for (content, status) in items {
                let line = format!("{} {content}", strings::plan_box(status));
                list = list.child(text(line, LETRA_85, OSCURO.tinta));
            }
            list.into_element()
        }
    };
    rect()
        .width(Size::fill())
        .padding((0., ESPACIO_12))
        .child(body)
        .into_element()
}

/// A tool call on one line: its kind as a neutral tag, its title and its state icon.
fn tool_line(tool: &ToolEntry) -> Element {
    let (icon, word) = strings::tool_status(tool.status);
    rect()
        .width(Size::fill())
        .horizontal()
        .spacing(ESPACIO_8)
        .a11y_alt(format!(
            "{} {}, {word}",
            strings::tool_kind(tool.kind),
            tool.title
        ))
        .child(
            rect()
                .padding((0., ESPACIO_4))
                .background(theme::color(OSCURO.superficie_2))
                .child(
                    text(
                        strings::tool_kind(tool.kind).to_owned(),
                        LETRA_75,
                        OSCURO.tinta_2,
                    )
                    .width(Size::auto()),
                ),
        )
        .child(
            label()
                .text(tool.title.clone())
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .width(Size::flex(1.))
                .font_size(LETRA_85)
                .color(theme::color(OSCURO.tinta)),
        )
        .child(text(icon.to_owned(), LETRA_85, OSCURO.tinta_2).width(Size::auto()))
        .into_element()
}

/// A thought: one line that unfolds when pressed.
#[derive(PartialEq)]
struct Thought(String);

impl Component for Thought {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let shown = if *open.read() {
            self.0.clone()
        } else {
            strings::THOUGHT.to_owned()
        };
        rect()
            .width(Size::fill())
            .on_press(move |_| {
                let now = *open.peek();
                open.set(!now);
            })
            .child(text(shown, LETRA_85, OSCURO.texto_3))
    }
}

/// The header of an open session: its name, its agent, its branch, its base and its running cost.
#[derive(PartialEq)]
pub struct SessionHeader {
    pub id: String,
}

impl Component for SessionHeader {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let Some(view) = model.read().session_view(&self.id) else {
            return rect();
        };
        rect()
            .expanded()
            .padding((0., ESPACIO_12))
            .main_align(Alignment::Center)
            .child(text(view.record.name.clone(), LETRA_100, OSCURO.tinta))
            .child(text(facts(&view), LETRA_75, OSCURO.texto_3))
    }
}

/// The line under the name: agent, branch, base and cost.
pub fn facts(view: &SessionView) -> String {
    strings::session_facts(
        &view.record.agent,
        &view.record.branch,
        &view.base(),
        &view.cost(),
    )
}
