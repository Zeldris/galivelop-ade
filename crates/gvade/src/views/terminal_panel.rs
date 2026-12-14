//! The terminal panel (T10): at the bottom of the workspace column, above the job strip. A title line and a body.

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_8, LETRA_85, OBJETIVO_TACTIL, OSCURO};

use super::panel_handle::PanelHandle;
use crate::model::Model;
use crate::{strings, theme};

/// The height of the panel until the person drags it.
pub const START_HEIGHT: f32 = 240.;
/// The least height the panel is dragged to.
pub const MIN_HEIGHT: f32 = 120.;
/// The most height the panel is dragged to, as a share of the workspace column.
pub const MAX_SHARE: f32 = 0.7;

/// `height` kept between [`MIN_HEIGHT`] and [`MAX_SHARE`] of `column`, and within `room`, what the header, the notice,
/// the band and the job strip leave: the strip is never pushed out.
pub fn fitted(height: f32, column: f32, room: f32) -> f32 {
    height
        .clamp(MIN_HEIGHT, (column * MAX_SHARE).max(MIN_HEIGHT))
        .min(room)
}

#[derive(PartialEq)]
pub struct TerminalPanel {
    /// The height of the workspace column.
    pub column: State<f32>,
    /// The height the panel and the panes above it share.
    pub room: State<f32>,
}

impl Component for TerminalPanel {
    fn render(&self) -> impl IntoElement {
        let model = use_consume::<State<Model>>();
        let dragged = use_state(|| None::<f32>);
        let saved = model.read().state().terminal_height();
        let wanted =
            (*dragged.read()).unwrap_or(saved.map_or(START_HEIGHT, |height| height as f32));
        let shown = fitted(wanted, *self.column.read(), *self.room.read());
        let title = rect()
            .width(Size::fill())
            .height(Size::px(OBJETIVO_TACTIL))
            .padding((0., ESPACIO_8))
            .main_align(Alignment::Center)
            .child(
                label()
                    .text(strings::TERMINAL)
                    .max_lines(1)
                    .font_size(LETRA_85)
                    .color(theme::color(OSCURO.tinta)),
            );
        let body = rect().expanded().background(theme::color(OSCURO.fondo));
        rect()
            .a11y_alt(strings::TERMINAL_PANEL)
            .width(Size::fill())
            .height(Size::px(shown))
            .overflow(Overflow::Clip)
            .background(theme::color(OSCURO.superficie))
            .child(title)
            .child(body)
            .child(PanelHandle {
                shown,
                dragged,
                column: self.column,
                room: self.room,
            })
    }
}
