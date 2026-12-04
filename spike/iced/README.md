# T1 spike: iced shell

Follows `spike/SPEC.md`. Throwaway code.

## Versions

- iced 0.14.0 (latest stable on crates.io), default renderer (wgpu; features default + `tokio`, `advanced`).
- iced_term 0.8.0 (alacritty_terminal 0.25.1 backend, depends on iced 0.14): the terminal pane.
- libc 0.2 for `clock_gettime(CLOCK_MONOTONIC)` and the SIGTERM handler.
- Rust/cargo 1.100.1 in the `gvade-build` box. No extra pacman packages were needed.

## Build and run

    distrobox enter gvade-build -- bash -lc 'cd spike/iced && cargo build --release'
    # binary: spike/iced/target/release/gvade-spike-iced (about 24.6 MB)

Build time not measured (shared machine; the main session measures it).

## How each contract point is met

- Window 1280x800, title `GVADE spike — iced`, colours only from the table (`Theme::custom` palette plus explicit
  container backgrounds), DejaVu Sans Mono 14 px (JetBrains Mono is not installed).
- Layout: strip 24 px, Files 240, Text flexible, Stream 320, Terminal 240 (title row 24 px each), 1 px `filete` separators.
- Files: `read_dir(GVADE_ROOT)`, dirs first, sorted, 22 px rows in a `scrollable`, click selects, 4 px petrol bar.
- Text view virtualization: iced has no virtual list, so the view keeps a line offset `top` and lays out only 40
  lines (`top..top+40`) in a clipped column; mouse wheel (`mouse_area::on_scroll`) changes `top` (3 lines per notch).
  No scrollbar widget. Only these 40 rows exist in the widget tree.
- Stream: a `time::every(20 ms)` subscription appends one word per tick; the `scrollable` is snapped to the end
  (`widget::operation::snap_to`). The subscription exists only while words remain.
- Terminal: `iced_term` (PTY running `$SHELL`, fallback `/bin/sh`, ANSI colours, resize to the pane, keyboard when
  focused; it is focused at start and by clicking it). A shell that exits does not close the window.
- Frame timing: `iced::window::frames()` (fires on each redraw request). It is subscribed from the start until the
  stream ends, so the first event is used for `GVADE_FIRST_FRAME`; then, with `GVADE_FRAMES` set, each event adds one
  interval and scrolls the text view one line. At stream end the intervals are written (ms, 3 decimals), then
  `GVADE_STREAM_DONE <count>` is printed (flushed). The frames subscription is then dropped, so the app is idle.
- SIGTERM: handler calls `_exit(0)`; window close exits through winit normally.

## Deviations

- `GVADE_FIRST_FRAME` is printed when the first `frames()` event is handled (the redraw request of the first frame,
  with all four panes in the view), not after the GPU present of that frame; iced has no post-present hook.
- Frame intervals are between redraw requests (`frames()`), not between presents.
- The stream starts at the first frame event; the stream pane scroll is a snap, so wrapped lines may lag one word.
- Terminal title row sits inside the 240 px pane (the pane is 240 px including its title row).
- SIGTERM exits with `_exit` (no destructors); the PTY shell gets SIGHUP when the master closes.
- Hand-run default paths (`spike/fixtures/...`) are relative to the current directory.

## Smoke test (1 run, 15 s idle)

`{"idle_pss_mb": 92.4, "idle_rss_mb": 95.8, "start_ms": 3412.9, "frames": 434, "frame_p50_ms": 19.021, "frame_p95_ms": 40.259, "frame_p99_ms": 83.458}`
(shared machine, other builds running: not a measurement). `screenshot.png`: the window cropped from a desktop capture.
