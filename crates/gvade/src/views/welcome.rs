//! The welcome screen: a placeholder with the banner.

use freya::prelude::*;
use gvade_core::tokens::LETRA_150;

#[derive(PartialEq)]
pub struct Welcome;

impl Component for Welcome {
    fn render(&self) -> impl IntoElement {
        rect().expanded().center().child(
            label()
                .text(gvade_core::banner())
                .font_size(LETRA_150)
                .color(crate::theme::color(gvade_core::tokens::OSCURO.tinta)),
        )
    }
}
