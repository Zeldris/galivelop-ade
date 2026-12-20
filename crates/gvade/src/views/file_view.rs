//! The file view (Q-87, Q-93): the open file with its line numbers, read-only, drawing only the lines in sight, whose
//! text is selected with the mouse and copied with Ctrl+C. The shell gives it its size and background.
//!
//! The hit area of the tree's resize handle lies over the first [`OBJETIVO_TACTIL`] pixels of width of this pane
//! (see [`super::tree_handle`]): put no control there, it could not be pressed.
//!
//! [`OBJETIVO_TACTIL`]: gvade_core::tokens::OBJETIVO_TACTIL

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;

use freya::clipboard::Clipboard;
use freya::prelude::*;
use freya::text_edit::{
    EditableConfig, EditableEvent, EditorLine, TextEditor, UseEditable, use_editable,
};
use gvade_core::content::Content as Held;
use gvade_core::tokens::{ESPACIO_2, ESPACIO_12, ESPACIO_24, LETRA_80, OBJETIVO_TACTIL, OSCURO};

use super::widgets::scrollbar;
use crate::model::{Model, Status};
use crate::{strings, theme};

/// Takes what the view copies, in place of the system clipboard, when something above the app provides it.
#[derive(Clone)]
pub struct Copier(pub Rc<dyn Fn(String)>);

const LINE_HEIGHT: f32 = ESPACIO_24;
/// The room a digit of a line number takes, in the font size of the view.
const DIGIT_WIDTH: f32 = LETRA_80 * 0.65;
const TAB_STOP: usize = 4;

#[derive(PartialEq)]
pub struct FileView;

impl Component for FileView {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let read = model.read();
        let pane = rect().expanded();
        let Some(session) = read.active() else {
            return pane;
        };
        let Some(file) = &session.file else {
            return if matches!(session.status, Status::Ready(_)) {
                pane.child(notice(strings::NOTHING_OPEN().into()))
            } else {
                pane
            };
        };
        match &file.content {
            Err(why) => pane.child(notice(why.clone())),
            Ok(Held::Binary { size }) => pane.child(notice(strings::binary_file(*size))),
            Ok(Held::Text(text)) => pane
                .content(Content::Flex)
                .maybe_child(text.truncated.then(|| notice(strings::TRUNCATED().into())))
                .maybe_child(text.lossy.then(|| notice(strings::LOSSY().into())))
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .child(FileText {
                            root: session.root.clone(),
                            path: file.path.clone(),
                            revision: session.file_revision,
                        }),
                ),
        }
    }
}

fn notice(text: String) -> impl IntoElement {
    rect()
        .width(Size::fill())
        .padding(ESPACIO_12)
        .background(theme::color(OSCURO.superficie_2))
        .child(
            label()
                .text(text)
                .width(Size::fill())
                .font_size(LETRA_80)
                .color(theme::color(OSCURO.tinta)),
        )
}

/// `line` as the view draws it: tabs reach the next tab stop, and what the editor would take for the end of a line
/// is a space.
fn displayed(line: &str) -> String {
    let mut shown = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        match c {
            '\t' => {
                let width = TAB_STOP - column % TAB_STOP;
                shown.extend(std::iter::repeat_n(' ', width));
                column += width;
                continue;
            }
            '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => shown.push(' '),
            other => shown.push(other),
        }
        column += 1;
    }
    shown
}

/// The byte of `line` where a selection that starts, or `ends`, at the UTF-16 unit `at` of its displayed text does:
/// a tab selected in part is selected whole.
fn byte_at(line: &str, at: usize, ends: bool) -> usize {
    let (mut units, mut column) = (0, 0);
    for (byte, c) in line.char_indices() {
        let (width, columns) = if c == '\t' {
            let width = TAB_STOP - column % TAB_STOP;
            (width, width)
        } else {
            (c.len_utf16(), 1)
        };
        let reached = if ends {
            units >= at
        } else {
            units + width > at
        };
        if reached {
            return byte;
        }
        units += width;
        column += columns;
    }
    line.len()
}

/// The text of `lines` between two places, each a line and a UTF-16 unit of its displayed text, the first one first.
fn between(lines: &[String], from: (usize, usize), to: (usize, usize)) -> String {
    let mut text = String::new();
    for (index, line) in lines.iter().enumerate().take(to.0 + 1).skip(from.0) {
        let start = if index == from.0 {
            byte_at(line, from.1, false)
        } else {
            text.push('\n');
            0
        };
        let end = if index == to.0 {
            byte_at(line, to.1, true)
        } else {
            line.len()
        };
        text.push_str(&line[start..end.max(start)]);
    }
    text
}

/// The lines of the open file as the model holds them.
fn original(model: &Model) -> &[String] {
    match model.active().and_then(|session| session.file.as_ref()) {
        Some(file) => match &file.content {
            Ok(Held::Text(text)) => &text.lines,
            _ => &[],
        },
        None => &[],
    }
}

/// The selected text as the file holds it, when there is a selection.
fn selected_text(editable: UseEditable, lines: &[String]) -> Option<String> {
    let editor = editable.editor().peek();
    let (a, b) = editor.get_selection()?;
    if a == b {
        return None;
    }
    let rope = editor.rope();
    let place = |unit: usize| {
        let line = rope.char_to_line(rope.utf16_cu_to_char(unit));
        (line, unit - rope.char_to_utf16_cu(rope.line_to_char(line)))
    };
    Some(between(lines, place(a.min(b)), place(a.max(b))))
}

/// Carries the selection on to the start or the end of the line `index`.
fn select_to(mut editable: UseEditable, index: usize, end: bool) {
    let unit = {
        let editor = editable.editor().peek();
        let rope = editor.rope();
        let line = rope.line(index);
        let length = line.len_utf16_cu() - usize::from(line.chars().last() == Some('\n'));
        rope.char_to_utf16_cu(rope.line_to_char(index)) + if end { length } else { 0 }
    };
    let mut editor = editable.editor_mut().write();
    editor.selection_mut().set_as_range();
    editor.selection_mut().move_to(unit);
}

/// The displayed lines of the file on show.
#[derive(Clone)]
struct Lines(Rc<Vec<String>>);

impl PartialEq for Lines {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What the rows of the text share.
#[derive(Clone, PartialEq)]
struct Shared {
    lines: Lines,
    editable: UseEditable,
    dragging: State<bool>,
    /// The width of the widest line drawn so far, which all rows take, so that scrolling sideways does not jump.
    widest: State<f32>,
    viewport: State<Area>,
    a11y_id: AccessibilityId,
    gutter: f32,
}

/// The text of the open file of the workspace at `root`.
#[derive(PartialEq)]
struct FileText {
    root: PathBuf,
    path: PathBuf,
    revision: u64,
}

impl Component for FileText {
    // Another file, or new contents, start over: scrolled to the top with nothing selected.
    fn render_key(&self) -> DiffKey {
        let mut hasher = DefaultHasher::new();
        (&self.root, &self.path, self.revision).hash(&mut hasher);
        DiffKey::U64(hasher.finish())
    }

    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let lines = use_hook(|| {
            let model = model.peek();
            Lines(Rc::new(
                original(&model)
                    .iter()
                    .map(|line| displayed(line))
                    .collect(),
            ))
        });
        let mut editable = use_editable(
            || lines.0.join("\n"),
            || {
                EditableConfig::new()
                    .with_allow_changes(false)
                    .with_allow_read_clipboard(false)
                    .with_allow_write_clipboard(false)
            },
        );
        let mut dragging = use_state(|| false);
        let widest = use_state(|| 0.0f32);
        let mut viewport = use_state(Area::default);
        let mut scroll = use_scroll_controller(ScrollConfig::default);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let copier = use_hook(try_consume_context::<Copier>);

        let count = lines.0.len();
        let digits = count.max(1).ilog10() + 1;
        let shared = Shared {
            lines,
            editable,
            dragging,
            widest,
            viewport,
            a11y_id,
            // At least as wide as the hit area of the tree's resize handle, which lies over it, so that the whole
            // text can be pressed.
            gutter: (digits as f32 * DIGIT_WIDTH + 2. * ESPACIO_12).max(OBJETIVO_TACTIL),
        };

        let on_key_down = move |event: Event<KeyboardEventData>| {
            let command = event.modifiers.intersects(Modifiers::ctrl_or_meta());
            match &event.key {
                Key::Character(letter) if command && letter.eq_ignore_ascii_case("c") => {
                    let text = selected_text(editable, original(&model.peek()));
                    match (text, &copier) {
                        (Some(text), Some(copier)) => (copier.0)(text),
                        // There is nothing to do on a system with no clipboard.
                        (Some(text), None) => drop(Clipboard::set(text)),
                        (None, _) => {}
                    }
                }
                Key::Character(letter) if command && letter.eq_ignore_ascii_case("a") => {
                    let mut editor = editable.editor_mut().write();
                    let end = editor.len_utf16_cu();
                    editor.set_selection((0, end));
                }
                // A press with Shift extends the selection.
                Key::Named(NamedKey::Shift) => {
                    editable.process_event(EditableEvent::KeyDown {
                        key: &event.key,
                        modifiers: event.modifiers,
                        editor_line: None,
                        holder: None,
                    });
                    return;
                }
                _ => return,
            }
            event.stop_propagation();
            event.prevent_default();
        };

        // A drag past the top or the bottom scrolls a line with each move, and selects up to there.
        let mut drag_past = move |y: f32| {
            let area = *viewport.peek();
            let up = y < area.min_y();
            if !*dragging.peek() || count == 0 || (!up && y <= area.max_y()) {
                return;
            }
            let lowest = (area.height() - (count + 1) as f32 * LINE_HEIGHT).min(0.);
            let step = if up { LINE_HEIGHT } else { -LINE_HEIGHT };
            let to = (scroll.position().y + step).clamp(lowest, 0.);
            scroll.scroll_to_y(to as i32);
            let edge = if up { -to } else { area.height() - 1. - to };
            let index = ((edge / LINE_HEIGHT) as usize).min(count - 1);
            select_to(editable, index, !up);
        };

        // brand: allowed, Freya's virtual scroll with a scrollbar of our own
        let text = VirtualScrollView::new_with_data_controlled(
            shared,
            |item: VirtualItem, shared: &Shared| {
                Line {
                    index: item.index,
                    shared: shared.clone(),
                }
                .into()
            },
            scroll,
        )
        // One empty row more, so that the sideways scrollbar does not lie over the last line.
        .length(count + 1)
        .item_size(LINE_HEIGHT)
        .scroll_with_arrows(false)
        .scrollbar(scrollbar);

        let view = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Document)
            .a11y_alt(strings::FILE_TEXT())
            .expanded()
            .on_sized(move |event: Event<SizedEventData>| {
                viewport.set_if_modified(event.area);
            })
            .on_key_down(on_key_down)
            .on_key_up(move |event: Event<KeyboardEventData>| {
                editable.process_event(EditableEvent::KeyUp { key: &event.key });
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                drag_past(event.global_location().y as f32);
            })
            .on_global_pointer_up(move |_: Event<PointerEventData>| {
                if *dragging.peek() {
                    dragging.set(false);
                    editable.process_event(EditableEvent::Release);
                }
            })
            .child(text);
        if focus() == Focus::Keyboard {
            view.border(
                Border::new()
                    .fill(theme::color(OSCURO.acento_texto))
                    .width(ESPACIO_2)
                    .alignment(BorderAlignment::Inner),
            )
        } else {
            view
        }
    }
}

/// One line of the text: its number and what it reads.
#[derive(PartialEq)]
struct Line {
    index: usize,
    shared: Shared,
}

impl Component for Line {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.index as u64)
    }

    fn render(&self) -> impl IntoElement {
        let holder = use_state(ParagraphHolder::default);
        let mut area = use_state(Area::default);
        let index = self.index;
        let Shared {
            lines,
            mut editable,
            mut dragging,
            mut widest,
            viewport,
            a11y_id,
            gutter,
        } = self.shared.clone();
        let Some(line) = lines.0.get(index) else {
            return rect();
        };
        let selected = editable
            .editor()
            .read()
            .get_visible_selection(EditorLine::Paragraph(index));
        let count = lines.0.len();
        // The room at the right is that of the vertical scrollbar.
        let width = (viewport.read().width() - gutter - ESPACIO_12).max(*widest.read());

        // A press on this row, or a drag to it, at `x` from its left edge.
        let mut select = move |x: f64, down: bool| {
            let holder = holder.peek();
            if holder.0.borrow().is_none() {
                return;
            }
            // From the row to its text, which starts after the number.
            let location = CursorPoint::new((x - f64::from(gutter)).max(0.), 1.);
            let editor_line = EditorLine::Paragraph(index);
            if down {
                dragging.set(true);
                a11y_id.request_focus();
                editable.process_event(EditableEvent::Down {
                    location,
                    editor_line,
                    holder: &holder,
                });
            } else {
                editable.process_event(EditableEvent::Move {
                    location,
                    editor_line,
                    holder: &holder,
                });
            }
        };

        // The mouse selects; a finger scrolls.
        let pressed = move |event: Event<PointerEventData>| {
            if let PointerEventData::Mouse(mouse) = &*event
                && mouse.button == Some(MouseButton::Left)
            {
                select(mouse.element_location.x, true);
            }
        };
        // Every row hears every move, since a drag also goes where there is no row: the one level with the pointer
        // takes it, or the last one under the text, with the pointer brought inside the view sideways.
        let moved = move |event: Event<PointerEventData>| {
            let PointerEventData::Mouse(mouse) = &*event else {
                return;
            };
            if !*dragging.peek() {
                return;
            }
            let (view, row) = (*viewport.peek(), *area.peek());
            let at = mouse.global_location;
            let y = at.y as f32;
            // Past the top or the bottom the view scrolls.
            if y < view.min_y()
                || y > view.max_y()
                || y < row.min_y()
                || (y >= row.max_y() && index + 1 < count)
            {
                return;
            }
            let x = at.x.clamp(f64::from(view.min_x()), f64::from(view.max_x()));
            select(x - f64::from(row.min_x()), false);
        };

        rect()
            .horizontal()
            .height(Size::px(LINE_HEIGHT))
            .cross_align(Alignment::Center)
            .padding((0., ESPACIO_12, 0., 0.))
            .cursor(CursorIcon::Text)
            .on_sized(move |event: Event<SizedEventData>| {
                area.set_if_modified(event.area);
            })
            .on_pointer_down(pressed)
            .on_global_pointer_move(moved)
            .child(
                rect()
                    .width(Size::px(gutter))
                    .padding((0., ESPACIO_12, 0., 0.))
                    .main_align(Alignment::End)
                    .horizontal()
                    .child(
                        label()
                            .text((index + 1).to_string())
                            .max_lines(1)
                            .font_size(LETRA_80)
                            .color(theme::color(OSCURO.tinta_2)),
                    ),
            )
            .child(
                paragraph()
                    .holder(holder.read().clone())
                    .min_width(Size::px(width))
                    .max_lines(1)
                    .font_size(LETRA_80)
                    .color(theme::color(OSCURO.tinta))
                    .highlight_color(theme::color(OSCURO.terminal.selection_background))
                    .highlights(selected.map(|range| vec![range]))
                    .on_sized(move |event: Event<SizedEventData>| {
                        let width = event.area.width();
                        if width > *widest.peek() + 0.5
                            && width > viewport.peek().width() - gutter - ESPACIO_12 + 0.5
                        {
                            widest.set(width);
                        }
                    })
                    .span(line.clone()),
            )
    }
}
