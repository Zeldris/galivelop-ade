//! The GitHub dialog (T12 B2, Q-307, Q-319): what is wrong with GitHub for the workspace, each case with its own
//! text and next step, and the sign-in: the one-time code with Copy and Open browser, the git option and Cancel.

use freya::clipboard::Clipboard;
use freya::prelude::*;
use gvade_core::github::{AuthStatus, TokenSource};
use gvade_core::tokens::{ESPACIO_8, ESPACIO_12, ESPACIO_16, LETRA_90, LETRA_100, OSCURO};

use super::widgets::action;
use crate::github::Availability;
use crate::github_login::{DEVICE_URL, INSTALL_URL, Phase};
use crate::model::Model;
use crate::{strings, theme};

fn words(text: impl Into<String>, ink: gvade_core::tokens::Rgba) -> Label {
    label()
        .text(text.into())
        .font_size(LETRA_90)
        .color(theme::color(ink))
}

#[derive(PartialEq)]
pub struct GithubDialog;

impl Component for GithubDialog {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let read = model.read();
        let Some(dialog) = read.github_dialog() else {
            return rect().into_element();
        };
        let github = read.github();
        let mut body = rect().width(Size::fill()).spacing(ESPACIO_8);
        let availability = github.and_then(|github| github.availability());
        match &availability {
            None => body = body.child(words(strings::LOGIN_WAITING(), OSCURO.tinta_2)),
            Some(Availability::GhMissing) => {
                body = body
                    .child(words(strings::GH_MISSING_TEXT(), OSCURO.tinta))
                    .child(action(strings::GH_INSTALL(), || {
                        Platform::get().open_url(INSTALL_URL.to_owned())
                    }));
            }
            Some(Availability::NoRepo(why)) => {
                body = body
                    .child(words(strings::GH_NO_REPO_TEXT(), OSCURO.tinta))
                    .child(words(why.clone(), OSCURO.tinta_2));
            }
            Some(Availability::SignedOut) | Some(Availability::Ready) => {
                if let Some(AuthStatus::SignedIn(account)) =
                    github.and_then(|g| g.auth.data.as_ref())
                {
                    body = body.child(words(strings::gh_signed_in(&account.login), OSCURO.tinta));
                    if account.source == TokenSource::PlainFile {
                        body =
                            body.child(words(strings::LOGIN_PLAIN_FILE(), OSCURO.estado.fallido));
                    }
                } else {
                    body = body.child(words(strings::GH_SIGNED_OUT_TEXT(), OSCURO.tinta));
                }
                if let Some(why) = github.and_then(|g| g.pulls.error.as_ref())
                    && matches!(availability, Some(Availability::Ready))
                {
                    body = body.child(words(
                        format!("{} {why}", strings::GH_READ_FAILED()),
                        OSCURO.tinta_2,
                    ));
                }
                let running = dialog.login.as_ref().is_some_and(|login| login.running());
                if let Some(login) = &dialog.login {
                    match &login.phase {
                        Phase::Waiting => {
                            body = body.child(words(strings::LOGIN_WAITING(), OSCURO.tinta_2))
                        }
                        Phase::Code(code) => {
                            let copy = code.clone();
                            body = body
                                .child(words(strings::LOGIN_CODE(), OSCURO.tinta_2))
                                .child(
                                    label()
                                        .text(code.clone())
                                        .font_size(LETRA_100)
                                        .color(theme::color(OSCURO.tinta)),
                                )
                                .child(words(strings::LOGIN_STEPS(), OSCURO.tinta_2))
                                .child(
                                    rect()
                                        .horizontal()
                                        .spacing(ESPACIO_8)
                                        .child(action(strings::LOGIN_COPY(), move || {
                                            // There is nothing to do on a system with no clipboard.
                                            drop(Clipboard::set(copy.clone()))
                                        }))
                                        .child(action(strings::LOGIN_OPEN_BROWSER(), || {
                                            Platform::get().open_url(DEVICE_URL.to_owned())
                                        })),
                                );
                        }
                        Phase::Signed => {
                            body = body.child(words(strings::LOGIN_SIGNED(), OSCURO.tinta))
                        }
                        Phase::SignedNoGit(why) => {
                            body = body.child(words(
                                format!("{} {why}", strings::LOGIN_NO_GIT()),
                                OSCURO.estado.fallido,
                            ))
                        }
                        Phase::Failed(why) => {
                            body =
                                body.child(words(strings::login_failed(why), OSCURO.estado.fallido))
                        }
                    }
                }
                if !running {
                    let (text, name) = if dialog.git_option {
                        (strings::LOGIN_GIT_ON(), strings::LOGIN_GIT_NAME_ON())
                    } else {
                        (strings::LOGIN_GIT_OFF(), strings::LOGIN_GIT_NAME_OFF())
                    };
                    let signed_in = matches!(
                        github.and_then(|g| g.auth.data.as_ref()),
                        Some(AuthStatus::SignedIn(_))
                    );
                    if dialog.offers_sign_in(signed_in) {
                        body = body
                            .child(
                                action(text, move || model.write().toggle_login_git())
                                    .named(name.to_owned()),
                            )
                            .child(action(strings::GH_SIGN_IN(), move || {
                                model.write().start_login()
                            }));
                    }
                }
            }
        }
        let trusted = read
            .active()
            .and_then(|open| open.git.as_ref())
            .is_some_and(|git| git.trusted);
        if !trusted
            && matches!(
                availability,
                Some(Availability::Ready | Availability::SignedOut)
            )
        {
            body = body.child(words(strings::GH_UNTRUSTED_NOTE(), OSCURO.tinta_2));
        }
        let running = dialog.login.as_ref().is_some_and(|login| login.running());
        let a11y_id = use_a11y();
        let close = if running {
            action(strings::CANCEL(), move || model.write().cancel_login())
        } else {
            action(strings::CLOSE(), move || {
                model.write().close_github_dialog()
            })
        };
        let card = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_auto_focus(true)
            .a11y_alt(strings::GITHUB_DIALOG())
            .width(Size::px(520.))
            .padding(ESPACIO_16)
            .spacing(ESPACIO_12)
            .background(theme::color(OSCURO.superficie))
            .border(Border::new().fill(theme::color(OSCURO.filete)).width(1.))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    model.write().escape_github_dialog();
                }
            })
            .child(words(strings::GITHUB_DIALOG(), OSCURO.tinta).font_size(LETRA_100))
            .child(body)
            .child(close);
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
