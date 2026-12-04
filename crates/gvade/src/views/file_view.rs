//! The file view (Q-93). The shell gives it its size and background.
//!
//! The hit area of the tree's resize handle lies over the first [`OBJETIVO_TACTIL`] pixels of width of this pane
//! (see [`super::tree_handle`]): put no control there, it could not be pressed.
//!
//! [`OBJETIVO_TACTIL`]: gvade_core::tokens::OBJETIVO_TACTIL

use freya::prelude::*;

use crate::strings;

#[derive(PartialEq)]
pub struct FileView;

impl Component for FileView {
    fn render(&self) -> impl IntoElement {
        rect()
            .expanded()
            .child(super::placeholder(strings::FILE_VIEW))
    }
}
