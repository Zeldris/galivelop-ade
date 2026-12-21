//! The local providers view (T20): what Ollama and `llama-server` say of themselves, the models they have loaded and
//! whether their context is enough for a session.

use freya::prelude::*;
use gvade_core::providers::{ContextVerdict, LoadedModel, ProviderState, SESSION_CONTEXT};
use gvade_core::tokens::{
    ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OSCURO, Rgba,
};

use super::widgets::action;
use crate::model::Model;
use crate::{strings, theme};

fn words(text: impl Into<String>, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(LETRA_90)
        .color(theme::color(ink))
}

fn loaded(model: &LoadedModel) -> Rect {
    let name = model
        .name
        .clone()
        .unwrap_or_else(|| strings::MODEL_UNNAMED().to_owned());
    let context = model.context.map_or_else(
        || strings::CONTEXT_UNKNOWN().to_owned(),
        strings::model_context,
    );
    let warning = (model.verdict() == ContextVerdict::Short).then(|| {
        words(
            strings::context_short(SESSION_CONTEXT),
            OSCURO.estado.fallido,
        )
    });
    rect()
        .width(Size::fill())
        .padding((0., ESPACIO_8))
        .spacing(ESPACIO_4)
        .child(words(name, OSCURO.tinta))
        .child(words(context, OSCURO.tinta_2))
        .maybe_child(warning)
        .child(words(
            strings::model_memory(model.memory, model.gpu_memory),
            OSCURO.tinta_2,
        ))
}

fn provider(name: &'static str, state: Option<&ProviderState>) -> Rect {
    let mut section = rect()
        .width(Size::fill())
        .spacing(ESPACIO_4)
        .child(words(name, OSCURO.tinta).font_size(LETRA_100));
    let line = match state {
        None => strings::PROVIDER_CHECKING().to_owned(),
        Some(ProviderState::NotRunning) => strings::PROVIDER_NOT_RUNNING().to_owned(),
        Some(ProviderState::Loading) => strings::PROVIDER_LOADING().to_owned(),
        Some(ProviderState::Unreadable(why)) => strings::provider_unreadable(*why),
        Some(ProviderState::Running { version, .. }) => {
            strings::provider_running(version.as_deref())
        }
    };
    section = section.child(words(line, OSCURO.tinta_2));
    if let Some(ProviderState::Running { models, .. }) = state {
        if models.is_empty() {
            section = section.child(words(strings::PROVIDER_NO_MODEL(), OSCURO.tinta_2));
        }
        for model in models {
            section = section.child(loaded(model));
        }
    }
    section
}

#[derive(PartialEq)]
pub struct ProvidersDialog;

impl Component for ProvidersDialog {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let a11y_id = use_a11y();
        let read = model.read();
        let Some(view) = read.providers() else {
            return rect().into_element();
        };
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::PROVIDERS_TITLE())
            .width(Size::px(520.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().close_providers();
                }
            })
            .child(words(strings::PROVIDERS_TITLE(), OSCURO.tinta).font_size(LETRA_100))
            .child(provider("Ollama", view.ollama.as_ref()))
            .child(provider("llama-server", view.llama_server.as_ref()))
            .child(
                rect()
                    .horizontal()
                    .spacing(ESPACIO_8)
                    .child(action(strings::PROVIDERS_REFRESH(), move || {
                        model.write().refresh_providers()
                    }))
                    .child(action(strings::CLOSE(), move || {
                        model.write().close_providers()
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
