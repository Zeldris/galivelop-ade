# T1 spike shell: Freya

Throwaway shell following `spike/SPEC.md`. Not production code.

## Versions

- Freya `0.5.4` (stable 0.5 line, pinned `=0.5.4`), features `terminal-pty` on top of the defaults (`winit`, `gpu`,
  `accessibility`, `platform-text-gamma`). Skia through `freya-skia-safe 0.104`, terminal through `freya-terminal 0.5.4`
  (rio-vt grid + `portable-pty`).
- Direct extra crates: `freya-winit =0.5.4` (only for the `FreyaPlugin` trait, which `freya` does not re-export) and `libc`.
- Rust 1.100.1 (rustc 20ddd0171) in the `gvade-build` box. No extra Arch packages were needed.
- Font: DejaVu Sans Mono (JetBrains Mono is not installed in the box), 14 px.

## Build and run

```
distrobox enter gvade-build -- bash -lc 'cd spike/freya && cargo build --release'
GVADE_ROOT=. GVADE_TEXT=spike/fixtures/text.txt GVADE_STREAM=spike/fixtures/stream.txt spike/freya/target/release/gvade-spike-freya
```

Release binary: 36.4 MB (default release profile, no strip/LTO). Clean build time: not measured here (shared machine).

## How the contract is met

- **Window:** 1280x800 logical, title `GVADE spike — Freya`, not resizable, background `fondo`. Colours only from the table.
- **Layout:** accent strip (petrol / celeste, 24 px), Files 240 / Text view / Stream 320, terminal 240 px, 1 px `filete`
  separators, 24 px pane title rows.
- **Files:** `ScrollView` with 22 px rows, dirs first then by name, click selects (4 px petrol bar), first row selected.
- **Text view:** `VirtualScrollView` (Freya's virtualised list, fixed item size 20 px): only the visible rows plus one are
  built each frame. Line numbers in a 56 px gutter; each line is a one-line `label` (no wrap, clipped).
- **Stream:** word-per-20-ms appended to a wrapping `label` inside a `ScrollView`, scrolled to `ScrollPosition::End` after each
  append. Words are due by elapsed time (`elapsed/20ms`), so a late frame appends several words (no drift).
- **Terminal:** `freya::terminal::Terminal` over `PtyBackend` running `$SHELL` (fallback `/bin/sh`), `TERM=xterm-256color`,
  ANSI colours rendered by the component, auto-resized to the pane, keys forwarded with `write_key` when focused (click to focus).
- **FIRST_FRAME:** a `FreyaPlugin` (`PluginEvent::AfterPresenting`, fired right after the surface is presented) prints
  `GVADE_FIRST_FRAME <CLOCK_MONOTONIC ns>` (`libc::clock_gettime`) on the first presented frame. The whole tree
  (all four panes) is built in that first render; the terminal grid may still be empty at that moment (the shell prompt arrives
  later).
- **Frame intervals:** the same plugin hook timestamps (`Instant`) every `AfterPresenting` while the stream runs and stores
  the deltas. `AfterPresenting` runs after `driver.present()` returns, so it is a good proxy for "presented frame" but
  it is the CPU-side return of the present call, not the compositor's actual on-screen time (vsync/compositor latency not
  seen). Frames are driven continuously: the stream task does `Platform::request_redraw()` then awaits
  `RenderingTicker::tick()` (notified after every redraw), in a loop. With `GVADE_FRAMES` set the text view also scrolls one line
  (20 px) per frame via the `ScrollController`.
- **End of stream:** intervals written to `GVADE_FRAMES` (3 decimals, ms), then `GVADE_STREAM_DONE <count>` is printed (it is
  printed also without `GVADE_FRAMES`, with the count that was logged). After that the loop ends: no timers, no redraw requests.
- **SIGTERM:** handler calls `_exit(0)` (PTY master closes, shell gets SIGHUP). Window close exits through Freya's own path.

## Deviations

- Pane sizes are fixed pixel values for 1280x800 instead of flexible: `Size::flex` did not behave as expected in this
  release (siblings got the full remaining space each, pushing panes out), so the text view and middle row have computed
  sizes. Window is therefore not resizable.
- The continuous redraw loop and per-frame text scroll run during the stream even without `GVADE_FRAMES` (redraws
  only; scrolling only with `GVADE_FRAMES`). Stream words are due at least every frame anyway.
- Stream text may paint over its own pane title row while scrolled (the `ScrollView` is not clipped to its sibling row); cosmetic.
- Terminal cursor blink and PTY output may cause redraws after the stream, outside our control; the shell itself adds no timers.
- FIRST_FRAME is not delayed until the shell prompt is drawn.
- Font is DejaVu Sans Mono (JetBrains Mono not installed).
- Release profile is the default one (no LTO / strip / opt-level tuning, same as the other shells).

## Smoke test (1 run, idle 15 s, shared machine, other shells building)

```
{"label": "freya-smoke", "binary_mb": 36.4, "runs": 1, "ok_runs": 1, "idle_pss_mb": 61.6, "idle_rss_mb": 64.2, "start_ms": 283.3, "frame_p50_ms": 16.666, "frame_p95_ms": 18.147, "frame_p99_ms": 18.817, "under_180_mb": true}
```

`screenshot.png` is the window captured with `spectacle -b -n -a` (active window, includes the KDE decoration).
