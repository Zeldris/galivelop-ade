//! The workspaces sidebar (Q-93). The shell gives it its size and background.

use freya::prelude::*;

use crate::strings;

#[derive(PartialEq)]
pub struct Sidebar {
    /// The window is narrower than the breakpoint: the sidebar is a strip (Q-100).
    pub folded: bool,
}

impl Component for Sidebar {
    fn render(&self) -> impl IntoElement {
        // The strip has no room for the name.
        rect()
            .expanded()
            .maybe_child((!self.folded).then(|| super::placeholder(strings::SIDEBAR)))
    }
}
