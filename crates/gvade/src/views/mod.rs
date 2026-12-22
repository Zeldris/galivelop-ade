//! The views: one module per screen and per region of the workspace screen. A region reaches the model with
//! `use_consume::<State<Model>>()`; whatever it queues there runs on its own (see [`crate::use_model`]).

pub mod changes;
pub mod cleanup;
pub mod close_confirm;
pub mod dialog;
pub mod file_view;
pub mod git_actions;
pub mod github_dialog;
pub mod gpu_dialog;
pub mod header;
pub mod history;
pub mod job_strip;
pub mod keyboard;
pub mod merge_box;
pub mod new_session;
pub mod panel_handle;
pub mod providers_dialog;
pub mod pull_form;
pub mod pulls;
pub mod session_pane;
pub mod sidebar;
pub mod terminal_panel;
pub mod traces_dialog;
pub mod tree_handle;
pub mod tree_pane;
pub mod trust;
pub mod welcome;
mod widgets;
pub mod workflow_band;
pub mod workspace;

/// The branch or short sha of a workspace, or why it has none.
fn head_or_status(status: &crate::model::Status) -> String {
    use crate::model::Status;
    match status {
        Status::Ready(workspace) => crate::strings::head(&workspace.head),
        Status::Loading => crate::strings::LOADING().into(),
        Status::Missing => crate::strings::MISSING().into(),
        Status::Unverified(_) => crate::strings::UNVERIFIED().into(),
    }
}
