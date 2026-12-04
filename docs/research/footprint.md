# T1 footprint figures

Measured 2026-12-04 for [T1](../tasks/T1.md). Input for T2 (the stack ADR); not a decision.

- **Source:** branch `spike/t1-footprint`, commit `58616c0`: the shells in `spike/freya`, `spike/iced`, `spike/tauri`
  follow `spike/SPEC.md`; raw runs in `spike/measure/results/*.json`; screenshots in `spike/<toolkit>/screenshot.png`.
- **How:** `spike/measure/run-all.sh`: a clean release build of each shell, timed (downloads before the timer), then
  `spike/measure/measure.py` with 5 runs and 30 s idle. The shells were run one at a time, with nothing else heavy on
  the machine. Every run was valid: 5 of 5 per shell.
- **Machine:** Steam Deck LCD (AMD Custom APU 0405), SteamOS 3.9.5 (build 20261023.100), KDE Plasma desktop mode on
  Wayland, 60 Hz screen. Everything ran inside the distrobox `gvade-build` (Arch, Rust 1.100.1, Mesa 26.3.1,
  WebKitGTK 2.54.4), per Q-46 and Q-47.

## Steam Deck (desktop mode)

Medians of 5 runs. Idle RAM is the PSS of the whole process tree without the terminal pane's shell, read 30 s after
start once the stream had ended.

| Figure | Freya 0.5.4 | iced 0.14 | Tauri 2.13 |
|---|---:|---:|---:|
| **Idle RAM (PSS), limit 180 MB** | **60.4 MB** | **73.5 MB** | **306.5 MB** — over the limit by 70 % |
| Idle RSS (for reference) | 63.1 MB | 75.8 MB | 434.4 MB |
| Processes | 1 | 1 | 3 (app, `WebKitWebProcess`, `WebKitNetworkProcess`) |
| Start to first frame | 295 ms | 314 ms | 877 ms |
| Frame interval p50 / p95 / p99 | 16.7 / 18.1 / 18.7 ms | 16.7 / 17.4 / 18.1 ms | 17 / 17 / 18 ms |
| Release binary | 36.4 MB | 24.6 MB | 11.4 MB (plus the system WebKitGTK) |
| Clean release build | 217 s | 170 s | 168 s (plus `npm ci`, not timed) |

Spread between runs was small: idle PSS within ±0.5 MB in every shell; start within 292-306 ms (Freya), 308-456 ms
(iced, one slow first run), 697-934 ms (Tauri).

## Reading

- **Idle RAM decides it.** Freya and iced sit well under the 180 MB limit with room for the ADE's real panes; Tauri
  fails it by itself, before any app code, because WebKitGTK's own processes take about 250 MB. The limit (Q-7) rules
  Tauri out unless it changes.
- **Frame time does not separate them.** The three hold the Deck's 60 Hz (p50 16.7-17 ms, p99 under 19 ms) with the
  stream appending and the text view scrolling a line per frame. The heavy-text cases (10 MB of terminal output, a
  20k-line diff) were not in this spike.
- **Start:** Freya and iced under a third of a second; Tauri close to a second.
- **Binary and build:** Tauri's binary is the smallest because the engine is the system's; Freya's is the largest
  (Skia). Build times are similar (whether Freya's Skia came as prebuilt binaries was not checked).
- **Freya vs iced** is close on numbers: Freya about 13 MB less RAM and 20 ms faster start, iced a smaller binary.
  What separates them is outside these figures: Freya ships a terminal (`terminal-pty`), a virtualized scroll view and
  a code editor; iced needed a third-party terminal crate (`iced_term`) and a hand-made line window for the text view,
  and has no post-present hook. Freya's layout needed fixed pixel sizes (its flex sizing misbehaved in 0.5.4) and its
  API is moving fast (0.6 alpha). These are T2's to weigh.

## Caveats

- **What each shell's frame figure means is not identical:** Freya times after the present call returns
  (`AfterPresenting`); iced times the redraw requests (`window::frames()`, no post-present hook); Tauri uses
  `requestAnimationFrame` timestamps, which WebKit rounds to whole milliseconds. None is the compositor's on-screen
  time.
- **Deviations from the contract**, from each shell's README: Freya uses fixed pane sizes and its stream text can
  paint over its own title row; iced's first-frame line is the first redraw request, not a presented frame; Tauri polls
  a SIGTERM flag every 500 ms while idle.
- **Inside the box, not on the host:** the three ran with the box's Mesa and WebKitGTK. Stock SteamOS has no WebKitGTK
  (`/usr/lib/libwebkit2gtk*` missing), so shipping Tauri there means bundling it (an AppImage); that cost is not
  measured. Freya and iced binaries built in the box link the box's glibc; running them on the host is not checked here.
- **Idle CPU and wake-ups** were not measured.
- **Not measured yet:** Windows (Q-48: later, by the person on another machine; `docs/records/pending.md`), and the
  petrol accent seen on the Deck's screen (the person; the screenshots show the strip next to the Portal's celeste).
