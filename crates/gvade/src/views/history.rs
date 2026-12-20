//! The History tab of the session pane (T14 B6b): the repo's stored sessions, newest first, each with its spend; one
//! opens read-only. The store and the ledger are read off the UI thread.

use std::path::PathBuf;
use std::rc::Rc;

use freya::prelude::*;
use gvade_core::session::store::{SessionInfo, Store};
use gvade_core::tokens::{ESPACIO_4, ESPACIO_8, ESPACIO_12, LETRA_75, LETRA_85, OSCURO};

use super::widgets::{action, scrollbar};
use crate::sessions::{ReadOnlyView, newest_first, repo_id, spend_line, started_text};
use crate::{strings, theme};

type Listed = Vec<SessionInfo>;

fn line(content: String, size: f32, ink: gvade_core::tokens::Rgba) -> Label {
    label()
        .text(content)
        .width(Size::fill())
        .font_size(size)
        .color(theme::color(ink))
}

#[derive(PartialEq)]
pub struct HistoryTab {
    pub root: PathBuf,
}

impl Component for HistoryTab {
    fn render(&self) -> impl IntoElement {
        let mut listed = use_state(|| None::<Result<Rc<Listed>, String>>);
        let mut open = use_state(|| None::<Result<Rc<ReadOnlyView>, String>>);
        let mut wanted = use_state(String::new);
        let root = self.root.clone();
        use_hook(move || {
            spawn(async move {
                let read = blocking::unblock(move || {
                    let store = Store::in_data_dir().map_err(|e| e.to_string())?;
                    let mut list = store.list(&repo_id(&root)).map_err(|e| e.to_string())?;
                    newest_first(&mut list);
                    Ok::<_, String>(list)
                })
                .await;
                if let Some(mut slot) = listed.try_write() {
                    *slot = Some(read.map(Rc::new));
                }
            });
        });
        if let Some(shown) = &*open.read() {
            let back = action(strings::HISTORY_BACK(), move || open.set(None));
            return match shown {
                Err(reason) => rect()
                    .expanded()
                    .padding(ESPACIO_12)
                    .child(back)
                    .child(line(reason.clone(), LETRA_85, OSCURO.texto_3))
                    .into_element(),
                Ok(view) => {
                    let rows: Vec<Element> = view
                        .entries
                        .iter()
                        .map(super::session_pane::entry)
                        .collect();
                    let note = view
                        .skipped_note
                        .clone()
                        .map(|n| line(n, LETRA_75, OSCURO.estado.esperando));
                    rect()
                        .expanded()
                        .content(Content::Flex)
                        .padding(ESPACIO_8)
                        .spacing(ESPACIO_8)
                        .child(back)
                        .maybe_child(note)
                        .child(
                            rect().width(Size::fill()).height(Size::flex(1.)).child(
                                // brand: allowed, Freya's scroll with the brand's scrollbar
                                ScrollView::new()
                                    .scrollbar(scrollbar)
                                    .spacing(ESPACIO_8)
                                    .children(rows),
                            ),
                        )
                        .into_element()
                }
            };
        }
        let body = match &*listed.read() {
            None => line(
                strings::HISTORY_LOADING().to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Err(reason)) => line(
                strings::history_unreadable(reason),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Ok(all)) if all.is_empty() => line(
                strings::HISTORY_EMPTY().to_owned(),
                LETRA_85,
                OSCURO.texto_3,
            )
            .into_element(),
            Some(Ok(all)) => {
                let mut rows = rect().width(Size::fill()).spacing(ESPACIO_4);
                for info in all.iter() {
                    let spend = spend_line(info.tokens);
                    let text = format!("{}  {}  {spend}", started_text(info.started), info.id);
                    let (id, root) = (info.id.clone(), self.root.clone());
                    rows = rows.child(
                        rect()
                            .a11y_focusable(true)
                            .a11y_role(AccessibilityRole::Button)
                            .a11y_alt(strings::history_open(&info.id))
                            .padding((ESPACIO_4, ESPACIO_12))
                            .background(theme::color(OSCURO.superficie_2))
                            .on_press(move |_| {
                                let (id, root) = (id.clone(), root.clone());
                                *wanted.write() = id.clone();
                                spawn(async move {
                                    let asked = id.clone();
                                    let read = blocking::unblock(move || {
                                        let store =
                                            Store::in_data_dir().map_err(|e| e.to_string())?;
                                        let loaded = store
                                            .load(&repo_id(&root), &id)
                                            .map_err(|e| e.to_string())?;
                                        Ok::<_, String>(ReadOnlyView::new(&id, loaded))
                                    })
                                    .await;
                                    // A slower earlier click must not replace the one asked for last.
                                    if *wanted.peek() == asked
                                        && let Some(mut slot) = open.try_write()
                                    {
                                        *slot = Some(read.map(Rc::new));
                                    }
                                });
                            })
                            .child(line(text, LETRA_85, OSCURO.tinta)),
                    );
                }
                // brand: allowed, Freya scroll with the brand scrollbar
                ScrollView::new()
                    .scrollbar(scrollbar)
                    .child(rows)
                    .into_element()
            }
        };
        rect()
            .expanded()
            .padding(ESPACIO_8)
            .child(body)
            .into_element()
    }
}
