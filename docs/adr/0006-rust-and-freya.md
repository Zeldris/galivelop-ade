# Rust and Freya, over a UI-free core

The ADE is written in Rust as one Cargo workspace with two crates: `gvade-core` holds the domain, sessions, ACP, git,
GitHub and settings, has no UI dependency and is tested without a display; `gvade` is the binary, only views and input,
on **Freya 0.5.4**. Chosen from T1's figures on the Steam Deck ([`docs/research/footprint.md`](../research/footprint.md)):
Freya idles at 60.4 MB and starts in 295 ms, under the 180 MB limit of Q-7 with room for the real panes, and it ships
first-party what the ADE lives on: a terminal with a PTY, a virtualized scroll view, a tree-sitter code editor, headless
UI testing and AccessKit. The core/UI split keeps the toolkit replaceable without touching the domain.

## Rules that come with it

- Freya is pinned to an exact version, `Cargo.lock` is committed and every build is `--locked`; no alpha or
  pre-release. Each toolkit upgrade is its own task that re-runs T1's measure script and must stay under the Q-7
  limits (Q-52).
- Rust 1.100.1, edition 2024, pinned in `rust-toolchain.toml` (Q-53). The release profile has `lto = "fat"`,
  `codegen-units = 1` and `strip = true`: the spike shell was 30.6 MB stripped against the 50 MB limit (Q-58).
- Skia comes prebuilt through rust-skia's default `binary-cache` (Q-62). Freya's `terminal-pty` is used inside a
  `TerminalPane` view of our own, with no VT abstraction in the core until a second backend is needed (Q-59), and
  with one patch: `vendor/freya-terminal` adds a palette setter ([`PATCH.md`](../../vendor/freya-terminal/PATCH.md),
  Q-292); the upstream issue is [freya-rs/freya#2716](https://github.com/freya-rs/freya/issues/2716). The GPU path (Skia) is the default (Q-60).
- Pane sizes come from a layout module of our own, computed from the window size, while Freya's `Size::flex`
  misbehaves (it did in 0.5.4); an upstream issue is posted only if the person approves it (Q-61).
- On the Deck the ADE is built and run inside the `gvade-build` box (its binaries need glibc 2.44, SteamOS has 2.43);
  binaries for the host come from CI on Ubuntu 24.04 (Q-56).
- Accepted on the Deck figures alone. Windows (Q-48, measured later on another machine) reopens this decision only if
  it breaks a Q-7 limit there: 180 MB idle, 1 s start, 50 MB binary (Q-57).

## Known risks

- **API churn:** 0.5 to 0.6 alpha already renames hooks and flips the scroll sign; the pin and the core/UI split
  contain it.
- **Small maintainer base**, against iced's larger community.
- **GPU drivers:** no software-rendering fallback is built; it becomes a task when a real machine needs it (Q-60).
- **Linux IME** is young in Freya (preedit fixes in 0.5.x and 0.6 alpha).

## Considered Options

- **iced 0.14:** 73.5 MB idle, 314 ms start, 18.2 MB stripped binary, a larger community; but the terminal is a
  third-party crate (`iced_term`), the text view needed a hand-made line window, there is no code editor of its own and
  no post-present hook.
- **Tauri 2:** 306.5 MB idle, over the limit before any app code (WebKitGTK's own processes take about 250 MB), 877 ms
  start, and stock SteamOS has no WebKitGTK, so it would have to be bundled.
