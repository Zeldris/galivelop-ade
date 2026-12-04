# T1 spike: the shell contract

Exploration code for T1 ([`docs/tasks/T1.md`](../docs/tasks/T1.md)). Branch `spike/t1-footprint`, **never merged**.
The three shells (`spike/freya`, `spike/iced`, `spike/tauri`) follow this contract exactly, so `spike/measure` can
measure them the same way. No shell gets tuning the others do not get.

## Build environment

Everything is built and run inside the distrobox `gvade-build` (Arch): `distrobox enter gvade-build -- bash -lc
'<command>'`. Release builds only (`cargo build --release`; for Tauri `cargo tauri build --no-bundle` or the
equivalent that leaves a release binary). Each shell has its own `target/`, ignored by `spike/.gitignore`.

## Window

- Title `GVADE spike — <toolkit>`, 1280×800 logical pixels, not resizable needed but allowed.
- Dark theme, colours **only** from this table (from `docs/marca.md` and the Portal's dark tokens), square corners,
  no blur, gradients or shadows:

| Token | Hex | Use |
|---|---|---|
| `fondo` | `#0d171e` | window background, text view background |
| `superficie` | `#111f29` | side panes (file list, stream pane) |
| `superficie-2` | `#16242e` | terminal pane background, title bars of panes |
| `filete` | `#2b3d49` | 1 px separators between panes |
| `tinta` | `#e6eef3` | text |
| `tinta-2` | `#9fb2bf` | secondary text (pane titles, line numbers) |
| `petrol` | `#0097ac` | the ADE accent: selected file marker (4 px bar at the left of the row) and the accent strip |
| `celeste` | `#1aa6df` | only in the accent strip, for comparison |

- Font: a monospace font for everything (JetBrains Mono if installed, else DejaVu Sans Mono), 14 px.

## Layout (fixed sizes at 1280×800)

```
+--------------------------------------------------------------------------+
| accent strip, 24 px high: "petrol #0097ac" swatch | "celeste #1aa6df"     |
+-------------+-------------------------------------+----------------------+
| Files       | Text view                           | Stream               |
| 240 px wide | flexible                            | 320 px wide          |
|             |                                     |                      |
+-------------+-------------------------------------+----------------------+
| Terminal, 240 px high, full width                                        |
+--------------------------------------------------------------------------+
```

Each pane has a 24 px title row (`tinta-2` text on `superficie-2`).

- **Files:** the entries of the directory `GVADE_ROOT` (sorted by name, directories first, one level, no recursion),
  one per 22 px row, scrollable. Clicking a row selects it (petrol bar). The first row starts selected.
- **Text view:** the content of the file `GVADE_TEXT`, read-only, with line numbers, scrollable, no wrap. It must
  not lay out all lines at once if the toolkit offers virtualization (use it); state in the shell's README what it
  does.
- **Stream:** starts empty. At the first frame it starts appending the words of the file `GVADE_STREAM`, one word
  every 20 ms (50 words/s), wrapped to the pane width, auto-scrolled to the bottom, until the file ends.
- **Terminal:** a real PTY running `$SHELL` (fallback `/bin/sh`), 240 px high, keyboard input when focused, ANSI
  colours rendered (any palette for now), resized to the pane.

## Bench mode and what the shell reports

Environment variables (all set by `spike/measure/measure.py`; defaults let a person run it by hand):

| Variable | Default | Meaning |
|---|---|---|
| `GVADE_ROOT` | current directory | folder listed in Files |
| `GVADE_TEXT` | `spike/fixtures/text.txt` | file in the text view |
| `GVADE_STREAM` | `spike/fixtures/stream.txt` | file streamed |
| `GVADE_FRAMES` | unset | if set: path of the frame-interval file (below) |

The shell writes to **stdout**, one line each, flushed at once:

1. `GVADE_FIRST_FRAME <ns>` when the first frame with all four panes has been presented. `<ns>` is
   `CLOCK_MONOTONIC` in nanoseconds (`clock_gettime`; in Rust `libc::clock_gettime(libc::CLOCK_MONOTONIC, …)` or the
   `nix` crate). In Tauri the front end calls a command after its first `requestAnimationFrame` and the Rust side prints
   the line.
2. While the stream runs **and** `GVADE_FRAMES` is set, the text view also scrolls down by one line per frame, and the
   shell records the interval between consecutive presented frames. When the stream ends it writes the intervals to
   `GVADE_FRAMES`, one per line in milliseconds with three decimals, then prints `GVADE_STREAM_DONE <count>` (number
   of intervals). Frames must be driven continuously during the stream (request a redraw every frame), not only when
   a word arrives.
3. After that the shell stays idle (no timers, no busy redraw) until it is closed.

The shell exits cleanly on window close and on `SIGTERM`.

## Fixtures

`spike/fixtures/make.py` writes `text.txt` (5,000 lines of code-like text) and `stream.txt` (500 words). Both are
deterministic and committed.

## Each shell's README

`spike/<toolkit>/README.md`: versions used (toolkit, Rust, crates that matter), build and run commands, how each
contract point was met (which API gives the frame timing, the terminal crate, virtualization), what could not be met
and why, and the clean release build time on the Deck (`time` output).
