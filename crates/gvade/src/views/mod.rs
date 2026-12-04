//! The views: one module per screen and per region of the workspace screen. A region reaches the model with
//! `use_consume::<State<Model>>()`; whatever it queues there runs on its own (see [`crate::use_model`]).

use freya::prelude::*;
use gvade_core::tokens::{ESPACIO_12, LETRA_80, OSCURO};

use crate::theme;

pub mod dialog;
pub mod file_view;
pub mod header;
pub mod sidebar;
pub mod tree_handle;
pub mod tree_pane;
pub mod welcome;
mod widgets;
pub mod workspace;

/// The name a pane shows until its contents are written.
/// The branch or short sha of a workspace, or why it has none.
fn head_or_status(status: &crate::model::Status) -> String {
    use crate::model::Status;
    match status {
        Status::Ready(workspace) => crate::strings::head(&workspace.head),
        Status::Loading => crate::strings::LOADING.into(),
        Status::Missing => crate::strings::MISSING.into(),
        Status::Unverified(_) => crate::strings::UNVERIFIED.into(),
    }
}

fn placeholder(name: &str) -> impl IntoElement {
    rect().padding(ESPACIO_12).child(
        label()
            .text(name.to_owned())
            .font_size(LETRA_80)
            .color(theme::color(OSCURO.tinta_2)),
    )
}
