//! The layout shell of the workspace screen (Q-93, Q-100): the sidebar, then the header over the tree and the file
//! view. Each region is a wrapper named for assistive technology, which sizes, paints and clips what its module draws.

use freya::prelude::*;
use gvade_core::tokens::{
    BARRA_LATERAL_ANCHO, BARRA_LATERAL_CORTE_ANCHO, ESPACIO_8, ESPACIO_56, LETRA_100, OSCURO, Rgba,
};

use super::changes::WorkspaceChanges;
use super::file_view::FileView;
use super::header::Header;
use super::job_strip::JobStrip;
use super::pulls::PullsView;
use super::session_pane::{SessionHeader, SessionPane};
use super::sidebar::Sidebar;
use super::terminal_panel::TerminalPanel;
use super::tree_handle::TreeHandle;
use super::tree_pane::TreePane;
use super::widgets::action;
use super::workflow_band::{WorkflowBand, is_shown};
use crate::model::{Model, Status};
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct Workspace {
    /// The width of the tree pane, which the handle changes.
    pub tree_width: State<f32>,
    /// Whether the person hid the tree pane (Ctrl+B).
    pub tree_hidden: State<bool>,
}

impl Component for Workspace {
    fn render(&self) -> impl IntoElement {
        let window = Platform::get().current_window();
        let folded = window.root_size.read().width < BARRA_LATERAL_CORTE_ANCHO;
        let sidebar_width = if folded {
            ESPACIO_56
        } else {
            BARRA_LATERAL_ANCHO
        };

        // The heights of the workspace column and of its part between the band and the job strip, which bound the
        // terminal panel.
        let mut column = use_state(|| 0.);
        let mut room = use_state(|| 0.);
        let model = use_consume::<State<Model>>();
        let terminal = model
            .read()
            .terminal_open()
            .then_some(TerminalPanel { column, room });
        // The tree pane is where a workspace that cannot be used says why and is closed: that is never hidden.
        let unusable = model.read().active().is_some_and(|session| {
            matches!(session.status, Status::Missing | Status::Unverified(_))
        });
        let show_band = is_shown(&model.read());
        let show_tree = unusable || !*self.tree_hidden.read();

        let sidebar = region(strings::SIDEBAR, OSCURO.superficie_2)
            .width(Size::px(sidebar_width))
            .height(Size::fill())
            .child(Sidebar { folded });
        let opened = model.read().opened_session().map(|open| open.id.clone());
        let header = region(strings::HEADER, OSCURO.superficie)
            .width(Size::fill())
            .height(Size::px(ESPACIO_56))
            .child(match &opened {
                Some(id) => SessionHeader { id: id.clone() }.into_element(),
                None => Header.into_element(),
            });
        let band = show_band.then(|| {
            region(strings::WORKFLOW_BAND, OSCURO.superficie_2)
                .width(Size::fill())
                .child(WorkflowBand)
        });
        let tree = show_tree.then(|| {
            region(strings::TREE, OSCURO.superficie)
                .key(1)
                .width(Size::px(*self.tree_width.read()))
                .height(Size::fill())
                .child(TreePane)
        });
        let changes_of = model.read().active().and_then(|open| {
            (open.changes_requested && matches!(open.status, Status::Ready(_)))
                .then(|| open.root.clone())
        });
        let pulls_open = model.read().pulls().is_some_and(|one| one.open)
            && model
                .read()
                .active()
                .is_some_and(|open| matches!(open.status, Status::Ready(_)));
        let view =
            region(strings::FILE_VIEW, OSCURO.fondo)
                .expanded()
                .child(match (opened, changes_of) {
                    (Some(_), _) => SessionPane.into_element(),
                    // Keyed by the workspace, as the Changes view is.
                    (None, _) if pulls_open => rect()
                        .expanded()
                        .a11y_alt(strings::PULLS_VIEW)
                        .key(format!(
                            "pulls {}",
                            model
                                .read()
                                .active()
                                .map(|open| open.root.display().to_string())
                                .unwrap_or_default()
                        ))
                        .child(PullsView)
                        .into_element(),
                    // Keyed by the workspace: another one's view reads its own changes, not the last one's.
                    (None, Some(root)) => rect()
                        .expanded()
                        .key(format!("workspace changes {}", root.display()))
                        .child(WorkspaceChanges { root })
                        .into_element(),
                    (None, None) => FileView.into_element(),
                });
        // The handle lies over the view, so that the tree and its scrollbar keep their whole width. The keys keep the
        // view as it is when the tree beside it comes and goes.
        let view_and_handle =
            rect()
                .key(2)
                .expanded()
                .child(view)
                .maybe_child(show_tree.then_some(TreeHandle {
                    width: self.tree_width,
                }));
        let panes = rect()
            .expanded()
            .horizontal()
            .maybe_child(tree)
            .child(view_and_handle);

        rect().expanded().horizontal().child(sidebar).child(
            rect()
                .expanded()
                .content(Content::Flex)
                .on_sized(move |event: Event<SizedEventData>| {
                    column.set_if_modified(event.area.height());
                })
                .child(header)
                .child(Notice)
                .maybe_child(band)
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .content(Content::Flex)
                        .on_sized(move |event: Event<SizedEventData>| {
                            room.set_if_modified(event.area.height());
                        })
                        .child(
                            rect()
                                .width(Size::fill())
                                .height(Size::flex(1.))
                                .child(panes),
                        )
                        .maybe_child(terminal),
                )
                .child(JobStrip),
        )
    }
}

/// The oldest notice, with the button that dismisses it and so shows the next; nothing when there is none.
#[derive(PartialEq)]
struct Notice;

impl Component for Notice {
    fn render(&self) -> impl IntoElement {
        let mut model = use_consume::<State<Model>>();
        let notice = model.read().notices().first().cloned();
        rect().width(Size::fill()).maybe_child(notice.map(|text| {
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(ESPACIO_8)
                .padding(ESPACIO_8)
                .background(theme::color(OSCURO.superficie_2))
                .child(
                    label()
                        .text(text)
                        .width(Size::flex(1.))
                        .max_lines(4)
                        .text_overflow(TextOverflow::Ellipsis)
                        .font_size(LETRA_100)
                        .color(theme::color(OSCURO.tinta)),
                )
                .child(action(strings::DISMISS, move || {
                    model.write().dismiss_notice(0)
                }))
        }))
    }
}

fn region(name: &'static str, background: Rgba) -> Rect {
    rect()
        .a11y_alt(name)
        .overflow(Overflow::Clip)
        .background(theme::color(background))
}
