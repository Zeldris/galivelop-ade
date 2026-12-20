//! The handle that resizes the tree pane (Q-93). It draws its line at the border between the tree and the file view,
//! and its hit area, a touch target wide, lies over the view side of that border: the first [`OBJETIVO_TACTIL`] pixels
//! of the file view must hold no control.

use freya::prelude::*;
use gvade_core::tokens::{
    ARBOL_MAXIMO_ANCHO, ARBOL_MINIMO_ANCHO, ESPACIO_1, OBJETIVO_TACTIL, OSCURO,
};

use crate::{strings, theme};

/// More layers than the file view is deep, and fewer than an overlay climbs.
const ABOVE_THE_VIEW: i16 = 1024;

#[derive(PartialEq)]
pub struct TreeHandle {
    /// The width of the tree pane.
    pub width: State<f32>,
}

impl Component for TreeHandle {
    fn render(&self) -> impl IntoElement {
        let mut width = self.width;
        // Where the pointer took hold, and the width the tree had then.
        let mut grab = use_state(|| None::<(f64, f32)>);
        let line = if grab.read().is_some() {
            OSCURO.acento_texto
        } else {
            OSCURO.filete
        };
        rect()
            .a11y_alt(strings::RESIZE_TREE())
            .position(Position::new_absolute().left(0.).top(0.))
            .width(Size::px(OBJETIVO_TACTIL))
            // Not `fill`: that is what its sibling leaves, nothing.
            .height(Size::percent(100.))
            // Over the contents of the view, however deep, which would otherwise take the pointer; under the tooltips
            // and menus, which are overlays.
            .layer(Layer::Relative(ABOVE_THE_VIEW))
            .cursor(CursorIcon::ColResize)
            .on_pointer_down(move |event: Event<PointerEventData>| {
                if event.data().is_primary() {
                    event.stop_propagation();
                    event.prevent_default();
                    grab.set(Some((event.global_location().x, *width.peek())));
                }
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                let Some((from, start)) = *grab.peek() else {
                    return;
                };
                let moved = (event.global_location().x - from) as f32;
                width
                    .set_if_modified((start + moved).clamp(ARBOL_MINIMO_ANCHO, ARBOL_MAXIMO_ANCHO));
            })
            .on_global_pointer_up(move |_: Event<PointerEventData>| {
                grab.set_if_modified(None);
            })
            .child(
                rect()
                    .width(Size::px(ESPACIO_1))
                    .height(Size::fill())
                    .background(theme::color(line)),
            )
    }
}
