//! The layout shell of the workspace screen (Q-93, Q-100): the sidebar, then the header over the tree and the file
//! view. Each region is a wrapper named for assistive technology, which sizes, paints and clips what its module draws.

use freya::prelude::*;
use gvade_core::tokens::{
    BARRA_LATERAL_ANCHO, BARRA_LATERAL_CORTE_ANCHO, ESPACIO_56, OSCURO, Rgba,
};

use super::file_view::FileView;
use super::header::Header;
use super::sidebar::Sidebar;
use super::tree_handle::TreeHandle;
use super::tree_pane::TreePane;
use crate::{strings, theme};

#[derive(PartialEq)]
pub struct Workspace {
    /// The width of the tree pane, which the handle changes.
    pub tree_width: State<f32>,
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

        let sidebar = region(strings::SIDEBAR, OSCURO.superficie_2)
            .width(Size::px(sidebar_width))
            .height(Size::fill())
            .child(Sidebar { folded });
        let header = region(strings::HEADER, OSCURO.superficie)
            .width(Size::fill())
            .height(Size::px(ESPACIO_56))
            .child(Header);
        let tree = region(strings::TREE, OSCURO.superficie)
            .width(Size::px(*self.tree_width.read()))
            .height(Size::fill())
            .child(TreePane);
        let view = region(strings::FILE_VIEW, OSCURO.fondo)
            .expanded()
            .child(FileView);
        // The handle lies over the view, so that the tree and its scrollbar keep their whole width.
        let view_and_handle = rect().expanded().child(view).child(TreeHandle {
            width: self.tree_width,
        });
        let panes = rect()
            .expanded()
            .horizontal()
            .child(tree)
            .child(view_and_handle);

        rect()
            .expanded()
            .horizontal()
            .child(sidebar)
            .child(rect().expanded().child(header).child(panes))
    }
}

fn region(name: &'static str, background: Rgba) -> Rect {
    rect()
        .a11y_alt(name)
        .overflow(Overflow::Clip)
        .background(theme::color(background))
}
