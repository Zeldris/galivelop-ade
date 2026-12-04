# UI / rendering stack research for galivelop-ade

Status: research input only, no decision. Collected 2026-12-04 from primary sources (official sites, GitHub repos, docs.rs, release pages).
Convention: "unverified" = no primary source found in this pass. A claim without a URL was not found and is marked as such.
Note: GitHub release pages show day and month without a year; the year for Freya 0.5 (2026) comes from https://freyaui.dev.

## 0. Requirements recap (from the brief)

- Very light and local-first desktop app that drives agent CLIs, local models (Ollama, llama.cpp), APIs and GitHub.
- Linux first (including Steam Deck: 1280x800, gamepad), then Windows, macOS later.
- Needs a terminal fallback to run CLIs, plus text-heavy views (chat, diffs, code, logs).

## 1. Freya

### What it is
- "Cross-platform native GUI library for Rust", MIT licensed, about 3.5k stars. Source: https://github.com/marc2332/freya
- Rendering: Skia (via rust-skia) with "Vulkan, OpenGL, Metal, and software backends". Source: https://freyaui.dev
- Not Dioxus anymore: versions 0.1-0.3 were built on Dioxus core crates; from 0.4 it has its own reactive core, "partially inspired by Dioxus". Source: https://github.com/marc2332/freya
- Windowing: a `winit` feature and a `gpu` feature (default) exist; `accessibility` flag "enables the AccessKit accessibility backend for winit", on by default. Source: https://docs.rs/freya/latest/freya/
- Layout engine named Torin, per the 0.6 alpha release notes (`Torin`-related changes). Source: https://github.com/marc2332/freya/releases (the freyaui.dev home page does not mention Torin).
- HTML/CSS rendering is provided by Blitz (a feature, not the main UI model). Source: https://freyaui.dev

### Maturity, version, cadence
- Stable line 0.5 (0.5.0 announced 2026-11-06 on https://freyaui.dev; 0.5.4 marked Latest). Pre-release 0.6.0-alpha.3 on 29 Nov. Source: https://github.com/marc2332/freya/releases
- Cadence: 0.5.0 (5 Nov) to 0.5.4 (22 Nov) plus three 0.6 alphas in under four weeks. Fast, and API-shifting: 0.6 alpha renames hooks (`use_side_effect_value` to `use_derived`), renames renderer messages, flips scroll sign. Source: https://github.com/marc2332/freya/releases
- Core went 0.1-0.3 (Dioxus) to 0.4 (own core) to 0.5 (terminal backend swapped) to 0.6 alpha: expect continuing breakage. Inference from the sources above.
- Repo uses git submodules (examples fail without `--recurse-submodules`); `windows-gnu` users may hit compile errors. Source: https://github.com/marc2332/freya

### Platforms
- Linux, Windows, macOS, Android, Web. Source: https://freyaui.dev
- Steam Deck / gamepad: nothing found in Freya docs. Unverified. Keyboard navigation and focus management are listed. Source: https://freyaui.dev

### Accessibility
- AccessKit integration, roles and labels, keyboard navigation, focus management. Source: https://freyaui.dev
- 0.6 alpha.2 switched winit backend to `accesskit_xplat`; alpha.1 builds the a11y tree lazily. Source: https://github.com/marc2332/freya/releases
- AccessKit itself targets Windows UI Automation, macOS NSAccessibility, Linux AT-SPI (over D-Bus), plus Android/iOS adapters. Source: https://github.com/AccessKit/accesskit

### Text rendering / IME
- Rich text editing with selection and shortcuts, text inputs. Source: https://github.com/marc2332/freya
- IME: no statement in README or docs.rs front page. Release notes show IME preedit caret fixes in 0.6 alpha.3 and Korean/Unicode cursor fixes in 0.5.1-0.5.4, so IME exists but is young. Source: https://github.com/marc2332/freya/releases. Coverage on Linux (Wayland/X11, IBus/Fcitx) is unverified.

### Theming
- Shared colors and typography, custom themes, runtime switching. Source: https://freyaui.dev
- Material Design style components available. Source: https://github.com/marc2332/freya

### Components
- Buttons, inputs, calendars, sliders, switches, color pickers, virtual lists / `VirtualScrollView`, docking panels, drag and drop, charts (Plotters), Lucide icons, Fluent i18n, markdown viewer, routing, global state (`freya-radio`), multiple windows, system tray, headless testing, devtools. Sources: https://freyaui.dev, https://github.com/marc2332/freya

### Terminal and code-view components
- Embeddable terminal with PTY (`terminal-pty` feature). Source: https://github.com/marc2332/freya, https://docs.rs/freya/latest/freya/
- Terminal backend moved from `alacritty_terminal` to `rio-vt` in 0.5.0; 0.6 alpha.1 adds more flexible terminal event hooks. Source: https://github.com/marc2332/freya/releases
- Code editor (`code-editor` feature): rope-based buffer with tree-sitter highlighting. Source: https://github.com/marc2332/freya

### Binary size / RAM
- Not published in README, home page or docs.rs front page. Unverified. Needs a local measurement (Skia is a large native dependency; that is general knowledge, unverified for Freya).
- Release notes mention perf work (incremental layout, paint fast paths, coalesced mouse events) and updated benchmarks, without numbers. Source: https://github.com/marc2332/freya/releases

### Ideas worth copying from Freya
- Terminal, code editor and docking panels as first-party opt-in features behind Cargo flags (`terminal-pty`, `code-editor`): matches the ADE's core needs.
- Headless testing and devtools for the UI tree: lets the ADE test UI without a display (useful in CI and for agents).
- Lazily built accessibility tree and incremental layout, to keep idle cost low.
- Feature-flag modularity (`tray`, `router`, `i18n`, ...) as a way to keep the binary small.

## 2. wgpu

### What it is
- "A safe and portable graphics library for Rust based on the WebGPU API", for general graphics and compute. It is not a UI toolkit: no widgets, layout, text shaping or input. Source: https://wgpu.rs, https://github.com/gfx-rs/wgpu
- Licence: Apache-2.0 and MIT. Release line shown as v30; MSRV 1.87 for core crates. Source: https://github.com/gfx-rs/wgpu
- WGSL shaders are translated by Naga to each backend's language. Source: https://github.com/gfx-rs/wgpu

### Backends per platform (from the README table)
| API | Windows | Linux/Android | macOS/iOS | Web |
|---|---|---|---|---|
| Vulkan | first-class | first-class | via MoltenVK | - |
| Metal | - | - | first-class | - |
| DX12 | first-class | - | - | - |
| OpenGL | GL 3.3+ (downlevel) or ANGLE | GL ES 3.0+ (downlevel) | via ANGLE | WebGL2 |
| WebGPU | - | - | - | first-class |
Source: https://github.com/gfx-rs/wgpu

Steam Deck: runs Linux and its GPU driver exposes Vulkan; this is expected to be the wgpu Vulkan path, but I did not verify it against a primary source.

### Who uses it
- Core of WebGPU in Firefox, Servo and Deno. Source: https://github.com/gfx-rs/wgpu
- Zed's GPUI: PR #46758 removed Blade and reimplemented the Linux renderer on wgpu (commit dated 2026-02-13); macOS keeps Metal. Source: https://git.secluded.site/zed/commit/af8ea0d6c26192c45f44f473c0d4a7d6f72ed018 (mirror of the Zed commit; the same repo README does not mention backends: https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md).
- iced (`iced_wgpu`): https://github.com/iced-rs/iced. Xilem/Masonry via Vello: https://github.com/linebender/xilem. Dioxus's Blitz is described as WGPU-based: https://dioxuslabs.com/learn/0.7/. Bevy: not checked in this pass (unverified here).
- Freya does NOT use wgpu; it uses Skia. Source: https://freyaui.dev

### Building UI directly on wgpu vs through a toolkit
- Direct on wgpu you must supply: windowing (winit), text shaping and glyph atlas, font fallback, IME, accessibility (AccessKit), layout, hit-testing, scrolling, clipboard, and a 2D vector renderer. This is the work that GPUI, iced, Xilem/Vello and egui already carry. Inference from the scope described at https://wgpu.rs.
- Memory trade-off: a write-up of the GPUI migration reports an empty wgpu window used roughly 100 MB versus about 10 MB with Blade, though real Zed content later showed comparable memory. Source: https://news.lavx.hu/article/zed-editor-replaces-blade-with-wgpu-for-linux-rendering (secondary source; numbers unverified against Zed's PR discussion).
- A GPU renderer has a nonzero idle-RAM floor and a driver dependency; tiny-skia (iced) or Skia software (Freya) paths exist for fallback.
- Takeaway: wgpu is a candidate renderer for a toolkit, not an alternative to one, unless the team wants to own a UI engine.

## 3. Alternatives

| Toolkit | Rendering | Maturity (as stated) | Accessibility | Text / IME | Light-footprint data |
|---|---|---|---|---|---|
| Freya | Skia (Vulkan/GL/Metal/software) | 0.5 stable, 0.6 alpha, own core since 0.4 | AccessKit, default on | own editor, IME fixes in progress | none published |
| GPUI (Zed) | Metal on macOS; wgpu on Linux since Feb 2026; Windows uses Win32 + DirectWrite | "still pre-1.0... frequent breaking changes", needs latest stable Rust | an accessibility doc exists in the crate (contents not read) | DirectWrite on Windows; others not stated | none published |
| iced | `iced_wgpu` (Vulkan/Metal/DX12) and `iced_tiny_skia` software fallback | "currently experimental software"; MIT | not mentioned in README | not mentioned in README | none published |
| Slint | GPU, framebuffer, line-by-line, DMA2D depending on target | commercial-backed; GPL / royalty-free / commercial licences | not mentioned on home page | not stated | claims runtime "fits in less than 300KiB RAM" (embedded target) |
| egui | any engine that draws textured triangles; `egui_glow`, `egui-wgpu` | "work in progress", breaking changes each release; MIT/Apache | AccessKit optional, default in `eframe`; none on web | IME only credited in README; non-Latin needs your own font | full relayout each frame, typical 1-2 ms/frame |
| Makepad | own GPU renderer: WebGL, Metal, DX11, OpenGL | MIT, ~7.6k stars, `work` branch is fast-moving | not mentioned | not mentioned | no numbers; wasm size options only |
| Xilem / Masonry / Vello | Vello on wgpu | "experimental Rust architecture"; Apache-2.0 | AccessKit dependency | Parley + Fontique; IME not mentioned | none published |
| Tauri 2 | OS webview via WRY | mature, MIT/Apache-2.0 | whatever the webview provides | webview text/IME | "very small", no numbers; Linux uses WebKitGTK |
| Dioxus 0.7 desktop | not stated on the page I read (Blitz is described as a WGPU-based HTML/CSS renderer) | 0.7.0 stable | not stated | not stated | none |

Sources:
- Freya: https://github.com/marc2332/freya, https://freyaui.dev
- GPUI: https://github.com/zed-industries/zed/tree/main/crates/gpui, https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md
- iced: https://github.com/iced-rs/iced
- Slint: https://slint.dev/
- egui: https://github.com/emilk/egui
- Makepad: https://github.com/makepad/makepad
- Xilem: https://github.com/linebender/xilem
- Tauri: https://v2.tauri.app/concept/architecture/, https://v2.tauri.app/reference/webview-versions/ (Linux webview version depends on the distro's `webkit2gtk` package)
- Dioxus: https://dioxuslabs.com/learn/0.7/

Per-toolkit notes:
- COSMIC: the cosmic-epoch repo lists `libcosmic` as its toolkit and says COSMIC is a work in progress with no backwards-compatibility guarantees (https://github.com/pop-os/cosmic-epoch). That libcosmic is iced-based is not stated there: unverified here.
- Slint: the page does not name its renderers; femtovg/Skia/software names are unverified from this source.
- Tauri: a webview gives the best text, IME, accessibility and a mature ecosystem (xterm.js, CodeMirror/Monaco) but adds a second runtime (web stack) and on Linux depends on the distro's WebKitGTK. Idle RAM and binary size: no figures published in the pages read. Unverified.
- Typical idle RAM and binary size: no toolkit above publishes comparable numbers in the sources read. Only Slint's embedded claim and Zed's wgpu memory discussion exist. A local benchmark (hello-window and terminal-plus-editor on the Deck) is the only reliable way to get them.
- Terminal embedding per toolkit:
  - Freya: built in (`terminal-pty`, rio-vt backend).
  - GPUI: Zed's own terminal uses alacritty_terminal. Not verified in a primary source in this pass; check the Zed repo (`crates/terminal`).
  - iced, egui, Slint, Makepad, Xilem: no built-in terminal found in the sources read; you would embed a terminal library and draw its cell grid yourself.
  - Tauri / Dioxus webview: xterm.js route (not researched here).

## 4. Terminal emulation libraries

| Library | What it is | Licence | Notes |
|---|---|---|---|
| `alacritty_terminal` | Library for writing terminal emulators: `Grid`, `Term`, event loop doing PTY I/O, `tty`, `selection`, `vi_mode`; re-exports `vte` 0.15.0; docs.rs shows version 0.26.0 | Apache-2.0 (LICENSE-APACHE in dir; text not read) | Source: https://docs.rs/alacritty_terminal/latest/alacritty_terminal/ and https://github.com/alacritty/alacritty/tree/master/alacritty_terminal. Stability guarantees not read: unverified. Freya used it before 0.5. |
| `vte` | Parser only (Paul Williams state machine); you implement `Perform`; gives no terminal state | Apache-2.0 / MIT | https://github.com/alacritty/vte. `no_std` support unverified. |
| WezTerm `term` / `termwiz` | Terminal model crates live in the wezterm repo; whether they are meant as published libraries is not stated in the README. Maintainer calls it a "spare time project". | licence file not read | https://github.com/wezterm/wezterm. Treat as unverified for library reuse. |
| `rio-vt` (Rio terminal) | Rio's VT engine; release notes say it "now exposes its VT parser and the Perform trait". Freya adopted it in 0.5. | repo is MIT (per-crate terms unconfirmed) | https://github.com/raphamorim/rio, https://newreleases.io/project/github/raphamorim/rio/release/v0.5.3, https://github.com/marc2332/freya/releases |
| `libghostty-vt` | Parses sequences and keeps terminal state; C and Zig API; macOS, Linux, Windows, WASM; functionality "extremely stable" but API signatures "still in flux"; Ghostty repo is MIT | MIT | https://github.com/ghostty-org/ghostty. Rust bindings: not mentioned there (unverified). Adds a Zig/C build dependency. |

Reading: for an ADE the terminal is a fallback pane. A state-machine library (alacritty_terminal, rio-vt, libghostty-vt) plus a PTY plus own cell-grid drawing is the common path; the toolkit decides how much of this you get free (Freya yes, others no).

## 5. Ideas for the ADE (not a decision)

1. Make agent sessions structured first (messages, tool calls, diffs, approvals as native views) and treat the terminal as a per-session fallback pane. Keeps the terminal library choice swappable.
2. Put the terminal behind an internal trait (feed bytes, read grid, resize, selection) so alacritty_terminal, rio-vt or libghostty-vt can be swapped as they evolve.
3. Keep UI and engine separate: a headless core (sessions, agents, model connectors, GitHub) with a thin UI process or crate. Allows swapping the toolkit and testing headless (Freya's headless testing is a model).
4. Copy Freya's opt-in features and devtools; copy GPUI/iced's pattern of a software fallback renderer for weak or broken GPU drivers (iced_tiny_skia, Freya software backend).
5. Design for the Deck early: 1280x800 layout, larger hit targets, focus-ring-first navigation (keyboard focus model, AccessKit roles), gamepad mapped to focus moves and actions. No studied toolkit documents gamepad support; likely app-level work via an input crate (not researched).
6. Define a measurement harness now: idle RSS, cold start, binary size, and a text-throughput test (10 MB of terminal output, 20k-line diff) on the Deck, run against each candidate. Published numbers are missing for all of them.
7. Large text views need virtualization: Freya `VirtualScrollView` and its tree-sitter code editor, egui's full relayout cost per frame, and GPUI's editor heritage show different trade-offs for log and diff panes.

## 6. Open risks

| Risk | Detail | Source |
|---|---|---|
| API churn | Freya 0.6 alpha already renames APIs; GPUI is pre-1.0 with frequent breaking changes; iced and egui say experimental/work in progress | releases, READMEs above |
| Bus factor | Freya maintainer count not verified (3.5k stars, many contributors credited); WezTerm calls itself a spare-time project | https://github.com/marc2332/freya, https://github.com/wezterm/wezterm |
| IME on Linux | None of the READMEs document IME coverage under Wayland/X11; Freya is fixing preedit bugs now | https://github.com/marc2332/freya/releases |
| Accessibility depth | AccessKit coverage details per toolkit not published; Slint, iced, Makepad pages do not mention it | READMEs above |
| Footprint unknown | No RAM or binary-size numbers for Freya, GPUI, iced, Xilem; GPU-backed stacks show a wgpu empty-window memory cost per a secondary report | https://news.lavx.hu/article/zed-editor-replaces-blade-with-wgpu-for-linux-rendering |
| GPU driver dependence | wgpu/Skia GPU paths need Vulkan/GL; GPUI on wgpu has a reported crash on a VirGL VM | https://codeberg.org/GramEditor/gram/issues/364 (issue title only seen via search) |
| Skia build weight | Freya depends on Skia (rust-skia); build time, prebuilt binaries and cross-compilation burden unverified | https://github.com/marc2332/freya |
| Terminal churn | Freya swapped alacritty_terminal for rio-vt within one minor version; libghostty-vt API "in flux"; rio-vt per-crate licence unconfirmed | https://github.com/marc2332/freya/releases, https://github.com/ghostty-org/ghostty |
| Licensing | Slint has GPL / royalty-free / commercial tiers; check conditions before choosing | https://slint.dev/ |
| Webview route | Tauri on Linux depends on the distro's WebKitGTK version; Steam Deck (SteamOS) availability and version unverified | https://v2.tauri.app/reference/webview-versions/ |
| Platform order | Steam Deck / gamepad support is unverified for every candidate; the Linux-first plan means Wayland/X11 behaviour (gamescope on the Deck) needs a real-device test | no primary source; pending hardware check |

## 7. Not covered / follow-ups

- Bevy usage of wgpu, Vello's own docs, Dioxus desktop renderer (webview vs Blitz) details, Zed's terminal crate, xterm.js, gamepad input crates: not checked.
- Local benchmarks on the Deck (RSS, binary size, startup) have not been run; they would need a prototype per candidate.
