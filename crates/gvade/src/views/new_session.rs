//! The new-session dialog (T7 done-when 13, Q-195): agent, name and an optional first prompt, the base the session is
//! cut from and the notices of its creation. Enter creates, Esc cancels; a refused name says why here.

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OSCURO};

use super::widgets::{action, field};
use crate::model::Model;
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct NewSessionDialog;

impl Component for NewSessionDialog {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let Some(dialog) = model.read().new_session().cloned() else {
            return rect().into_element();
        };
        let mut name = use_state(String::new);
        // The suggestion arrives with the preview; the person's own typing is not overwritten.
        let mut seeded = use_state(|| false);
        if !dialog.pending() && !*seeded.peek() {
            if name.peek().is_empty() {
                name.set(dialog.suggested.clone());
            }
            seeded.set(true);
        }
        let prompt = use_state(String::new);
        let mut chosen = use_state(|| 0usize);
        let a11y_id = use_a11y();
        let agent = dialog
            .agents
            .get(*chosen.read())
            .or_else(|| dialog.agents.first())
            .cloned();
        let agent_id = agent.as_ref().map(|(id, _)| id.clone());
        let mut submit = move || {
            let Some(agent) = agent_id.clone() else {
                model.write().submit_new_session("", "", "");
                return;
            };
            let (name, prompt) = (name.peek().clone(), prompt.peek().clone());
            model.write().submit_new_session(&name, &agent, &prompt);
        };

        let mut choices = rect().horizontal().spacing(ESPACIO_8);
        for (index, (_, agent_name)) in dialog.agents.iter().enumerate() {
            choices = choices.child(action(*agent_name, move || chosen.set(index)));
        }
        let (mut on_name, mut on_prompt, on_create) =
            (submit.clone(), submit.clone(), submit.clone());
        let mut card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::NEW_SESSION_DIALOG())
            .width(Size::px(480.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                // While the trust dialog is open, its Esc is the one that acts.
                if event.key == Key::Named(NamedKey::Escape)
                    && model.peek().trust_dialog().is_none()
                {
                    model.write().close_new_session();
                }
            })
            .on_key_down(move |event: Event<KeyboardEventData>| {
                // Enter on a field submits through the field; here only when the dialog itself has the focus.
                if event.key == Key::Named(NamedKey::Enter) && a11y_id.is_focused() {
                    submit();
                }
            })
            .child(text(strings::NEW_SESSION_DIALOG(), LETRA_100, OSCURO.tinta))
            .child(choices)
            .child(text(
                &agent.map_or_else(
                    || strings::NO_AGENT().to_owned(),
                    |(_, name)| strings::session_agent(name),
                ),
                LETRA_90,
                OSCURO.tinta_2,
            ))
            .child(field(strings::SESSION_NAME_FIELD(), name, move |_| {
                on_name()
            }))
            .child(field(strings::SESSION_PROMPT_FIELD(), prompt, move |_| {
                on_prompt()
            }))
            .child(text(
                &strings::session_base(&dialog.base),
                LETRA_90,
                OSCURO.tinta_2,
            ));
        for notice in &dialog.notices {
            card = card.child(text(notice, LETRA_90, OSCURO.tinta));
        }
        if dialog.starting() {
            card = card.child(text(strings::STARTING_SESSION(), LETRA_90, OSCURO.tinta_2));
        }
        if let Some(error) = &dialog.error {
            card = card.child(text(error, LETRA_90, OSCURO.estado.fallido));
        }
        card = card.child(
            rect()
                .horizontal()
                .spacing(ESPACIO_8)
                .child(
                    action(strings::CREATE_SESSION(), on_create)
                        .disabled(dialog.starting() || dialog.pending()),
                )
                .child(action(strings::CANCEL(), move || {
                    model.write().close_new_session()
                })),
        );
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .expanded()
            .layer(Layer::Overlay)
            .center()
            .child(card)
            .into_element()
    }
}

fn text(text: &str, size: f32, ink: gvade_core::tokens::Rgba) -> Label {
    label()
        .text(text.to_owned())
        .font_size(size)
        .color(theme::color(ink))
}
