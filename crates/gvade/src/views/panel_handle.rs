//! The handle that resizes the terminal panel, as the tree's: it draws its line at the panel's top border and its hit
//! area, a touch target tall, lies over the panel side of that border, where only the title is.

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_1, OBJETIVO_TACTIL, OSCURO};

use super::terminal_panel::fitted;
use crate::model::Model;
use crate::{strings, theme};

/// More layers than the panel is deep, and fewer than an overlay climbs.
const ABOVE_THE_PANEL: i16 = 1024;

#[derive(PartialEq)]
pub struct PanelHandle {
    /// The height the panel is shown at.
    pub shown: f32,
    /// The height while the handle is dragged.
    pub dragged: State<Option<f32>>,
    pub column: State<f32>,
    pub room: State<f32>,
}

impl Component for PanelHandle {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let mut dragged = self.dragged;
        let (shown, column, room) = (self.shown, self.column, self.room);
        // Where the pointer took hold, and the height the panel had then.
        let mut grab = use_state(|| None::<(f64, f32)>);
        let line = if grab.read().is_some() {
            OSCURO.acento_texto
        } else {
            OSCURO.filete
        };
        rect()
            .a11y_alt(strings::RESIZE_TERMINAL())
            .position(Position::new_absolute().left(0.).top(0.))
            .width(Size::percent(100.))
            .height(Size::px(OBJETIVO_TACTIL))
            .layer(Layer::Relative(ABOVE_THE_PANEL))
            .cursor(CursorIcon::RowResize)
            .on_pointer_down(move |event: Event<PointerEventData>| {
                if event.data().is_primary() {
                    event.stop_propagation();
                    event.prevent_default();
                    grab.set(Some((event.global_location().y, shown)));
                }
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                let Some((from, start)) = *grab.peek() else {
                    return;
                };
                // Up is taller.
                let moved = (from - event.global_location().y) as f32;
                dragged.set_if_modified(Some(fitted(start + moved, *column.peek(), *room.peek())));
            })
            .on_global_pointer_up(move |_: Event<PointerEventData>| {
                if grab.peek().is_none() {
                    return;
                }
                grab.set(None);
                // Saved once, when the drag ends; a press that moved nothing saves nothing.
                let height = *dragged.peek();
                if let Some(height) = height {
                    model.write().set_terminal_height(height.round() as u32);
                    dragged.set(None);
                }
            })
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(ESPACIO_1))
                    .background(theme::color(line)),
            )
    }
}
