//! The session pane (T7 done-when 14, 17): where the file view is, the transcript of the open session as plain
//! wrapped text, a tool call on one line, the plan as a checklist and thoughts folded under one line. It follows the
//! end unless the person scrolled up. The session's header is [`SessionHeader`].

use freya::prelude::*;
use gvade_core::session::transcript::{Entry, ToolEntry};
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, LETRA_100, OSCURO, Rgba,
};

use super::changes::ChangesTab;
use super::keyboard::permission_key;
use super::merge_box::MergeBox;
use super::widgets::{action, field, scrollbar};
use crate::model::{Model, Sent, SessionView};
use crate::sessions::PermissionAsk;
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
        let mut model = use_consume::<State<Model>>();
        let mut tab = use_state(|| Tab::Transcript);
        // The cleanup view opens a session on its changes.
        use_side_effect(move || {
            if model.read().changes_asked() {
                model.write().take_changes_ask();
                tab.set(Tab::Changes);
            }
        });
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
        // The Changes tab, for running and ended sessions while the worktree exists (T9 done-when 10); it reads the
        // changes each time it opens.
        let has_worktree = view.record.worktree.is_dir();
        // Without a worktree there is no tab bar (T9), so History is reached only with one.
        let tabs = has_worktree.then(|| tab_bar(tab));
        let history = (has_worktree && *tab.read() == Tab::History).then(|| {
            rect()
                .expanded()
                .key(format!("history {}", view.record.id))
                .child(super::history::HistoryTab {
                    root: view.record.workspace_root.clone(),
                })
        });
        if let Some(history) = history {
            return rect()
                .expanded()
                .content(Content::Flex)
                .a11y_alt(strings::SESSION_PANE())
                .maybe_child(tabs)
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .child(history),
                );
        }
        let changes = (has_worktree && *tab.read() == Tab::Changes).then(|| {
            rect()
                .expanded()
                // Its own key: the input box below is keyed by the bare id, and siblings may not share one.
                .key(format!("changes {}", view.record.id))
                .child(ChangesTab {
                    id: view.record.id.clone(),
                    worktree: view.record.worktree.clone(),
                    base_commit: view.record.base_commit.clone(),
                    base_branch: view.record.base_branch.clone(),
                })
        });
        // An ended session can be merged from its pane (T11 done-when 17).
        let merge = view.record.ended.is_some().then(|| {
            rect()
                .width(Size::fill())
                .padding(ESPACIO_8)
                // Keyed by the session: another ended session gets its own box and its own prefilled message.
                .key(format!("merge {}", view.record.id))
                .child(MergeBox {
                    id: view.record.id.clone(),
                    name: view.record.name.clone(),
                })
        });
        if let Some(note) = view.note() {
            let body = match changes {
                Some(changes) => changes.into_element(),
                None => rect()
                    .expanded()
                    .padding(ESPACIO_12)
                    .child(text(note.to_owned(), LETRA_85, OSCURO.texto_3))
                    .into_element(),
            };
            return rect()
                .expanded()
                .content(Content::Flex)
                .a11y_alt(strings::SESSION_PANE())
                .maybe_child(tabs)
                // Flexible, so that the merge box below it keeps its place.
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .child(body),
                )
                .maybe_child(merge);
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
            // The digits belong to the permission box while it asks: the input box does not type them.
            locked: view.permission.is_some(),
        };
        let permission = view.permission.clone().map(|ask| PermissionBox {
            id: view.record.id.clone(),
            ask,
        });
        // An auto-approve mode is warned of above the transcript for as long as the agent stays in it (T8 done-when 8).
        let warning = view.mode_warning().map(|warning| {
            rect()
                .width(Size::fill())
                .margin(ESPACIO_8)
                .padding(ESPACIO_8)
                .border(
                    Border::new()
                        .fill(theme::color(OSCURO.estado.esperando))
                        .width(1.),
                )
                .child(text(warning, LETRA_85, OSCURO.tinta))
        });
        // How the agent asks, when it cannot ask before everything (Codex runs read-only, Q-209).
        let header_note = view.header_note().map(|note| {
            rect().width(Size::fill()).padding(ESPACIO_8).child(text(
                note.to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            ))
        });
        let rows: Vec<Element> = view.transcript.entries().iter().map(entry).collect();
        let jump = (!*following.read())
            .then(|| action(strings::FOLLOW_END(), move || following.set(true)));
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
            .a11y_alt(strings::SESSION_PANE())
            .maybe_child(tabs)
            .maybe_child(header_note)
            .maybe_child(warning)
            .child(match changes {
                Some(changes) => changes.into_element(),
                None => log.into_element(),
            })
            .maybe_child(permission)
            .maybe_child(merge)
            .child(
                rect()
                    .width(Size::fill())
                    .key(view.record.id.clone())
                    .child(input),
            )
    }
}

/// The tabs of the pane.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Transcript,
    Changes,
    History,
}

/// The row of tabs over the pane: the one shown has a mark before its name, not only another ground.
fn tab_bar(mut tab: State<Tab>) -> Element {
    let shown = *tab.read();
    let mut bar = rect()
        .width(Size::fill())
        .horizontal()
        .spacing(ESPACIO_8)
        .padding((ESPACIO_4, ESPACIO_12));
    for (which, name) in [
        (Tab::Transcript, strings::TRANSCRIPT_TAB()),
        (Tab::Changes, strings::CHANGES_TAB()),
        (Tab::History, strings::HISTORY_TAB()),
    ] {
        let is = shown == which;
        let line = if is {
            format!("{} {name}", strings::TAB_SHOWN())
        } else {
            name.to_owned()
        };
        let mut button = rect()
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Tab)
            .a11y_alt(strings::tab_name(name, is))
            .padding((ESPACIO_4, ESPACIO_12))
            .on_press(move |_| tab.set(which))
            .child(rect().child(text(line, LETRA_85, OSCURO.tinta).width(Size::auto())));
        if is {
            button = button.background(theme::color(OSCURO.superficie_2));
        }
        bar = bar.child(button);
    }
    bar.into_element()
}

/// The input box at the bottom: it stays writable while a turn runs, Send waits for it to end and Stop cancels it.
#[derive(PartialEq)]
struct SessionInput {
    id: String,
    running: bool,
    /// A permission request is pending: the box is not writable.
    locked: bool,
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
            action(strings::SEND(), move || {
                let text = value.peek().clone();
                send(text);
            })
            .disabled(running || blank),
        );
        if running {
            buttons = buttons.child(action(strings::STOP(), stop)).child(
                text(strings::TURN_RUNNING().to_owned(), LETRA_75, OSCURO.texto_3)
                    .width(Size::auto()),
            );
        }
        rect()
            .width(Size::fill())
            .padding(ESPACIO_8)
            .spacing(ESPACIO_4)
            .child(
                field(strings::SESSION_INPUT(), value, on_enter)
                    .multiline(running, on_interrupt)
                    .disabled(self.locked),
            )
            .child(buttons)
    }
}

/// The permission box (T7 done-when 16): amber border, what the agent asks and one button per option it offered; the
/// keys 1..n pick them. Without an answer the request fails closed (`cancelled`, in the model).
#[derive(PartialEq)]
struct PermissionBox {
    id: String,
    ask: PermissionAsk,
}

impl Component for PermissionBox {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        // "Always", when shown, takes the digit after the agent's options (Q-233).
        let count = self.ask.options.len() + usize::from(self.ask.always.is_some());
        let version = self.ask.version;
        let id = self.id.clone();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        // The version of the request in front when a digit went down: only its release answers, and only that
        // same request, so key repeat or a digit pressed before the box appeared answers nothing.
        let mut armed = use_state(|| None::<u64>);
        let up_id = id.clone();
        let mut buttons = rect().horizontal().spacing(ESPACIO_8);
        for (index, (_, name)) in self.ask.options.iter().enumerate() {
            let id = id.clone();
            let line = strings::permission_option(index + 1, name);
            buttons = buttons.child(
                rect()
                    .a11y_focusable(true)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(line.clone())
                    .padding((ESPACIO_4, ESPACIO_12))
                    .background(theme::color(OSCURO.superficie_2))
                    .on_press(move |_| {
                        model.write().answer_permission(&id, version, index);
                    })
                    .child(text(line, LETRA_85, OSCURO.tinta).width(Size::auto())),
            );
        }
        if let Some(rule) = &self.ask.always {
            let id = id.clone();
            buttons = buttons.child(
                rect()
                    .a11y_focusable(true)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(strings::permission_always(rule))
                    .padding((ESPACIO_4, ESPACIO_12))
                    .background(theme::color(OSCURO.superficie_2))
                    .on_press(move |_| {
                        model.write().answer_permission_always(&id, version);
                    })
                    .child(
                        text(
                            strings::permission_option(
                                self.ask.options.len() + 1,
                                strings::PERMISSION_ALWAYS(),
                            ),
                            LETRA_85,
                            OSCURO.tinta,
                        )
                        .width(Size::auto()),
                    ),
            );
        }
        rect()
            .width(Size::fill())
            .margin(ESPACIO_8)
            .padding(ESPACIO_8)
            .spacing(ESPACIO_4)
            .a11y_alt(strings::PERMISSION_BOX())
            .border(
                Border::new()
                    .fill(theme::color(OSCURO.estado.esperando))
                    .width(1.),
            )
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                let focused = focus.peek().is_focused();
                if permission_key(&event.key, event.modifiers, count, focused).is_some() {
                    armed.set(Some(version));
                }
            })
            .on_global_key_up(move |event: Event<KeyboardEventData>| {
                let focused = focus.peek().is_focused();
                let was = *armed.peek();
                armed.set(None);
                if was == Some(version)
                    && let Some(index) = permission_key(&event.key, event.modifiers, count, focused)
                {
                    model.write().answer_permission_key(&up_id, version, index);
                }
            })
            .child(text(
                strings::permission_ask(&self.ask.title, self.ask.queued),
                LETRA_85,
                OSCURO.tinta,
            ))
            .child(text(
                strings::ask_reason(&self.ask.reason),
                LETRA_75,
                OSCURO.texto_3,
            ))
            .child(buttons)
    }
}

/// One entry, as plain text.
pub(super) fn entry(entry: &Entry) -> Element {
    let body = match entry {
        Entry::User(words) => {
            text(strings::user_prompt(words), LETRA_85, OSCURO.tinta_2).into_element()
        }
        Entry::Agent(words) => text(words.clone(), LETRA_85, OSCURO.tinta).into_element(),
        Entry::Thought(words) => Thought(words.clone()).into_element(),
        Entry::Tool(tool) => tool_line(tool),
        Entry::Note(line) => text(line.clone(), LETRA_75, OSCURO.texto_3).into_element(),
        Entry::Trimmed(count) => {
            text(strings::history_trimmed(*count), LETRA_75, OSCURO.texto_3).into_element()
        }
        Entry::Plan(items) => {
            let mut list = rect().width(Size::fill()).child(text(
                strings::PLAN().to_owned(),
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
        .a11y_alt(strings::tool_spoken(
            strings::tool_kind(tool.kind),
            &tool.title,
            word,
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
        let words = open.read().then_some(self.0.as_str());
        let shown = strings::thought_row(words);
        rect()
            .width(Size::fill())
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(strings::thought_spoken(words))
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
