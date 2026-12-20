//! The `gvade` binary: opens the window of the library.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use freya::prelude::{LaunchConfig, launch};

fn main() {
    gvade::lang::set(gvade::lang::detect());
    launch(LaunchConfig::new().with_window(gvade::window()));
}
