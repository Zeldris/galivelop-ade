# Pending

What is still open; the log only points here. Add and remove items in this file.

## Pending

- T1 Windows figures: the person runs the `measure` script of `spike/t1-footprint` on another machine with Windows (Q-48); not blocking T2, the MVP is Linux.
- T16: pin the release runner to `ubuntu-24.04` (not `ubuntu-latest`) so host binaries keep glibc at or below SteamOS's 2.43 (ADR 0006).
- T16: `#![windows_subsystem = "windows"]` in `crates/gvade/src/main.rs` for release builds, else Windows opens a console behind the app.
- `install`/`setup` in `.claude/gw.json` are empty: a cloud session with no cargo and no box fails at `tools/cargo.sh`; add a rustup install there when the project is worked from the cloud.
