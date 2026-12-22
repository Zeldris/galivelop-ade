//! The GPU view (T18): who holds the GPU and the other resources, and who waits, as `gvrun` reports it.

use freya::prelude::*;
use gvade_core::gpu::{GpuState, Hold, Status};
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OBJETIVO_TACTIL, OSCURO,
    Rgba,
};

use super::widgets::{action, scrollbar};
use crate::model::Model;
use crate::{strings, theme};

fn words(text: impl Into<String>, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(LETRA_90)
        .color(theme::color(ink))
}

/// A titled list; nothing when it has no lines.
fn section(title: impl Into<String>, lines: Vec<String>) -> Option<Rect> {
    (!lines.is_empty()).then(|| {
        lines.into_iter().fold(
            rect()
                .width(Size::fill())
                .spacing(ESPACIO_4)
                .child(words(title, OSCURO.tinta)),
            |section, line| section.child(words(line, OSCURO.tinta_2)),
        )
    })
}

fn report(status: &Status) -> Rect {
    let (line, warning) = match status.held() {
        Hold::Free => (strings::GPU_FREE(), None),
        Hold::Held => (
            strings::GPU_HELD(),
            Some(strings::gpu_held_warning(&status.gpu.holder)),
        ),
        Hold::Unknown => (strings::GPU_UNKNOWN(), None),
    };
    let mut body = rect()
        .width(Size::fill())
        .spacing(ESPACIO_12)
        .child(
            rect()
                .width(Size::fill())
                .spacing(ESPACIO_4)
                .child(words(line, OSCURO.tinta))
                .maybe_child(warning.map(|text| words(text, OSCURO.estado.fallido))),
        )
        .maybe_child(section(
            strings::GPU_WAITING(),
            status.gpu.waits.iter().map(strings::gpu_wait).collect(),
        ));
    for resource in &status.resources {
        let slots = resource.slots.iter().map(|slot| {
            let state = match (slot.busy, &slot.holder) {
                (Some(false), _) => strings::GPU_SLOT_FREE().to_owned(),
                (Some(true), holder) => strings::gpu_holder(&holder.clone().unwrap_or_default()),
                (None, _) => strings::GPU_SLOT_UNKNOWN().to_owned(),
            };
            strings::gpu_slot(slot.slot, &state)
        });
        let lines = slots
            .chain(resource.waits.iter().map(strings::gpu_waiting))
            .collect();
        body = body.maybe_child(section(
            strings::gpu_resource(&resource.name, resource.capacity),
            lines,
        ));
    }
    let apps = status
        .apps
        .iter()
        .flat_map(|app| {
            let queue = app
                .queue
                .as_ref()
                .filter(|queue| !queue.counts.is_empty())
                .map(|queue| strings::gpu_queue(&queue.counts));
            [
                Some(strings::gpu_app(app.app.as_deref(), &app.roles, app.port)),
                queue,
            ]
        })
        .flatten()
        .collect();
    body.maybe_child(section(strings::GPU_APPS(), apps))
        .maybe_child(section(
            strings::GPU_OLLAMA_MODELS(),
            status.ollama.loaded.clone(),
        ))
        .maybe_child(section(
            strings::GPU_WARNINGS(),
            status.warnings.iter().map(strings::gpu_warning).collect(),
        ))
}

fn state(state: Option<&GpuState>) -> Element {
    let line = match state {
        None => strings::GPU_CHECKING().to_owned(),
        Some(GpuState::NotInstalled) => strings::GPU_NOT_INSTALLED().to_owned(),
        Some(GpuState::Unsupported) => strings::GPU_UNSUPPORTED().to_owned(),
        Some(GpuState::Unreadable(why)) => strings::gpu_unreadable(why),
        Some(GpuState::Read(status)) => {
            // brand: allowed, Freya's scroll with a scrollbar of our own, as tall as its content up to a cap
            return ScrollView::new()
                .scrollbar(scrollbar)
                .height(Size::Inner)
                .max_height(Size::px(OBJETIVO_TACTIL * 10.))
                .child(report(status))
                .into_element();
        }
    };
    words(line, OSCURO.tinta_2).into_element()
}

#[derive(PartialEq)]
pub struct GpuDialog;

impl Component for GpuDialog {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let read = model.read();
        let Some(view) = read.gpu() else {
            return rect().into_element();
        };
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::GPU_TITLE())
            .width(Size::px(520.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().close_gpu();
                }
            })
            .child(words(strings::GPU_TITLE(), OSCURO.tinta).font_size(LETRA_100))
            .child(state(view.state.as_ref()))
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .child(action(strings::PROVIDERS_REFRESH(), move || {
                        model.write().refresh_gpu()
                    }))
                    .child(action(strings::CLOSE(), move || model.write().close_gpu())),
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
