//! The `gvade` binary: opens the window of the library.
use freya::prelude::{LaunchConfig, launch};

fn main() {
    gvade::lang::set(gvade::lang::detect());
    launch(LaunchConfig::new().with_window(gvade::window()));
}
