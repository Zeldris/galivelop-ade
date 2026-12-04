# T1 spike shell: Tauri 2

Throwaway code that follows `spike/SPEC.md`. Binary: `src-tauri/target/release/gvade-spike-tauri`.

## Versions
- Tauri 2 (`tauri` crate 2.x via `tauri-build` 2; `tauri.conf.json` has `bundle.active = false`), `@tauri-apps/cli` 2 (local, npm).
- Rust 1.100.1 (distrobox `gvade-build`), Node 26.13.1, npm 12.2.3. WebKitGTK 4.1 (already in the box); no extra pacman packages needed.
- Rust crates: `portable-pty` 0.9, `libc` 0.2, `serde`. npm: `@xterm/xterm` 5.5, `@xterm/addon-fit` 0.10, `vite` 6, `typescript`.
- Front end: plain HTML/CSS/TypeScript, no framework, bundled by Vite into `dist/`, embedded in the binary (no CDN).

## Build and run (inside the box)
```
distrobox enter gvade-build -- bash -lc 'cd <repo>/spike/tauri && npm install && npx tauri build --no-bundle'
distrobox enter gvade-build -- bash -lc 'cd <repo> && spike/tauri/src-tauri/target/release/gvade-spike-tauri'
```
The window opens in the box without `WEBKIT_DISABLE_DMABUF_RENDERER`; no env var was needed. (Tried
`WEBKIT_DISABLE_DMABUF_RENDERER=1` and `WEBKIT_DISABLE_COMPOSITING_MODE=1` once, on a loaded machine: they change
PSS and frame times noticeably, so they were NOT used; the smoke test ran with none.)
Build time was not measured (shared machine; the main session does it).

## How each contract point is met
- Window 1280x800 titled `GVADE spike — Tauri`; colours only from the table, as CSS variables; monospace 14 px
  (JetBrains Mono, else DejaVu Sans Mono). Layout is a CSS grid with the fixed sizes of the spec.
- Env vars are read by Rust (`get_config`, `read_text`, `read_stream` commands); the webview never touches the file system.
- Files: `GVADE_ROOT` listing sorted dirs-first, 22 px rows, click selects, first row selected, 4 px petrol bar.
- Text view virtualization: a spacer div has the full height (5,000 x 18 px); on `scroll` only the visible lines
  plus 5 rows of overscan are put in the DOM (one `innerHTML` rebuild, shifted with `translateY`). No wrap, line numbers.
- Stream: `setInterval(20 ms)` appends one word; auto-scroll to the bottom. Starts right after the first frame.
- Terminal: `xterm.js` + fit addon; Rust opens a PTY with `portable-pty` running `$SHELL` (fallback `/bin/sh`),
  a thread emits the output as `pty-out` events (byte arrays), input goes by `pty_write`, size by `pty_resize`.
- `GVADE_FIRST_FRAME`: after the panes are built, the first `requestAnimationFrame` invokes `first_frame`; Rust
  prints `clock_gettime(CLOCK_MONOTONIC)` ns and flushes.
- Frames: during the stream a `requestAnimationFrame` loop runs every frame, records deltas of the rAF timestamp and,
  if `GVADE_FRAMES` is set, scrolls the text view one line (18 px) per frame. When the last word is in, the loop
  stops and sends the intervals to `stream_done`; Rust writes the file (3 decimals) and prints `GVADE_STREAM_DONE <n>`.
- Idle afterwards: no timers in the page; the only timer is a 500 ms Rust thread polling the SIGTERM flag
  (negligible, but not strictly "no timers"). SIGTERM sets a flag and that thread calls `app.exit(0)`.

## Deviations
- rAF timestamps in WebKitGTK come with whole-millisecond resolution, so frame intervals look like `16.000`/`17.000`.
- WebKitGTK ran at ~30-60 fps here, on a loaded machine (other builds running); frame figures are only a smoke check.
- The PTY and the 500 ms SIGTERM poll thread are the only background threads in Rust; the stream stops its
  `setInterval` when the words end.
- The icon is a generated 32x32 flat petrol PNG (needed by the Tauri build).
- No screenshot: `spectacle` works but other shells' windows were on top and the Tauri window could not be raised
  (no window tool under Wayland), so none is committed.

## Smoke test (1 run, 15 s idle, loaded machine)
`{"idle_pss_mb": 262.4..286.7, "start_ms": 2.2-3.0 s warm (15 s on the very first cold run)}`; the process list is
`gvade-spike-tau`, `WebKitWebProces`, `WebKitNetworkPr`. See the report of the main session for the exact JSON.
