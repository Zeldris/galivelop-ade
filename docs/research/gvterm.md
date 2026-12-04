# Research note: GVTerm (Galivelop Terminal) and what the ADE can share with it

Source: `../galivelop-terminal` (read-only). Read: `README.md`, `mod/README.md`, `mod/.claude-plugin/plugin.json`,
`mod/hooks/hooks.json`, `mod/hooks/register.tsx` (the whole mod, 752 lines), `GLOSSARY.md`, `docs/marca.md`,
`docs/handoff.md`, `docs/records/pending.md`, ADR 0002 and 0004. No credential or env file was opened.

## 0. Key finding

GVTerm is **not** a statusline-script plugin. It is a Claude Code **"mod"** (`plugin.json`: name `gvterm`, v0.1.0, MIT;
`hooks/hooks.json` is just `{ "modules": ["./register.tsx"] }`). The entire runtime is one file,
`../galivelop-terminal/mod/hooks/register.tsx`, which imports types from the host (`claude-code`: `EngineInterface`,
`Register`, `SessionUsage`, `AgentInfo`) and registers event handlers (`session.start`, `turn.complete`, `agent.spawn`,
`session.measure`, `command.run`, `ui.render` for `StatusLine`, `Pane`, `ToolUse`, `Ask`, `AskUserQuestion`).

Consequences:
- It does **not** parse the statusline JSON on stdin, transcripts, or rate-limit headers, and calls no usage
  endpoint. Context, cost, limits and prompt cache all come pre-computed from the host call `$.session.usage()`.
  Model comes from `$.session.model()`; subagents from `$.agent.list()`; time from `$.clock`.
- Its only self-collected data are git, `gh` (CI) and hwmon temperatures, all via `$.process.run` (shell-outs).
- The repo also has `installer/` (Tauri + Rust + React, applies terminal themes and installs the mod; not related to
  the status line) and `themes/` (terminal colour themes for six emulators). No CLI or library exists.

## 1. Features and data origin (all in `register.tsx`)

| Feature | Data origin | Where |
|---|---|---|
| Status line under the prompt: `◆ project ⎇ branch │ working/ready │ model +N subagents │ ctx % │ limits │ CPU/GPU ° │ ↑N unpushed │ /gvterm` | host `StatusLine` render override, fed by the snapshot `foto` | `on('ui.render', StatusLine)` ~l.541 |
| Project name, branch | `git rev-parse --show-toplevel` (fallback `$.session.cwd()`), `git branch --show-current` | `refrescarGit` ~l.282 |
| Uncommitted count, unpushed count | `git status --porcelain` (non-empty lines); `git rev-list --count @{upstream}..HEAD` (null when no upstream) | `refrescarGit` |
| Current task | branch `agent/<id>-...` regex; else file `git rev-parse --git-path gw/current-task` (workflow mark); else scope of last commit `type(scope): ...` | `tareaEnCurso` ~l.246 |
| CI state of the branch | `gh run list --branch B --limit 10 --json status,conclusion,headSha`, runs of the newest sha; failure/cancelled/timed_out/startup_failure -> fail, any in_progress -> running, any not completed -> queued, else ok; grey ("not current") if sha differs from `HEAD`. Every 5 min, silent when `gh` is missing | `refrescarCI` ~l.260 |
| Model label | `$.session.model()`, prettified: `claude-opus-5-5[1m]` -> `Opus 5.5 - 1M` | `nombreModelo` ~l.134 |
| Context % | `$.session.usage().context` (`tokens`, `percent`, `window`); denominator is the **auto-compact threshold** when known, else host `percent`, else tokens/window | `cifras` ~l.418 |
| Compaction threshold | `$.session.usage({breakdown:'summary'}).context.breakdown.autoCompactThreshold` if `isAutoCompactEnabled`; local, no request, re-read every 5 min | `refrescar` ~l.365 |
| Rate limits | `usage().rateLimits[]` = `{kind: five_hour | seven_day | spend_limit, percentUsed, resetsAt (ISO)}`; label "5 h", "week", "spend"; time-to-reset formatted | `ventana`, `falta` |
| Cost, prompt cache | `usage().cost {usd, hasUnknownPrice}` (shown `$1.23+` when a price is unknown); `usage().promptCache.expiresAt` ("cold" when expired) | panel ~l.626 |
| Temperatures | shell loop over `/sys/class/hwmon/hwmon*`: sensor `name` in `k10temp|coretemp` (CPU) or `amdgpu|radeon` (GPU); max of `temp*_input`, millidegrees /1000; every 10 s | `LEER_TEMP`, `refrescarTemp` ~l.299 |
| `/gvterm` panel: four columns SESSION / USAGE / LIMITS / MACHINE + subagent table | same snapshot; layout 4 columns at width >= 96, 2 at >= 62, else 1 | `Pane` ~l.574, `porLineaDe` ~l.443 |
| Subagent table: type, model/effort, tokens, status, time, cost | `$.agent.list()` (`AgentInfo`: id, status, model, effort, tokenCount, cost, startTime). Finished agents stay 2 min (`RESTO_MS`); toast on finish or failure. Under 96 cols the type is hidden and status becomes an icon | `visibles`, `estado` ~l.329 |
| Background work registry (shells, monitors) | own registry from tool-call and notification events because the host has no list API (ADR 0004); unknown is shown as "unknown", never inferred | ADR 0004 |
| Coloured tool labels (READ/EDIT/SHELL/AGENT/WEB/SKILL/MCP/OTHER) | regex on tool name | `TIPOS` ~l.113 |
| Boxed confirmations and questions | host `Ask`/`AskUserQuestion`/`ToolUse` render overrides | l.712-752 |
| Toasts | context >= 80 % of compact threshold (re-armed below 50 %); any limit >= 90 % (once per `kind:resetsAt`) | `avisar` ~l.221 |
| Language | `$.env.get('LANG')`, persisted choice, `/gvterm-lang es|en` | `cargarIdioma` |

Refresh cadence: every 10 s (usage, agents, temperature), 30 s (git), 5 min (CI, compact threshold) and on
`turn.complete`/`agent.spawn`/`session.measure`; the UI is invalidated only when a JSON "signature" of the snapshot changes.

## 2. Reusable vs tied to the plugin runtime

**Tied to the Claude Code mod API (not reusable as code):** all `$.*` calls (`session`, `agent`, `clock`, `ui`,
`process`, `env`), the JSX render overrides, `on(...)` events, the Pane/toast machinery, tool-call interception, the
background-work registry. In the ADE the equivalents must come from the ADE's own agent adapters (Claude Code
statusline JSON / transcripts / hooks, other CLIs' output, API usage fields). Note GVTerm gives **no** parsing logic
for those raw sources, so there is nothing to lift for them.

**Independent of the plugin runtime (pure logic, 5 to 40 lines each):**
- Git collector: the five git commands above plus the task-id derivation (branch regex, `gw/current-task`, commit scope).
- `gh run list` CI classification (the grouping-by-newest-sha rule and the "current vs stale" flag).
- hwmon temperature reader (Linux only), including the sensor-name allowlist and max-per-sensor.
- Formatters: `nombreModelo`, `miles` (1.2M / 45k), `falta` (5 min / 2h05 / 3d4h), `duracion` (45s / 4m10 / 1h05),
  `barra` (10 cells of ▰▱), cost with `+` for unknown price.
- Colour threshold functions and the two alert rules (section 3).
- Context-percentage rule (compact threshold first, window as fallback).
- i18n string table (es/en) for labels and toasts.
- Data model of the snapshot (`Foto`) and the `SessionUsage`/`AgentInfo` shapes as a spec.

The pure pieces are small and not tested in isolation (the only test is `mod/hooks/pane.test.ts`, a render test), and
they are fused to the plugin file. They would have to be extracted first.

## 3. UI semantics to keep consistent

State vs Level (`../galivelop-terminal/docs/marca.md`, README, GLOSSARY): **State always has colour + icon; Level
only colour.** Accent colours (indigo titles/model, light data, grey labels) carry no meaning.

| Colour | Icon | Meaning | Terminal brand hex dark / light |
|---|---|---|---|
| green | ✓ | fine or finished | `#3fb27f` / `#2e7d57` |
| sky blue | ● | running | `#1aa6df` / `#0072a8` |
| amber | ◌ | waiting, queued, needs your attention | `#e0a526` / `#8a5a00` |
| magenta | ✗ | failure, stopped or danger (red is forbidden) | `#e0559a` / `#a3135f` |

Neutrals: background `#0d171e` / `#fbfcfd`, ink `#e6eef3` / `#13212b`, secondary "alga" `#8fb09e` / `#5d7a6a`, rule
`#2b3d49` / `#b9cbd6` (never text), indigo accent `#6C5CE7` (bars), `#8f82ee` text on dark, `#5341c9` text on light.
Caution: the **code still uses the old Tokyo-Night palette** (`C = {ok:#9ece6a, medio:#e0af68, alto:#f7768e,
activo:#7dcfff, ...}`), and `marca.md` says task T9 will replace it with the Galivelop palette. Take the colours from
`marca.md`, not from `register.tsx`. The README colour table (with yellow/red) is also pre-brand.

Level thresholds (the "Level" colour, green / amber / alarm):
- Context %, and each rate-limit %: `< 60` ok, `< 85` medium, `>= 85` high (`colorPorciento`).
- Temperature: `< 70` C ok, `< 85` medium, `>= 85` high (`colorTemp`).
- Toasts: context `>= 80 %` of the compaction threshold (disarm below 50 %); limit `>= 90 %` once per reset window.
- Unpushed commits `> 0`: shown in the alarm colour as `↑N unpushed`; uncommitted `✚N`; clean `✓ up to date`.
- Subagent status map: completed ✓ green "done"; failed ✗ "failed"; killed ✗ "stopped"; running ● "working";
  pending ◌ "queued"; waiting ◌ "waiting". Working/ready: `● working` (sky blue) / `○ ready` (green).

Labels and i18n: es/en tables `TXT` in `register.tsx` l.9-72; glossary terms (use their screen text in English):
Context, Compaction threshold, Usage limit (5 h, week, spend limit), Cost, Prompt cache (cold), Unpushed, Subagent,
Machine. Voice: second person, short sentences, figures always with unit ("12 k tokens", "45 %"), no exclamations, no emojis,
the only symbols are ✓ ● ◌ ✗. No animation: "running" is a fixed ●. Language follows `LANG`, overridable (`es|en`).
Layout breakpoints: 96 and 62 columns. Tool-label vocabulary: READ, EDIT, SHELL, AGENT, WEB, SKILL, MCP, OTHER.
Fonts: JetBrains Mono for terminal data; Big Shoulders Display and Literata only outside the terminal (installer, web).
The ADE UI is outside a terminal, so brand rules for the Installer (light by default, grid, bevelled corner, kicker label) are the closer
reference than the terminal rules.

## 4. Proposed boundary

**Stays in GVTerm:** everything bound to the mod API: render overrides, Pane/toasts, tool-label rows, boxed prompts,
`/gvterm` and `/gvterm-lang` commands, the background-work registry (ADR 0004), the Installer and the terminal themes.
GVTerm remains a pure Claude Code plugin and does not depend on the ADE.

**The ADE reimplements (own collectors, own adapters):**
- Usage/context/limits ingestion per agent adapter (Claude Code statusline JSON and transcripts, other CLIs, APIs).
  GVTerm gets these from the host; the ADE has to read them itself. No GVTerm code applies.
- Git, `gh` CI, and temperature collectors, ported from the logic in section 2 (about 150 lines of Rust, using `git2` or
  the `git` binary, `std::fs` on hwmon instead of a `sh` loop, `gh` shell-out).
- Its own UI components, using the same semantics and tokens.

**Shared piece (small, as a spec first):** a versioned `status-semantics` document plus a data file (JSON or TOML):
colour/icon/State map, threshold table (60/85, 70/85, 80, 90), label keys with es/en strings, duration/size format rules,
the context-percent rule, CI classification rule, the sensor allowlist. Each project reads it or copies it, with a
test in each repo that fails if they diverge (same "one datum, one place" rule as GVTerm's `REVIEW.md`). Start with the
ADE repo or a third location as owner of the file; GVTerm adopts it when T9 (palette) is done.

**Language:** the data file is language-neutral. A shared *code* library would force a choice: a TypeScript package
is usable by a Tauri/React front end and by the mod, but not by a Rust core; a Rust crate is usable by the ADE core
but not by the mod (the mod runs inside Claude Code's JS runtime, only WASM could bridge it, which is not worth it for
~100 lines). Recommendation: share data + spec, not code; the ADE implements the logic in Rust (formatters,
thresholds, collectors) and, if its UI is web-based, exposes the already formatted values or the thresholds to the front end.
GVTerm's installer already uses Tauri + Rust + React, so the ADE's likely stack matches it (the ADE stack is not decided yet).

## 5. Lessons from the docs and code

- **Limits:** measured by the host, not by GVTerm. Do not poll a usage endpoint yourself if the host already gives
  `rateLimits` with `kind` and `resetsAt`; the ADE needs to find the equivalent per agent (Claude Code's statusline
  JSON carries rate-limit fields for subscription accounts; verify against the current version). Alert once per
  `kind:resetsAt` so a reset re-arms the toast naturally. Spend limit is a separate window kind.
- **Context estimation:** divide by the auto-compact threshold, not the full window, since that is when the
  conversation actually gets summarised; fall back to the window if unknown. Read the threshold locally (breakdown
  summary, no network) and refresh rarely (5 min). Re-arm the warning below 50 % to avoid repeats.
- **Cost:** keep `hasUnknownPrice` and show a `+` rather than an exact figure that is wrong.
- **Temperatures:** Linux hwmon only. Allowlist `k10temp`, `coretemp` (CPU) and `amdgpu`, `radeon` (GPU), take the max
  of `temp*_input` per sensor, millidegrees /1000, ignore <= 0. Known bug logged in
  `docs/records/pending.md` (T15): with two sensors of the same type (multi-socket `coretemp`, iGPU plus dGPU
  `amdgpu`) the code keeps the **last** read, not the hottest; use max per type. `coretemp`/`radeon` were only unit
  tested, not on real Intel or old AMD hardware. No Windows or macOS support exists (README: temperatures show only on
  Linux with AMD sensors); nothing in the docs covers Steam Deck specifically, but its APU exposes `k10temp` and
  `amdgpu` so the allowlist already fits (not verified in the docs). For Windows the ADE needs its own source (WMI,
  LibreHardwareMonitor or the `sysinfo` crate), and should show nothing rather than a guess when no sensor exists.
- **Background work:** the host exposes no list of shells/monitors; GVTerm keeps its own registry and shows
  "unknown" for what it could not see (ADR 0004). The ADE, owning the process, can track it directly.
- **Refresh and render:** compute a signature of the snapshot and redraw only when it changes; round volatile
  values (temperatures, minutes, 10 s buckets) in the signature to avoid constant redraws.
- **CI:** silent when `gh` is absent or unauthenticated; mark a result grey when it belongs to a commit other than `HEAD`.
- **Windows:** unresolved items in `pending.md` about `claude.cmd` lookup and Windows Terminal paths (installer, not mod).
