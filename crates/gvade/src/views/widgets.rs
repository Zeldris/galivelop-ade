//! The controls of the brand: a chamfered button, a square field and a square scrollbar.

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_12, ESPACIO_16, LETRA_100, OBJETIVO_TACTIL, OSCURO};

use crate::theme;

#[derive(PartialEq)]
pub struct Action {
    text: &'static str,
    on_press: EventHandler<()>,
}

/// A button reading `text`.
pub fn action(text: &'static str, mut on_press: impl FnMut() + 'static) -> Action {
    Action {
        text,
        on_press: EventHandler::new(move |()| on_press()),
    }
}

impl Component for Action {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let on_press = self.on_press.clone();
        rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.text)
            .min_width(Size::px(OBJETIVO_TACTIL))
            .height(Size::px(OBJETIVO_TACTIL))
            .padding((0., ESPACIO_16))
            .center()
            .background(theme::chamfer(
                OSCURO.superficie_2,
                focus() == Focus::Keyboard,
            ))
            .on_press(move |_| on_press.call(()))
            .child(
                label()
                    .text(self.text)
                    .max_lines(1)
                    .font_size(LETRA_100)
                    .color(theme::color(OSCURO.tinta)),
            )
    }
}

/// A one-line field over `value`, named `name`, that gives its text on Enter.
pub fn field(
    name: &'static str,
    value: State<String>,
    mut on_submit: impl FnMut(String) + 'static,
) -> Rect {
    let colors = InputColorsThemePartial::default()
        .background(theme::color(OSCURO.superficie))
        .focus_background(theme::color(OSCURO.superficie))
        .border_fill(theme::color(OSCURO.borde_campo))
        .focus_border_fill(theme::color(OSCURO.acento_texto))
        .color(theme::color(OSCURO.tinta))
        .placeholder_color(theme::color(OSCURO.tinta_2));
    // brand: allowed, fields have square corners
    let square = CornerRadius::new_all(0.);
    let layout = InputLayoutThemePartial::default()
        // brand: allowed, takes the radius of Freya's field away
        .corner_radius(square)
        .padding(Gaps::new_all(ESPACIO_12));
    // brand: allowed, Freya's field with every colour and corner from the tokens
    let input = Input::new(value)
        .placeholder(name)
        .width(Size::fill())
        .height(Size::px(OBJETIVO_TACTIL))
        .theme_colors(colors)
        .theme_layout(layout)
        .on_submit(move |text: String| on_submit(text));
    rect().a11y_alt(name).width(Size::fill()).child(input)
}

/// A vertical scroll over `content`, with a square scrollbar.
pub fn scroll(content: impl IntoElement) -> impl IntoElement {
    // brand: allowed, Freya's scroll with a scrollbar of our own
    ScrollView::new()
        .scrollbar(scrollbar)
        .child(content.into_element())
}

fn scrollbar(bar: ScrollBarContext) -> Element {
    let down = bar.thumb_events.on_pointer_down.clone();
    let press = bar.thumb_events.on_pointer_press.clone();
    rect()
        .position(Position::new_absolute())
        .width(Size::px(ESPACIO_12))
        .height(bar.track_size.clone())
        .offset_x(-ESPACIO_12)
        .layer(Layer::Overlay)
        .on_pointer_down(|event: Event<PointerEventData>| event.stop_propagation())
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(bar.thumb_length))
                .offset_y(bar.thumb_offset)
                .background(theme::color(OSCURO.borde_campo))
                .on_pointer_down(move |event| down.call(event))
                .on_pointer_press(move |event| press.call(event)),
        )
        .into_element()
}
