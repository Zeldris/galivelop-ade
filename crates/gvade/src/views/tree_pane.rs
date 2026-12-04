//! The tree pane (Q-93). The shell gives it its size and background.

use freya::prelude::*;

use crate::strings;

#[derive(PartialEq)]
pub struct TreePane;

impl Component for TreePane {
    fn render(&self) -> impl IntoElement {
        rect().expanded().child(super::placeholder(strings::TREE))
    }
}
