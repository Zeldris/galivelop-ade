//! The workspace header (Q-95), over the tree and the file view. The shell gives it its size and background.

use freya::prelude::*;

use crate::strings;

#[derive(PartialEq)]
pub struct Header;

impl Component for Header {
    fn render(&self) -> impl IntoElement {
        rect().expanded().child(super::placeholder(strings::HEADER))
    }
}
