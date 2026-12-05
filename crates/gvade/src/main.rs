//! The `gvade` binary: opens the window of the library.
use freya::prelude::{LaunchConfig, launch};

fn main() {
    launch(LaunchConfig::new().with_window(gvade::window()));
}
