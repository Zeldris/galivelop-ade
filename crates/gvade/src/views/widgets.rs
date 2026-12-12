//! The controls of the brand: a chamfered button, a square field with a still cursor and a square scrollbar.

use std::borrow::Cow;

use freya::elements::paragraph::ParagraphCursorExt;
use freya::prelude::*;
use freya::text_edit::{EditableConfig, EditableEvent, EditorLine, TextEditor, use_editable};
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_2, ESPACIO_4, ESPACIO_12, ESPACIO_16, LETRA_100, OBJETIVO_TACTIL, OSCURO,
};

use super::keyboard::{InputKey, input_key, shortcut};
use crate::theme;

#[derive(PartialEq)]
pub struct Action {
    text: Cow<'static, str>,
    on_press: EventHandler<()>,
    wide: bool,
    name: Option<String>,
    disabled: bool,
}

/// A button reading `text`.
pub fn action(text: impl Into<Cow<'static, str>>, mut on_press: impl FnMut() + 'static) -> Action {
    Action {
        text: text.into(),
        on_press: EventHandler::new(move |()| on_press()),
        wide: false,
        name: None,
        disabled: false,
    }
}

impl Action {
    /// As wide as its place, with a text that takes a second line rather than being cut.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Named `name` for assistive technology, when its text alone does not tell it from others.
    pub fn named(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    /// While disabled it keeps its place and the focus, and a press does nothing.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Component for Action {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let on_press = self.on_press.clone();
        let disabled = self.disabled;
        let name = self.name.clone().unwrap_or_else(|| self.text.to_string());
        let ink = if disabled {
            OSCURO.texto_3
        } else {
            OSCURO.tinta
        };
        let (padding, lines) = if self.wide {
            (ESPACIO_4, 2)
        } else {
            (ESPACIO_16, 1)
        };
        let text = label()
            .text(self.text.clone())
            .max_lines(lines)
            .text_align(TextAlign::Center)
            .font_size(LETRA_100)
            .color(theme::color(ink));
        let button = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name)
            .a11y_builder(move |node| {
                if disabled {
                    node.set_disabled();
                }
            })
            .min_width(Size::px(OBJETIVO_TACTIL))
            .height(Size::px(OBJETIVO_TACTIL))
            .padding((0., padding))
            .center()
            .background(theme::chamfer(
                OSCURO.superficie_2,
                focus() == Focus::Keyboard,
            ))
            .on_press(move |_| {
                if !disabled {
                    on_press.call(());
                }
            });
        // The accessibility tree names a node after the text of its direct child: a button with a name of its own
        // holds its text one level down.
        let button = if self.name.is_some() {
            button.child(rect().child(text))
        } else {
            button.child(text)
        };
        if self.wide {
            button.width(Size::fill())
        } else {
            button
        }
    }
}

#[derive(PartialEq)]
pub struct Field {
    name: &'static str,
    value: State<String>,
    on_submit: EventHandler<String>,
    label: Option<String>,
    disabled: bool,
    /// The session pane's input: several lines, Enter sends, Shift+Enter breaks the line.
    multiline: Option<Multiline>,
}

/// What the multi-line input needs of the pane.
#[derive(PartialEq, Clone)]
struct Multiline {
    /// A turn runs: Enter does nothing and the text stays.
    busy: bool,
    /// Ctrl+C with nothing selected.
    on_interrupt: EventHandler<()>,
}

/// A one-line field over `value`, named `name`, that gives its text on Enter.
pub fn field(
    name: &'static str,
    value: State<String>,
    on_submit: impl FnMut(String) + 'static,
) -> Field {
    Field {
        name,
        value,
        on_submit: EventHandler::new(on_submit),
        label: None,
        disabled: false,
        multiline: None,
    }
}

impl Field {
    /// Turns it into the session pane's input: several lines, Enter sends (what `on_submit` gets; it empties `value`
    /// when it took the text, and the box then empties), Shift+Enter breaks the line, and while `busy` Enter does
    /// nothing. Ctrl+C with nothing selected calls `on_interrupt`; with a selection it copies.
    pub fn multiline(mut self, busy: bool, on_interrupt: impl FnMut() + 'static) -> Self {
        let mut on_interrupt = on_interrupt;
        self.multiline = Some(Multiline {
            busy,
            on_interrupt: EventHandler::new(move |()| on_interrupt()),
        });
        self
    }

    /// Named `label` for assistive technology, when its placeholder does not tell it from others.
    pub fn named(mut self, label: String) -> Self {
        self.label = Some(label);
        self
    }

    /// While disabled it keeps its text and the focus, and takes no input.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

// A field of our own because the cursor of Freya's `Input` blinks, which the brand forbids (docs/marca.md, "Motion").
impl Component for Field {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let holder = use_state(ParagraphHolder::default);
        let mut area = use_state(Area::default);
        let mut viewport = use_state(Area::default);
        let mut scroll = use_scroll_controller(ScrollConfig::default);
        let mut dragging = use_state(|| false);
        let mut value = self.value;
        let mut editable = use_editable(|| value.peek().clone(), EditableConfig::new);
        let on_submit = self.on_submit.clone();
        let name = self.name;
        let spoken = self.label.clone().unwrap_or_else(|| name.to_string());
        let disabled = self.disabled;
        let multiline = self.multiline.clone();

        // Scrolls as little as it takes to show the cursor.
        let mut follow = move || {
            let holder = holder.peek();
            let holder = holder.0.borrow();
            let Some(built) = holder.as_ref() else {
                return;
            };
            let width = viewport.peek().width();
            if !a11y_id.is_focused() || width == 0. {
                return;
            }
            let editor = editable.editor().peek();
            let text = editor.rope().to_string();
            let cursor = built
                .paragraph
                .cursor_rect(&text, editor.cursor_pos(), TextAlign::Start);
            let x = cursor.left / built.scale_factor as f32;
            let start = viewport.peek().min_x() - area.peek().min_x();
            if x + ESPACIO_12 < start {
                scroll.scroll_to_x(-x as i32);
            } else if x + ESPACIO_12 > start + width {
                scroll.scroll_to_x(-(x + 2. * ESPACIO_12 - width) as i32);
            }
        };

        // The pane took the text and emptied `value` (Enter or its Send button): the box follows.
        if multiline.is_some()
            && value.read().is_empty()
            && !editable.editor().peek().committed_text().is_empty()
        {
            editable.editor_mut().write().set("");
        }
        let keys = multiline.clone();
        let on_key_down = move |event: Event<KeyboardEventData>| {
            let key = event.key.clone();
            let modifiers = event.modifiers;
            // The shortcuts of the window go on to it.
            if shortcut(&key, modifiers).is_some() {
                return;
            }
            if let Some(multi) = &keys {
                let selected = editable.editor().peek().get_selection().is_some();
                match input_key(&key, modifiers, selected, multi.busy) {
                    InputKey::Send => {
                        event.stop_propagation();
                        on_submit.call(editable.editor().peek().committed_text());
                        return;
                    }
                    InputKey::Wait => {
                        event.stop_propagation();
                        return;
                    }
                    InputKey::Cancel => {
                        event.stop_propagation();
                        multi.on_interrupt.call(());
                        return;
                    }
                    InputKey::NewLine | InputKey::Edit => {}
                }
            }
            match &key {
                Key::Named(NamedKey::Tab) => return,
                _ if disabled => {
                    event.stop_propagation();
                    return;
                }
                Key::Named(NamedKey::Enter) if keys.is_none() => {
                    on_submit.call(editable.editor().peek().committed_text());
                    return;
                }
                Key::Named(NamedKey::Escape) => {
                    a11y_id.request_unfocus();
                    return;
                }
                // The editor needs it to extend selections; others may see it too.
                Key::Named(NamedKey::Shift) => {}
                _ => {
                    event.stop_propagation();
                    event.prevent_default();
                }
            }
            editable.process_event(EditableEvent::KeyDown {
                key: &key,
                modifiers,
                editor_line: Some(EditorLine::SingleParagraph),
                holder: Some(&holder.read()),
            });
            let text = editable.editor().peek().committed_text();
            value.set_if_modified(text);
            follow();
        };

        // A press on the field, at `location` in the text when it fell on it.
        let mut press = move |location: Option<CursorPoint>| {
            dragging.set_if_modified(true);
            if let Some(location) = location
                && !value.peek().is_empty()
            {
                editable.process_event(EditableEvent::Down {
                    location,
                    editor_line: EditorLine::SingleParagraph,
                    holder: &holder.read(),
                });
            }
            a11y_id.request_focus();
        };

        let focused = focus() != Focus::Not;
        let editor = editable.editor().read();
        let empty = value.read().is_empty() && !editor.has_preedit();
        let selection = if focused {
            editor.get_visible_selection(EditorLine::SingleParagraph)
        } else {
            None
        };
        let ink = if disabled {
            OSCURO.texto_3
        } else if empty {
            OSCURO.tinta_2
        } else {
            OSCURO.tinta
        };
        let text = paragraph()
            .holder(holder.read().clone())
            .min_width(Size::percent(100.))
            .padding((0., ESPACIO_12))
            .max_lines(if multiline.is_some() { 8 } else { 1 })
            .font_size(LETRA_100)
            .color(theme::color(ink))
            .cursor_index(focused.then(|| editor.cursor_pos()))
            .cursor_color(theme::color(OSCURO.tinta))
            .highlight_color(theme::color(OSCURO.terminal.selection_background))
            .highlights(selection.map(|range| vec![range]))
            .on_sized(move |event: Event<SizedEventData>| {
                let shown = viewport.peek().size;
                if shown.width > 0. {
                    scroll.apply_layout(event.area.size, shown);
                }
                area.set_if_modified(event.area);
                follow();
            })
            .on_focus_press(move |event: Event<FocusPressEventData>| {
                event.stop_propagation();
                event.prevent_default();
                press(Some(event.element_location()));
            });
        let text = if empty {
            text.span(name)
        } else if editor.has_preedit() {
            let (before, composing, after) = editor.preedit_text_segments();
            text.span(before)
                .span(Span::new(composing).text_decoration(TextDecoration::Underline))
                .span(after)
        } else {
            text.span(editor.rope().to_string())
        };
        drop(editor);

        let outline = Border::new()
            .fill(theme::color(if focused {
                OSCURO.acento_texto
            } else {
                OSCURO.borde_campo
            }))
            .width(if focused { ESPACIO_2 } else { ESPACIO_1 })
            .alignment(BorderAlignment::Inner);

        rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::TextInput)
            .a11y_alt(spoken)
            .a11y_builder(move |node| {
                if disabled {
                    node.set_disabled();
                }
            })
            .width(Size::fill())
            .height(if multiline.is_some() {
                Size::Inner
            } else {
                Size::px(OBJETIVO_TACTIL)
            })
            .min_height(Size::px(OBJETIVO_TACTIL))
            .main_align(Alignment::Center)
            .background(theme::color(OSCURO.superficie))
            .border(outline)
            .cursor(CursorIcon::Text)
            .on_key_down(on_key_down)
            .on_key_up(move |event: Event<KeyboardEventData>| {
                editable.process_event(EditableEvent::KeyUp { key: &event.key });
            })
            .on_ime_preedit(move |event: Event<ImePreeditEventData>| {
                if disabled {
                    return;
                }
                let mut editor = editable.editor_mut().write();
                if event.text.is_empty() {
                    editor.clear_preedit();
                } else {
                    editor.set_preedit(&event.text);
                }
            })
            // A press beside the text, inside the field.
            .on_focus_press(move |event: Event<FocusPressEventData>| {
                event.stop_propagation();
                event.prevent_default();
                press(None);
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                if a11y_id.is_focused() && *dragging.peek() {
                    let mut location = event.global_location();
                    location.x -= f64::from(area.peek().min_x());
                    location.y -= f64::from(area.peek().min_y());
                    editable.process_event(EditableEvent::Move {
                        location,
                        editor_line: EditorLine::SingleParagraph,
                        holder: &holder.read(),
                    });
                    follow();
                }
            })
            // Ends a drag released over the field, and keeps that release from counting as one outside.
            .on_pointer_press(move |event: Event<PointerEventData>| {
                event.stop_propagation();
                event.prevent_default();
                if a11y_id.is_focused() {
                    editable.process_event(EditableEvent::Release);
                    dragging.set_if_modified(false);
                }
            })
            .on_global_pointer_up(move |_: Event<PointerEventData>| {
                if !a11y_id.is_focused() {
                    return;
                }
                editable.process_event(EditableEvent::Release);
                if *dragging.peek() {
                    dragging.set(false);
                } else {
                    a11y_id.request_unfocus();
                }
            })
            .child(
                // brand: allowed, Freya's scroll with no scrollbar, to keep the cursor in sight
                ScrollView::new_controlled(scroll)
                    .direction(Direction::Horizontal)
                    .height(Size::Inner)
                    .show_scrollbar(false)
                    .on_sized(move |event: Event<SizedEventData>| {
                        viewport.set_if_modified(event.area)
                    })
                    .child(text),
            )
    }
}

/// A vertical scroll over `content`, with a square scrollbar.
pub fn scroll(content: impl IntoElement) -> impl IntoElement {
    // brand: allowed, Freya's scroll with a scrollbar of our own
    ScrollView::new()
        .scrollbar(scrollbar)
        .child(content.into_element())
}

/// The square scrollbar of the brand, along either axis.
pub fn scrollbar(bar: ScrollBarContext) -> Element {
    let down = bar.thumb_events.on_pointer_down.clone();
    let press = bar.thumb_events.on_pointer_press.clone();
    let thumb = rect()
        .background(theme::color(OSCURO.borde_campo))
        .on_pointer_down(move |event| down.call(event))
        .on_pointer_press(move |event| press.call(event));
    let track = rect()
        .position(Position::new_absolute())
        .layer(Layer::Overlay)
        .on_pointer_down(|event: Event<PointerEventData>| event.stop_propagation());
    let length = Size::px(bar.thumb_length);
    match bar.axis {
        Axis::Y => track
            .width(Size::px(ESPACIO_12))
            .height(bar.track_size.clone())
            .offset_x(-ESPACIO_12)
            .child(
                thumb
                    .width(Size::fill())
                    .height(length)
                    .offset_y(bar.thumb_offset),
            ),
        Axis::X => track
            .width(bar.track_size.clone())
            .height(Size::px(ESPACIO_12))
            .offset_y(-ESPACIO_12)
            .child(
                thumb
                    .width(length)
                    .height(Size::fill())
                    .offset_x(bar.thumb_offset),
            ),
    }
    .into_element()
}

/// `target` with the accent drawn inside it when it has the keyboard focus.
pub(super) fn ringed(target: Rect, focused: bool) -> Rect {
    if !focused {
        return target;
    }
    target.border(
        Border::new()
            .fill(theme::color(OSCURO.acento_texto))
            .width(ESPACIO_2)
            .alignment(BorderAlignment::Inner),
    )
}
