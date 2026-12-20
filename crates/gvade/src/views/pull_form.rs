//! The create form of the Pull requests view (T12 B4, Q-313 to Q-315): title, description, base and draft where the
//! detail is. What the person typed lives in the model, so a refusal, a failure and a switch of view keep it. With
//! commits not pushed Create is disabled saying how many, with Push beside it; an untrusted workspace offers the
//! trust dialog; a guard that asks is confirmed here.

use freya::prelude::*;
use gvade_core::github::create::{Refusal, refuse};
use gvade_core::tokens::{
    ESPACIO_1, ESPACIO_4, ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_85, LETRA_90, LETRA_100, OSCURO,
    Rgba,
};

use super::widgets::{action, field, scroll};
use crate::github_create::{Field, PrefillState};
use crate::model::{GitAction, Model};
use crate::{strings, theme};

fn words(text: impl Into<String>, size: f32, ink: Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(size)
        .color(theme::color(ink))
}

/// The three text fields, mounted once the prefill is in, so they start with it.
#[derive(PartialEq)]
struct Fields;

impl Component for Fields {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let start = |pick: fn(&crate::github_create::Form) -> String| {
            model.peek().create_form().map(pick).unwrap_or_default()
        };
        let title = use_state(|| start(|form| form.title.clone()));
        let body = use_state(|| start(|form| form.body.clone()));
        let base = use_state(|| start(|form| form.base.clone()));
        for (state, which) in [
            (title, Field::Title),
            (body, Field::Body),
            (base, Field::Base),
        ] {
            use_side_effect(move || {
                let typed = state.read().clone();
                let kept = model.peek().create_form().map(|form| match which {
                    Field::Title => form.title.clone(),
                    Field::Body => form.body.clone(),
                    Field::Base => form.base.clone(),
                });
                if kept.is_some_and(|kept| kept != typed) {
                    model.write().set_create_field(which, typed);
                }
            });
        }
        let draft = model.read().create_form().is_some_and(|form| form.draft);
        let creating = model
            .read()
            .create_form()
            .is_some_and(|form| form.creating());
        let lone = |label: &'static str, input: Field_| {
            rect()
                .width(Size::fill())
                .spacing(ESPACIO_4)
                .child(words(label, LETRA_90, OSCURO.tinta_2))
                .child(input)
        };
        rect()
            .width(Size::fill())
            .spacing(ESPACIO_12)
            .child(lone(
                strings::PULL_FORM_TITLE(),
                field(strings::PULL_FORM_TITLE(), title, |_| {}).disabled(creating),
            ))
            .child(lone(
                strings::PULL_FORM_BASE(),
                field(strings::PULL_FORM_BASE(), base, |_| {}).disabled(creating),
            ))
            .child(lone(
                strings::PULL_FORM_BODY(),
                field(strings::PULL_FORM_BODY(), body, |_| {})
                    .multiline(false, || {})
                    .disabled(creating),
            ))
            .child(
                action(strings::pull_form_draft(draft), move || {
                    model.write().toggle_create_draft()
                })
                .named(strings::PULL_FORM_DRAFT().to_owned())
                .disabled(creating),
            )
    }
}

type Field_ = super::widgets::Field;

/// What the form says of why Create waits: the text, and the button that helps (Push or Trust).
enum Help {
    None,
    Push,
    Trust,
}

#[derive(PartialEq)]
pub struct PullForm {
    pub narrow: bool,
}

impl Component for PullForm {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let form = read.create_form();
        let prefilled = form.is_some_and(|form| form.prefill == PrefillState::Done);
        let creating = form.is_some_and(|form| form.creating());
        let facts = read.create_facts();
        // What is known without a process refuses at once, with its reason, while the person types.
        let (why, help) = match (&facts, form) {
            (None, _) => (Some(strings::PULL_FORM_DETACHED().to_owned()), Help::None),
            (Some(facts), Some(form)) => match refuse(facts, &form.request()) {
                Some(Refusal::NotTrusted) => {
                    (Some(strings::PULL_FORM_UNTRUSTED().to_owned()), Help::Trust)
                }
                Some(Refusal::NotPushed) => {
                    (Some(strings::PULL_FORM_NOT_PUSHED().to_owned()), Help::Push)
                }
                Some(Refusal::Ahead { count }) => {
                    (Some(strings::pull_form_unpushed(count)), Help::Push)
                }
                Some(other) => (Some(other.to_string()), Help::None),
                None => (None, Help::None),
            },
            (Some(_), None) => (None, Help::None),
        };
        let git_busy = read
            .active()
            .is_some_and(|open| open.actions.running.is_some());
        let confirm = form.and_then(|form| form.confirm.clone());
        let failure = form.and_then(|form| form.failure.clone());
        drop(read);
        let mut top = rect()
            .width(Size::fill())
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(ESPACIO_8);
        if self.narrow {
            top = top.child(action(strings::PULL_FORM_BACK(), move || {
                model.write().close_create_form()
            }));
        }
        top = top.child(words(strings::PULL_NEW(), LETRA_100, OSCURO.tinta));
        let mut body = rect()
            .width(Size::fill())
            .spacing(ESPACIO_12)
            .padding(ESPACIO_16)
            .child(top);
        body = if prefilled {
            body.child(Fields)
        } else {
            body.child(words(
                strings::PULL_FORM_PREFILLING(),
                LETRA_90,
                OSCURO.tinta_2,
            ))
        };
        if let Some(why) = &why {
            body = body.child(words(why.clone(), LETRA_90, OSCURO.estado.fallido));
        }
        if let Some(failure) = &failure {
            body = body.child(words(
                strings::pull_form_failed(failure),
                LETRA_90,
                OSCURO.estado.fallido,
            ));
        }
        if creating {
            body = body.child(words(
                strings::PULL_FORM_CREATING(),
                LETRA_90,
                OSCURO.tinta_2,
            ));
        }
        if let Some(confirm) = &confirm {
            body = body
                .child(words(
                    strings::pull_form_guard_ask(&confirm.guard, &confirm.message),
                    LETRA_90,
                    OSCURO.tinta,
                ))
                .child(words(
                    strings::pull_form_command(&confirm.command),
                    LETRA_85,
                    OSCURO.tinta_2,
                ))
                .child(
                    rect()
                        .horizontal()
                        .spacing(ESPACIO_8)
                        .child(action(strings::PULL_FORM_CONFIRM(), move || {
                            model.write().confirm_create()
                        }))
                        .child(action(strings::PULL_FORM_CANCEL_CONFIRM(), move || {
                            model.write().decline_create()
                        })),
                );
        }
        let mut buttons = rect().horizontal().spacing(ESPACIO_8).child(
            action(strings::PULL_FORM_CREATE(), move || {
                model.write().create_pull()
            })
            .named(strings::PULL_FORM_CREATE_NAME().to_owned())
            .disabled(why.is_some() || creating || confirm.is_some() || !prefilled),
        );
        buttons = match help {
            Help::Push => buttons.child(
                action(strings::PULL_FORM_PUSH(), move || {
                    model.write().run_git(GitAction::Push)
                })
                .named(strings::PULL_FORM_PUSH_NAME().to_owned())
                .disabled(git_busy),
            ),
            Help::Trust => buttons.child(
                action(strings::PULL_FORM_TRUST(), move || {
                    model.write().ask_git_trust()
                })
                .named(strings::PULL_FORM_TRUST_NAME().to_owned()),
            ),
            Help::None => buttons,
        };
        body = body.child(buttons);
        rect()
            .a11y_alt(strings::PULL_FORM())
            .width(if self.narrow {
                Size::fill()
            } else {
                Size::flex(9.)
            })
            .overflow(Overflow::Clip)
            .height(Size::fill())
            .border(
                Border::new()
                    .fill(theme::color(OSCURO.filete))
                    .width(ESPACIO_1),
            )
            .child(scroll(body))
    }
}
