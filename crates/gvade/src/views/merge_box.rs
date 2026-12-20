//! The merge box of an ended session (T11 done-when 17, Q-269): the merge commit's message, the Merge button and, when
//! the core refuses, its reason. Shown in the cleanup view and in the pane of an ended session. The merge is a git job
//! of the workspace, so the job strip says how it went and offers Undo merge. In an untrusted workspace it takes
//! nothing and says to trust the repo first, with the button of the trust dialog. When the core refuses because the
//! metrics ledger is the only uncommitted path, the box offers to commit it (the person presses Merge again).

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_8, ESPACIO_12, LETRA_85, OSCURO};

use super::widgets::{action, field};
use crate::model::{GitAction, Model};
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct MergeBox {
    pub id: String,
    pub name: String,
}

impl Component for MergeBox {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let id = self.id.clone();
        let value = use_state(|| model.peek().merge_prefill(&id));
        let read = model.read();
        let Some(open) = read.active() else {
            return rect().into_element();
        };
        let trusted = open.git.as_ref().is_some_and(|git| git.trusted);
        let running = open.actions.running.is_some();
        // Said on the box of the session it was for, in words, whatever the colour.
        let said = open
            .actions
            .result
            .as_ref()
            .filter(|result| {
                result.failure.is_some()
                    && matches!(&result.action, Some(GitAction::MergeSession { id: it, .. } | GitAction::CommitLedger { id: it }) if *it == self.id)
            })
            .map(strings::git_result);
        let offer = read.ledger_offer() == Some(self.id.as_str());
        drop(read);
        let blocked = !trusted || running;
        let mut now = {
            let id = self.id.clone();
            move |message: String| model.write().merge_session(&id, message)
        };
        let submit = now.clone();
        let button = action(strings::MERGE_SESSION(), move || now(value.read().clone()))
            .named(strings::merge_now_named(&self.name))
            .disabled(blocked);
        let ledger = offer.then(|| {
            let id = self.id.clone();
            action(strings::COMMIT_LEDGER(), move || {
                model.write().commit_ledger(&id)
            })
            .named(strings::commit_ledger_named(&self.name))
            .disabled(blocked)
        });
        rect()
            .a11y_alt(strings::merge_box_named(&self.name))
            .width(Size::fill())
            .spacing(ESPACIO_8)
            .padding(ESPACIO_8)
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .child(
                field(strings::MERGE_MESSAGE(), value, submit)
                    .multiline(blocked, || {})
                    .disabled(!trusted),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(ESPACIO_12)
                    .child(button)
                    .maybe_child(ledger)
                    .maybe_child((!trusted).then(|| {
                        action(strings::TRUST_REPO(), move || model.write().ask_git_trust())
                    }))
                    .maybe_child(
                        (!trusted).then(|| line(strings::TRUST_FIRST().to_owned(), false)),
                    ),
            )
            .maybe_child(said.map(|text| line(text, true)))
            .into_element()
    }
}

fn line(text: String, failed: bool) -> Label {
    label()
        .text(text)
        .font_size(LETRA_85)
        .color(theme::color(if failed {
            OSCURO.estado.fallido
        } else {
            OSCURO.tinta_2
        }))
}
