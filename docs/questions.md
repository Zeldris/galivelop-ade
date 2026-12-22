# Questions

Questions for the user, one entry each; `python3 .claude/gw/scripts/questions.py` reads and rewrites this
file (format: header of scripts/questions.py). Answer by number: `questions.py answer "5. a, 6. ok"`.

## Q-1
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Which platforms?
- Recommendation: Linux first (Steam Deck included), then Windows, macOS later
- Answer: MVP on Linux and Windows; macOS later and apart
- Answered: 2026-12-04

## Q-2
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Who is it for: only you or public?
- Recommendation: Own use first, designed to be publishable (licence, installer, updates, no telemetry)
- Answer: Private for now; the person decides on making it public once finished
- Answered: 2026-12-04

## Q-3
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: How are agent CLIs integrated: embedded terminal or own UI over their protocols?
- Recommendation: Own UI over each CLI's structured protocol, terminal as fallback; subscriptions only through the official CLI
- Answer: Agent's choice; take galivelop-terminal (the GVTerm mod) into account for reuse without mixing the two
- Answered: 2026-12-04

## Q-4
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Our own agent loop for APIs and local models?
- Recommendation: Not in the first version: drive existing agents and leave a seam for our own
- Answer: Yes: the most important goal of the ADE is using local models in the best way possible and the harness; study galivelop-developer for ideas
- Answered: 2026-12-04

## Q-5
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: What is the first slice of GitHub control?
- Recommendation: First repos, branches, pull requests, reviews, issues and Actions; the rest in phases
- Answer: Start with the primary developer features and widen them in later versions
- Answered: 2026-12-04

## Q-6
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: What does local-first mean here, and is sync between machines needed?
- Recommendation: Works offline, data on disk, secrets in the system keyring, no server of ours; no sync yet
- Answer: Agreed (offline; data on disk; secrets in the keyring; no server of ours; no sync); no black boxes as in every Galivelop project
- Answered: 2026-12-04

## Q-7
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Which measurable lightness limits?
- Recommendation: Under 200 MB RAM idle without models, startup under 1 s, binary under 50 MB
- Answer: Under 180 MB (taken as idle RAM without models; startup and binary targets as recommended)
- Answered: 2026-12-04

## Q-8
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is a code editor included?
- Recommendation: File and diff viewer plus the external editor; no full editor
- Answer: ok
- Answered: 2026-12-04

## Q-9
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Only workflow repos, or any git repo?
- Recommendation: Any git repo; workflow repos get the extra features
- Answer: Any git repo; on a workflow repo it shows the workflow options and the panels we add
- Answered: 2026-12-04

## Q-10
- Refs: F0
- Status: accepted-risk
- Asked: 2026-12-04
- Question: Which repos are reviewed for ideas?
- Recommendation: All repos in the development folder, read-only, skipping copies such as WMF-*
- Accepted: 2026-12-04

## Q-11
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does the ADE drive galivelop-code (gvc) as its local-model harness instead of building a second harness?
- Recommendation: Yes: one harness for the ecosystem, in galivelop-code (gvc), where the evidence and benches live; the ADE drives it over a structured protocol like any agent CLI and adds the cockpit (gmod picker, grun lock, gve evals)
- Answer: ok
- Answered: 2026-12-04

## Q-12
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is ACP the ADE's internal model for talking to agents?
- Recommendation: Yes: ACP as the ADE's internal agent model; native adapters (Claude stream-json, Codex app-server) where an agent lacks ACP
- Answer: ok
- Answered: 2026-12-04

## Q-13
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does Claude access go by API key or by the subscription through the unmodified official CLI, never handling Claude credentials?
- Recommendation: Yes: two paths, an API key, and the person's subscription only through the unmodified official claude binary; the ADE never reads or stores Claude.ai credentials
- Answer: ok
- Answered: 2026-12-04

## Q-14
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the core in Rust, with the UI toolkit chosen by a footprint spike?
- Recommendation: Yes: Rust core; a footprint spike of Freya, iced and Tauri on the Deck and on Windows against the 180 MB idle budget decides the UI toolkit
- Answer: ok
- Answered: 2026-12-04

## Q-15
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the Windows machine lock built in galivelop-runtime as a prerequisite?
- Recommendation: Yes: a Windows implementation of grun.lock/1 is a task in galivelop-runtime, a prerequisite of local models on Windows; the ADE never adds its own lock
- Answer: ok
- Answered: 2026-12-04

## Q-16
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Do repos declare what the ADE controls in a manifest owned by the gade namespace?
- Recommendation: Yes: each repo declares its services, commands, ports and panels in a manifest whose schema the ADE defines in its gade namespace; the marketplace reuses it later
- Answer: ok
- Answered: 2026-12-04

## Q-17
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Are ADE sessions stored as plain JSONL files outside the repos?
- Recommendation: Yes: sessions and events stored as plain JSONL files (gade.session/1) in the app data dir per repo, readable outside the ADE; nothing written inside repos except what the workflow already owns
- Answer: ok
- Answered: 2026-12-04

## Q-18
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the product named Galivelop ADE (GVADE, command gade)?
- Recommendation: Yes: product name Galivelop ADE, acronym GVADE, command gade
- Answer: ok for the name (Galivelop ADE, GVADE); commands, skills and the repo manifest namespace use `gvade` / the `gvade-` prefix instead of `gade` (the person, 2026-12-04, with round 2)
- Answered: 2026-12-04

## Q-19
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the version split 0.0 spike, 0.1 shell with one Claude session, 0.2 local models via gvc?
- Recommendation: 0.0 footprint spike; 0.1 shell: workspaces (any git repo), workflow card, one ACP agent session (Claude Code) with approvals and diff view, git and GitHub basics; 0.2 local models: gvc over ACP, gmod picker, grun turn; later versions widen GitHub, evals, services
- Answer: ok
- Answered: 2026-12-04

## Q-20
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is gvc's ACP mode built in galivelop-developer as part of 0.2?
- Recommendation: Yes: an ACP mode for gvc is a task in galivelop-developer, planned with 0.2
- Answer: ok
- Answered: 2026-12-04

## Q-21
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does the ADE run the workflow's guards for every agent it drives?
- Recommendation: Yes: the ADE runs the workflow's guards for every agent it drives (hook parity), so Codex, Gemini or gvc obey the same rules as Claude Code
- Answer: ok
- Answered: 2026-12-04

## Q-22
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is each agent session its own git worktree and branch?
- Recommendation: Yes: one agent session = one git worktree and its own branch; the ADE creates and cleans them
- Answer: ok
- Answered: 2026-12-04

## Q-23
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does GitHub login reuse gh, with device flow as fallback and the token in the keyring?
- Recommendation: Yes: reuse gh's login when present, else GitHub's device flow; the token goes to the system keyring
- Answer: ok
- Answered: 2026-12-04

## Q-24
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Do API keys live in the system keyring, with a warned 0600 file as fallback?
- Recommendation: Yes: API keys in the system keyring; where there is none (e.g. Steam Deck game mode), a 0600 file with a visible warning
- Answer: ok
- Answered: 2026-12-04

## Q-25
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: No telemetry, and updates from GitHub releases?
- Recommendation: Yes: no telemetry at all; updates from GitHub releases, later from the marketplace installer
- Answer: ok
- Answered: 2026-12-04

## Q-26
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does the ADE read the workflow's files now and ask upstream for JSON outputs later?
- Recommendation: Yes: the ADE reads the workflow's stable formats (handoff, questions, ledger) now, and asks Galivelop-workflow for --json outputs when a panel needs them
- Answer: ok
- Answered: 2026-12-04

## Q-27
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the interface in Spanish and English from the first version?
- Recommendation: Yes: interface in Spanish and English from the first version, following the system language
- Answer: ok
- Answered: 2026-12-04

## Q-28
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: On the Steam Deck, is the first target desktop mode without gamepad?
- Recommendation: Yes: on the Deck, desktop mode at 1280x800 with keyboard, mouse and touch; gamepad and game mode later
- Answer: ok
- Answered: 2026-12-04

## Q-29
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is a Workspace one git repo opened in the ADE?
- Recommendation: Yes: Workspace = one git repo opened in the ADE, with or without the workflow; avoid project and folder
- Answer: ok
- Answered: 2026-12-04

## Q-30
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Are Agent, Model and Provider three separate terms?
- Recommendation: Yes: Agent = a program that works on a workspace for the person (Claude Code, Codex, gvc); Model = the LLM it uses; Provider = where a model runs (Anthropic API, Ollama, llama-server); avoid backend and engine
- Answer: ok
- Answered: 2026-12-04

## Q-31
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does Turn keep gvc's meaning, with grun's turn shown as the GPU lock?
- Recommendation: Yes: Turn keeps gvc's meaning (one model reply and what the harness does with it); grun's Ollama turn is shown as the GPU lock (holder, queue)
- Answer: ok
- Answered: 2026-12-04

## Q-32
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Do API models go through gvc, with no tool loop of the ADE's own?
- Recommendation: Yes: the ADE has no tool loop of its own; API models go through gvc once it has an OpenAI-compatible engine (asked of galivelop-developer), meanwhile through agents that support them; no plain chat in 0.x
- Answer: ok
- Answered: 2026-12-04

## Q-33
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Do approval rules start from .claude/settings.json permissions for every agent?
- Recommendation: Yes: approval rules start from the permissions in .claude/settings.json for every agent (guard parity), ADE additions in the repo manifest, personal overrides in the app data folder
- Answer: ok
- Answered: 2026-12-04

## Q-34
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does an ended session keep its worktree and branch until merged or discarded?
- Recommendation: Yes: an ended session keeps its worktree and branch until merged or discarded by the person; its transcript stays; a cleanup view lists them
- Answer: ok
- Answered: 2026-12-04

## Q-35
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Are repo panels declarative, with no repo code inside the ADE?
- Recommendation: Yes: panels are declarative (a file or a command's output shown as table, list or log); no repo code runs inside the ADE; commands run as visible processes
- Answer: ok
- Answered: 2026-12-04

## Q-36
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Can a session be tied to a workflow task id, with spend per task and session?
- Recommendation: Yes: a session may be tied to one workflow task id, and spend from the ledger is shown per task and per session
- Answer: ok
- Answered: 2026-12-04

## Q-37
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Are these five decisions recorded as ADRs?
- Recommendation: Yes: five ADRs: ACP as the one agent model; gvc as the local harness, no own tool loop; Claude only by API key or the unmodified CLI; guard parity; one session per worktree and branch. The stack waits for the 0.0 spike
- Answer: ok
- Answered: 2026-12-04

## Q-38
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Does the ADE's marca.md derive from Portal-Galivelop's, dark first?
- Recommendation: Yes: docs/marca.md for the ADE derives from Portal-Galivelop's canonical one, adds tokens for dense UI (code, diff, terminal, states), dark first and light too, written in F0
- Answer: ok
- Answered: 2026-12-04

## Q-39
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Is the ADE's accent petrol (hue 211, #0097ac / #008094)?
- Recommendation: Petrol, OKLCH hue 211, the widest free gap between developer teal (189) and Portal celeste (233): vivo #0097ac, hondo #008094 (4.53:1 on paper, white on it 4.65:1), claro #0097ac (5.20:1 on night); computed with the Portal's OKLCH rule; the accent marks titles, the active item and selection, and carries no meaning (as in Terminal)
- Answer: ok
- Answered: 2026-12-04

## Q-40
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: No red: removed lines and ANSI red as magenta with a glyph, palette shared with GVTerm?
- Recommendation: Yes: no red in the ADE; removed lines and ANSI red show as the family magenta, always with a +/- glyph or cross; the terminal palette is shared with GVTerm from one data file
- Answer: ok
- Answered: 2026-12-04

## Q-41
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: No spinners: running shown as a filled circle plus elapsed time?
- Recommendation: Yes: no spinners or blinking; a running state is a fixed filled circle plus elapsed time as text; streamed text appears as it arrives; reduced motion respected
- Answer: ok
- Answered: 2026-12-04

## Q-42
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Mono for code and data, Literata for agent prose, Big Shoulders only for large headings?
- Recommendation: Yes: JetBrains Mono for code, terminal, data and labels; Literata for agent prose and Markdown previews; Big Shoulders only for large headings (welcome, about); a compact UI scale on the Portal's --letra steps, code size adjustable
- Answer: ok
- Answered: 2026-12-04

## Q-43
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Grid only in empty states; chamfer on buttons and cards only; one shadow for floating layers?
- Recommendation: Yes: visible 24 px grid only in empty states, welcome and about; chamfer on buttons and cards only; square corners on panes, lists, tabs and inputs; one shadow for floating menus, command palette and dialogs
- Answer: ok
- Answered: 2026-12-04

## Q-44
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Agent states: idle, working, awaiting approval, failed, done, cancelled, each with icon and colour as proposed?
- Recommendation: Yes: idle dotted circle (neutral), working filled circle (celeste), awaiting approval triangle (amber, Terminal's exception), failed cross (magenta), done check (ok green), cancelled dash (neutral); always icon plus text
- Answer: ok
- Answered: 2026-12-04

## Q-45
- Refs: F0
- Status: answered
- Asked: 2026-12-04
- Question: Short name GVADE and monogram GVA, with a plain accent square meanwhile?
- Recommendation: Yes: short name GVADE, monogram GVA (GV + one letter, like GVT); until galivelop-image-generator draws it, a plain chamfered square in the accent
- Answer: ok
- Answered: 2026-12-04

## Q-46
- Refs: T1
- Status: answered
- Asked: 2026-12-04
- Question: Build environment on the Steam Deck for T1: there is no Rust or C compiler and SteamOS's root is read-only. How do we build? a) distrobox Arch box (recommended); b) rustup in your home plus disabling read-only to install gcc and WebKitGTK with pacman; c) build only in CI and run the binaries on the Deck
- Recommendation: a) A distrobox Arch box 'gvade-build' with rustup, gcc, clang, pkg-config and webkit2gtk-4.1: it does not touch SteamOS's read-only root and survives system updates; ~6-8 GB of the 36 GB free. The three shells are built and measured inside it, so they share libraries and drivers
- Answer: a
- Answered: 2026-12-04

## Q-47
- Refs: T1
- Status: answered
- Asked: 2026-12-04
- Question: Tauri on the Deck: SteamOS has no WebKitGTK, so a Tauri build does not run on the stock host. a) measure it inside the box and count the bundling as a cost (recommended); b) also build and measure an AppImage with WebKitGTK bundled; c) drop Tauri from the spike
- Recommendation: a) Measure Tauri inside the box (with the box's WebKitGTK) like the other two, and write in the results that shipping it on stock SteamOS means bundling WebKitGTK (AppImage, much larger). Measuring an AppImage too is left out unless Tauri comes close to winning
- Answer: a
- Answered: 2026-12-04

## Q-48
- Refs: T1
- Status: answered
- Asked: 2026-12-04
- Question: Windows figures for T1: a) CI builds the Windows binaries and you run the measure script on your Windows machine (recommended); b) you build on Windows yourself; c) Windows after T2, decide from the Deck only
- Recommendation: a) GitHub Actions builds the three Windows binaries as artifacts on the spike branch (windows-latest, uses CI minutes of the private repo), and you run a PowerShell 'measure' on your Windows machine; b) you build them yourself there with Rust installed; c) leave Windows for after T2 and decide on the Deck only
- Answer: Windows is measured later on another machine by the person; the MVP is Linux, so T1 closes on the Deck figures and Windows stays pending (not blocking T2)
- Answered: 2026-12-04

## Q-49
- Refs: T1
- Status: answered
- Asked: 2026-12-04
- Question: The petrol accent #0097ac on the Deck's screen: in the strip at the top of each spike shell, next to the Portal's celeste #1aa6df, does it read as its own hue, without banding, with the label legible? (T1 asks for this observation by you)
- Recommendation: Run each shell on the Deck (distrobox enter gvade-build -- bash -lc 'cd ~/Desktop/Desarrollos/galivelop-ade-spike && spike/freya/target/release/gvade-spike-freya', same with spike/iced/target/release/gvade-spike-iced and spike/tauri/src-tauri/target/release/gvade-spike-tauri) and answer: ok, or what is wrong (hue, banding, legibility of the 'petrol #0097ac' label, too close to the Portal's celeste or galivelop-developer's teal)
- Answer: The person: 'seguimos tu recomendacion': the petrol accent is accepted as it is, no on-screen problem reported; T3 (tokens and brand check) can revisit it
- Answered: 2026-12-04

## Q-50
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Stack: which UI toolkit for the ADE? a) Freya 0.5; b) iced 0.14 (Tauri is out on idle RAM)
- Recommendation: a) Freya 0.5: less idle RAM (60.4 vs 73.5 MB) and start (295 vs 314 ms), and it ships first-party the three things the ADE lives on: terminal with PTY (T10), virtualized scroll (logs, transcripts) and a tree-sitter code editor (T9 diffs), plus headless UI testing and AccessKit on by default. Its risks (API churn toward 0.6, a small maintainer base, the flex sizing bug, a 30.6 MB stripped binary against the 50 MB limit) are contained by Q-51, Q-52 and Q-58. iced (b) is the safer project (larger community, 18.2 MB stripped) but leaves terminal, text window and editor to us or to third parties
- Answer: a
- Answered: 2026-12-04

## Q-51
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Is the code split into a UI-free core crate and a thin UI crate, so the toolkit stays replaceable?
- Recommendation: Yes: a Cargo workspace with crates/gvade-core (sessions, ACP, git, GitHub, settings, the domain; no UI dependency, tested headless) and crates/gvade (the UI binary, thin, only views and input). The toolkit can then be swapped without touching the core, and most tests run without a display
- Answer: yes
- Answered: 2026-12-04

## Q-52
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Is the toolkit pinned to an exact version, never alphas, with each upgrade as its own task that re-measures?
- Recommendation: Yes: the toolkit pinned to an exact version (=0.5.4, or iced =0.14.x), Cargo.lock committed, builds with --locked; no alpha or pre-release; each toolkit upgrade is its own task that re-runs the T1 measure script and must stay under the limits
- Answer: yes
- Answered: 2026-12-04

## Q-53
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Is the Rust toolchain pinned in rust-toolchain.toml (1.100.1, edition 2024)?
- Recommendation: Yes: rust-toolchain.toml pinned to 1.100.1 (the box's, the one the spike built with) with rustfmt and clippy, edition 2024; a toolchain bump is its own commit with the check green
- Answer: yes
- Answered: 2026-12-04

## Q-54
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Are the project check's cargo commands fmt --check, clippy -D warnings and test, all --locked, without a release build?
- Recommendation: Yes: check = the five workflow scripts plus cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings and cargo test --workspace --locked. No release build or binary-size check in the check (slow); the size and RAM gates come with T16
- Answer: yes
- Answered: 2026-12-04

## Q-55
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: CI matrix: a) Linux on every push and PR, Windows only on PRs; b) both on every push; c) Windows only on PRs to version/* and main
- Recommendation: a) Linux (ubuntu-24.04) on every push and pull request; Windows (windows-latest) only on pull requests, since in a private repo Windows minutes count double; both run the same cargo commands, with the cargo and target caches
- Answer: a
- Answered: 2026-12-04

## Q-56
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Where does the ADE build and run on the Deck? a) inside gvade-build, host binaries from CI; b) a second box with SteamOS's glibc; c) a toolchain on the host
- Recommendation: a) Develop and run inside the gvade-build box (box binaries need glibc 2.44, SteamOS has 2.43, so they do not run on the host; the spike already ran fine in the box under Wayland); binaries for the host come from CI on ubuntu-24.04 (glibc 2.39) and T16's releases. The box stays as the Deck's dev environment and its setup is written down in the repo
- Answer: a
- Answered: 2026-12-04

## Q-57
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Is the ADR accepted on the Deck figures, with Windows able to reopen it only if it breaks a Q-7 limit?
- Recommendation: Yes: the ADR is accepted on the Deck figures; Windows (Q-48, pending on another machine) can reopen it only if a shell goes over a Q-7 limit there (180 MB idle, 1 s start, 50 MB binary)
- Answer: yes
- Answered: 2026-12-04

## Q-58
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Release profile: lto fat, one codegen unit and strip, to keep the binary under 50 MB?
- Recommendation: Yes: release profile with lto = "fat", codegen-units = 1 and strip = true (the spike had only opt-level 3: Freya 36.4 MB unstripped, 30.6 MB stripped), so the 50 MB limit keeps room for the ADE's own code and grammars
- Answer: yes
- Answered: 2026-12-04

## Q-59
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Terminal: Freya's terminal-pty used directly inside a TerminalPane view of our own, without a VT trait in the core for now?
- Recommendation: Yes: Freya's terminal-pty (freya-terminal 0.5.4 over rio-vt 0.5.29, both MIT) used as is, inside a TerminalPane view of our own in the UI crate; no VT trait of our own in the core until a second backend is really needed (Freya already swapped alacritty_terminal for rio-vt once, and the swap stayed inside Freya)
- Answer: yes
- Answered: 2026-12-04

## Q-60
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Renderer: Freya's defaults (GPU through Skia), with the software fallback left as a known risk and a later task?
- Recommendation: Yes: Freya's default features (winit, gpu through Skia, accessibility); a software-rendering fallback is not built now: the ADR names it as a known risk (weak or broken GPU drivers) and it becomes a task when a real machine needs it
- Answer: yes
- Answered: 2026-12-04

## Q-61
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Layout while Size::flex misbehaves: a) our own layout module from the window size, plus a minimal repro and an upstream issue only if you approve it; b) keep fixed sizes for 1280x800; c) wait for Freya 0.6
- Recommendation: a) Pane sizes computed by one layout module of our own from the window size (resizable window, 1280x800 as the first target, not the spike's fixed sizes), kept until Freya's Size::flex works; first a minimal repro to tell our misuse from a Freya bug, and if it is Freya's, I write the issue text in the repo and you decide whether it is posted upstream
- Answer: a
- Answered: 2026-12-04

## Q-62
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Skia: prebuilt binaries downloaded by rust-skia (locally and in CI, cached), not built from source?
- Recommendation: Yes: Skia comes prebuilt, downloaded by rust-skia's default binary-cache feature (what the spike did: 217 s clean build), locally and in CI, with the download cached in CI; building Skia from source (clang, python, ninja, much slower) is not set up
- Answer: yes
- Answered: 2026-12-04

## Q-63
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Spike cleanup after ADR 0006: remove the per-shell worktrees and branches, keep spike/t1-footprint as the record until T16 and keep the box?
- Recommendation: Yes: when ADR 0006 reaches version/0.0.0, remove the three per-shell worktrees and the local and remote branches spike/t1-freya, spike/t1-iced and spike/t1-tauri (all three are merged into spike/t1-footprint); spike/t1-footprint stays on the remote as T1's record, with its measure script, until T16 rewrites that script into the repo with tests; the gvade-build box stays (Q-56)
- Answer: yes
- Answered: 2026-12-04

## Q-64
- Refs: T2
- Status: answered
- Asked: 2026-12-04
- Question: Credits and licences: CREDITS.md now (Freya, workflow, skills; Skia and rio-vt when depended on) and a generated licence file in every release from T16?
- Recommendation: Yes: CREDITS.md (created now, the sibling repos' format) lists Freya, Galivelop-workflow and Matt Pocock's skills, and gets Skia (BSD-3-Clause) and rio-vt (MIT) when the code depends on them; MIT and BSD ask for their notice in every copy of the binary, so T16 generates the full licence file of every crate (cargo-about) and ships it in each release
- Answer: yes
- Answered: 2026-12-04

## Q-65
- Refs: T3
- Status: answered
- Asked: 2026-12-04
- Question: T3 tokens file: where it lives and its shape?
- Recommendation: a) design/tokens.json at the repo root, the Portal's shape (W3C DTCG: nested groups, $value leaves, $type on the group, themes as color.oscuro and color.claro), self-contained (every value copied, no reference to another repo), with the ADE's names: the Portal neutrals (fondo, superficie, superficie-2, filete, borde-campo, tinta, tinta-2, texto-3) taken from the Portal's base.css (what runs, not its docs), accent (vivo, claro, hondo), the six states, the terminal's 16 ANSI colours plus cursor and selection from GVTerm, sombra, chamfers, letra and espacio steps, the three font families and the 200 ms transition; each token says its origin (portal, gvterm or ade) in $extensions.gvade.origen
- Answer: a
- Answered: 2026-12-04

## Q-66
- Refs: T3
- Status: answered
- Asked: 2026-12-04
- Question: T3: how does the Rust code get the tokens?
- Recommendation: a) A stdlib Python generator, tools/tokens.py, writes crates/gvade-core/src/tokens.rs (one Theme struct with an OSCURO and a CLARO constant, colours as plain RGBA bytes so the core stays free of Freya; gvade turns them into Freya colours); the file is committed and generated-check.py (a generated entry in .claude/gw.json) fails when it is stale. Not chosen: build.rs with serde_json (more dependencies and build time) or parsing the JSON at run time (errors show only when the app runs)
- Answer: a
- Answered: 2026-12-04

## Q-67
- Refs: T3
- Status: answered
- Asked: 2026-12-04
- Question: T3 brand check: what form and what does it reject?
- Recommendation: a) A Rust integration test, crates/gvade/tests/brand.rs, so cargo test runs it on Linux and Windows: it scans every .rs under crates/ except the generated tokens.rs and fails on colour literals (hex strings, Color::from_rgb/argb/hsv, Freya's named colours), blur and backdrop, gradients, corner radius and any shadow not built from the sombra token; a line is exempt when the line above says // brand: allowed, <reason> (the Portal's rule). A second test computes the contrasts of docs/marca.md from the tokens (every state and accent text tone >= 4.5:1 on fondo, superficie and superficie-2, except the light accent on superficie-2, which the sheet already forbids). Emoji and exclamation marks in interface strings wait for the i18n task, where the strings will live
- Answer: a
- Answered: 2026-12-04

## Q-68
- Refs: T3
- Status: answered
- Asked: 2026-12-04
- Question: T3: how are the inherited values (Portal neutrals, GVTerm terminal palette) kept equal to their sources?
- Recommendation: a) tools/tokens.py compare: reads ../Portal-Galivelop/src/estilos/base.css and ../galivelop-terminal/scripts/build_themes.py when they are next to the repo and lists every inherited token whose value differs; run by hand (now, and whenever a sibling's brand changes), not in the check, because CI has no sibling repos and a test that passes by skipping would lie
- Answer: a
- Answered: 2026-12-04

## Q-69
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 tokens: main sessions averaged 105-121k context per call (ceilings 150-167k, cut-off 160k); lower the auto-compaction window?
- Recommendation: yes: lower CLAUDE_CODE_AUTO_COMPACT_WINDOW in .claude/settings.json from 200000 to 150000 (cut-off 160k -> 120k); measure the next phase against the baseline
- Answer: yes
- Answered: 2026-12-04

## Q-70
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 tokens: research docs and docs/marca.md were read whole in the main session (ui-stack.md ~680k dragged over 2 sessions, brand.md 345k, repos.md 216k, marca.md ~300k); add a reading rule?
- Recommendation: yes: one line in AGENTS.md Project rules: docs/research/*.md and docs/marca.md are long, read the section needed (grep -n '^#', then sed -n) or via an Explore subagent; brand values live in design/tokens.json
- Answer: yes
- Answered: 2026-12-04

## Q-71
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 tokens: docs/handoff.md read whole 6-19 times per session (85-234k dragged) and .claude/gw.json whole 7 times in the F0 session (212k); propose a guard to the workflow?
- Recommendation: yes, to the workflow (retro, For Galivelop-workflow): a PreToolUse hook that warns on reading .claude/gw.json or the whole log with cat/Read and names config.py get / recover.py --state
- Answer: yes
- Answered: 2026-12-04

## Q-72
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 tokens: fixed startup is 18-33k tokens per call (~420 main calls in the phase); disconnect unused MCP connectors for this project?
- Recommendation: yes: the person runs /context and disconnects the connectors this project does not use (claude-artifacts, Claude Docs, easel); nothing in the repo changes
- Answer: yes
- Answered: 2026-12-04

## Q-73
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 retro: sweep of the open brand-scan minors as a task for 0.1?
- Recommendation: yes: task T33 in 0.1, sweep of the 5 brand-scan minors in crates/gvade/tests/brand.rs (pending.md lines on hex digits, 0x10ffff, Color::TRANSPARENT, tokens.rs skip, multi-line strings)
- Answer: yes
- Answered: 2026-12-04

## Q-74
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 retro: sweep of the open tools/tokens.py minors as a task for 0.1?
- Recommendation: yes: task T34 in 0.1, sweep of the 5 tools/tokens.py minors (malformed JSON, ASCII/CRLF output, compare copies GVTerm arithmetic, no tests, css_blocks); its tests first
- Answer: yes
- Answered: 2026-12-04

## Q-75
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 retro: T3's brand scan needed 16 serious/medium fixes over two review passes plus 5 open minors; require a sample-case table for scanner checks?
- Recommendation: yes: REVIEW.md rule 'a check that scans source text lists must-flag and must-not-flag samples in its task record and its test runs every one'; the general form to the workflow's task template
- Answer: yes
- Answered: 2026-12-04

## Q-76
- Refs: P0
- Status: answered
- Asked: 2026-12-04
- Question: Phase 0.0 retro: the log's state cells were rewritten with ad-hoc python re.sub several times; propose a handoff.py command to the workflow?
- Recommendation: yes, to the workflow: handoff.py set <field> "text" to rewrite one cell of the state table, instead of ad-hoc python re.sub on docs/handoff.md
- Answer: yes
- Answered: 2026-12-04

## Q-77
- Refs: T3
- Status: answered
- Asked: 2026-12-04
- Question: Take version/0.0.0 to main now (PR p0-release -> version/0.0.0, then PR version/0.0.0 -> main, each merged only with CI green)?
- Recommendation: Yes: everything since 1e90f93 is reviewed (trivial, no findings), the retro is applied and the mark is on f6df320; with CI green, merge p0-release into version/0.0.0 and then open and merge version/0.0.0 -> main
- Answer: sí
- Answered: 2026-12-04

## Q-78
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: How is a repo opened: native folder dialog plus a path field on the welcome screen?
- Recommendation: Yes: the native folder dialog (rfd, already in the build through Freya; XDG portal on Linux, Win32 on Windows) plus a path field on the welcome screen; drag and drop later
- Answer: ok
- Answered: 2026-12-04

## Q-79
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: What opens: any path inside a git working tree opens its top level, linked worktrees as themselves, non-git folders and bare repos refused?
- Recommendation: Yes: any path inside a git working tree opens its top level (git rev-parse --show-toplevel); a linked worktree opens as itself; a folder outside git or a bare repo is refused with a message; no git init in T4
- Answer: ok
- Answered: 2026-12-04

## Q-80
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Git access through the git CLI as a subprocess behind a trait in gvade-core, not libgit2 or gix?
- Recommendation: Yes: the git CLI as a subprocess behind a trait in gvade-core (no libgit2, no gix: no C dependency, no binary growth, same git the workflow scripts use); a missing git is shown as an error
- Answer: ok
- Answered: 2026-12-04

## Q-81
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Several workspaces open at once, in a left rail, each keeping its state?
- Recommendation: Yes: several workspaces open at once, listed in a narrow left rail; switching keeps each one's state (expanded folders, open file), since agent sessions (T7) keep working in a repo you are not looking at
- Answer: ok
- Answered: 2026-12-04

## Q-82
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Recent list as gvade.recent/1 JSON in the app config folder, 20 entries, missing paths dimmed with a remove action?
- Recommendation: Yes: JSON gvade.recent/1 in the app config folder (~/.config/gvade/ on Linux, %APPDATA%\gvade\ on Windows) with path, name, last opened and uses-workflow; at most 20, newest first; a missing path is shown dimmed with a remove action, never dropped silently; adds serde, serde_json and dirs
- Answer: ok
- Answered: 2026-12-04

## Q-83
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: At start, reopen the workspaces open at the last close, else the welcome screen?
- Recommendation: Yes: at start, reopen the workspaces that were open at the last close; with none, the welcome screen (visible grid, recent list, open button and path field)
- Answer: ok
- Answered: 2026-12-04

## Q-84
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: File tree contents: tracked plus untracked-not-ignored files from git ls-files, ignored and .git hidden, folders first, no status marks?
- Recommendation: Yes: the tree lists git ls-files --cached --others --exclude-standard -z (tracked plus untracked not ignored); .git and ignored files hidden in T4; folders first, then files, case-insensitive; no git status marks in T4 (T11)
- Answer: ok
- Answered: 2026-12-04

## Q-85
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Tree refresh on window focus and F5, no file watcher in T4?
- Recommendation: Yes: the tree refreshes when the window gets focus and with F5; no file watcher in T4 (it comes when agents edit, T7/T9)
- Answer: ok
- Answered: 2026-12-04

## Q-86
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Read-only file view: plain monospace with line numbers, no highlighting until T9, with binary, size and encoding limits?
- Recommendation: Yes: plain monospace text with line numbers, read-only, selectable and copyable, virtualized by line; highlighting (freya-code-editor, tree-sitter) comes with T9 and its size is measured there; binary (a NUL in the first 8 KiB) shows 'binary file, N KiB'; over 2 MiB shows the first 2 MiB with a notice; non-UTF-8 is decoded lossy with a notice
- Answer: ok
- Answered: 2026-12-04

## Q-87
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: One file at a time in the view, no tabs in T4?
- Recommendation: Yes: one file at a time in the view (clicking another replaces it), no tabs in T4
- Answer: ok
- Answered: 2026-12-04

## Q-88
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Mark workspaces that use Galivelop-workflow (.claude/gw.json) in the recent list and header, the card being T5?
- Recommendation: Yes: a workspace with .claude/gw.json gets a small 'workflow' mark in the recent list and the workspace header; reading its state is T5
- Answer: ok
- Answered: 2026-12-04

## Q-89
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Interface strings in English, all in one module, ready for T15?
- Recommendation: Yes: interface text in English in T4, every string in one module of the gvade crate, so T15 translates it in one place
- Answer: ok
- Answered: 2026-12-04

## Q-90
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Repos folders: the person names folders whose direct git children the ADE lists like claude-repo.sh (newest commit first, branch, relative time, name filter), next to the dialog and path field of Q-78?
- Recommendation: Yes: the person adds one or more repos folders (such as ~/Desktop/Desarrollos) in the ADE's settings and from the welcome screen; the ADE lists their direct children with .git (one level, like claude-repo.sh), newest last commit first, each with its branch and the relative time of its last commit, and a filter field that takes part of the name; Enter on a single match opens it. On first run the list is empty with an 'add a repos folder' button. Stored with the recent list in the app config folder
- Answer: ok
- Answered: 2026-12-04

## Q-91
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Linked worktrees (a .git file: galivelop-ade-spike, the WMF-* copies, T7 session worktrees) left out of the repos-folder list?
- Recommendation: Yes: linked worktrees (a .git file, not a folder: galivelop-ade-spike, the WMF-* copies, and later the T7 session worktrees) are left out of the repos-folder list; they still open through the dialog or the path field, and T7 shows session worktrees under their repo
- Answer: ok
- Answered: 2026-12-04

## Q-92
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Welcome screen with 'Recent' on top and one 'Repos in <folder>' section per repos folder, without repeating a repo, read in the background on each show?
- Recommendation: Yes: the welcome screen shows two sections, 'Recent' (what was opened in the ADE, Q-82) on top and 'Repos in <folder>' below, one block per repos folder; a repo already in Recent is not repeated below. The repos-folder list is read in the background each time the welcome screen shows (one git log per repo), with no cache
- Answer: ok
- Answered: 2026-12-04

## Q-93
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Layout: workspaces sidebar (220 px, name and branch, T7 nests sessions there), resizable file tree (280 px) and file view?
- Recommendation: Yes: three columns at 1280x800: a workspaces sidebar (220 px; each open workspace by name with its branch under it, the active one marked with the accent bar, an 'Open' entry at the bottom that goes to the welcome screen; T7 nests agent sessions under each workspace), the file tree (280 px, resizable from 200 to 480) and the file view filling the rest; square corners, the grid not drawn
- Answer: ok
- Answered: 2026-12-04

## Q-94
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Closing a workspace from its sidebar entry changes nothing on disk, keeps it in Recent, and the last one closed shows the welcome screen?
- Recommendation: Yes: each sidebar entry has a close action (button on hover and in its context menu); closing changes nothing on disk and keeps the repo in Recent; closing the last one shows the welcome screen
- Answer: ok
- Answered: 2026-12-04

## Q-95
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Workspace header with name, branch or short sha, dimmed path, workflow mark and refresh?
- Recommendation: Yes: a header over the tree and view with the workspace name, its branch (or the short sha when HEAD is detached), the path dimmed, the workflow mark (Q-88) and a refresh button (F5)
- Answer: ok
- Answered: 2026-12-04

## Q-96
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Keyboard: Ctrl+O, tree arrows and Enter, Ctrl+Tab between workspaces, F5; quick open (Ctrl+P) left for a later task?
- Recommendation: Yes: Ctrl+O opens the folder dialog; in the tree Up/Down move, Right expands, Left collapses or goes to the parent, Enter opens the file; Ctrl+Tab and Ctrl+Shift+Tab cycle the open workspaces; F5 refreshes. Fuzzy quick open (Ctrl+P) is a new pending task, not T4
- Answer: ok
- Answered: 2026-12-04

## Q-97
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: A workspace whose path is gone or stopped being a git repo shows a notice with close and remove-from-recent, never removed on its own?
- Recommendation: Yes: an open or recent workspace whose path is gone or is no longer a git repo shows a notice in place of the tree with 'close' and 'remove from recent'; nothing is removed without the person's action
- Answer: ok
- Answered: 2026-12-04

## Q-98
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Repos folders added and removed from the welcome screen, no settings screen in T4?
- Recommendation: Yes: repos folders are added (folder dialog) and removed from the welcome screen, in the header of each 'Repos in <folder>' section; no separate settings screen in T4
- Answer: ok
- Answered: 2026-12-04

## Q-99
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Glossary terms 'Repos folder' and 'Recent list'?
- Recommendation: Yes: glossary terms 'Repos folder' (a folder the person names whose direct git children the ADE lists; avoid workspace folder, root, library) and 'Recent list' (the workspaces opened in the ADE, newest first; avoid history)
- Answer: ok
- Answered: 2026-12-04

## Q-100
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: Responsive across desktop resolutions: logical pixels with the system scale; the Deck's 1280x800 as the design size but a window minimum of 960x600 (1366x768 laptops and a window snapped to half of a 1920 screen fit); the file view takes the extra room; below 1280 px wide the sidebar folds and the tree can be hidden; tested headless at six sizes and two scales?
- Recommendation: Yes: sizes in logical pixels with the system scale factor (Deck 1.0, 1440p 1.25-1.5, 4K 2.0). The 1280x800 of marca.md (Q-43) stays the size each view is designed for, but the window minimum becomes 960x600, because 1366x768 laptops (about 728 px usable height) and a window snapped to half of a 1920 screen (960 px) are below 1280x800; marca.md is updated to say so. Above 1280x800 the file view takes the extra width and height, the sidebar and tree keep their widths (tree resizable 200-480 px). Below 1280 px wide the sidebar folds to a 56 px strip with each workspace's initials (name and branch in a tooltip) and Ctrl+B hides the tree; nothing is cut or overlaps at any size. Tested headless with freya-testing at 960x600, 1280x800, 1366x768, 1920x1080, 2560x1440 and 3840x2160, at scale 1.0 and 2.0; seen by the person on the Deck and on a desktop screen (pending in the record, not claimed by tests)
- Answer: ok, 960x600
- Answered: 2026-12-04

## Q-101
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: The folded strip (56 px) has no close button on its entries. Accept?
- Recommendation: Accept: no room in 56 px; folded entries close from the context menu
- Answer: ok, y además Ctrl+W cierra el workspace activo (chunk J)
- Answered: 2026-12-04

## Q-102
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: The long-press menu opens when the finger lifts after 500 ms, not while held. Accept?
- Recommendation: Accept, and try it on a touch screen: opening while held cannot be cancelled reliably when the list scrolls
- Answer: ok
- Answered: 2026-12-04

## Q-103
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: The ContextMenu key and Shift+F10 on a focused entry open its menu. Keep?
- Recommendation: Keep; chunk J lists them with the shortcuts
- Answer: ok
- Answered: 2026-12-04

## Q-104
- Refs: T4
- Status: answered
- Asked: 2026-12-04
- Question: The workspace screen shows only the oldest notice. Keep?
- Recommendation: Keep: dismissing it reveals the next one
- Answer: ok
- Answered: 2026-12-04

## Q-105
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: File view selection: none by touch, and dragging past the edge scrolls only vertically and only while the pointer moves. Accept?
- Recommendation: Accept and keep as pending: a finger drag has to scroll; revisit after trying it on the Deck
- Answer: ok
- Answered: 2026-12-05

## Q-106
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: File view limits: line numbers scroll sideways with the text, tabs show as spaces (copied as tabs), CRLF copies as LF, tree indentation stops at 8 levels. Accept?
- Recommendation: Accept for 0.1; the fixed line-number gutter stays logged as a minor in pending
- Answer: ok
- Answered: 2026-12-05

## Q-107
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: 'Remove from recent' on a missing workspace leaves it open and hides that button; an unverified repository shows its reason and Close. Accept?
- Recommendation: Accept: closing stays an explicit action
- Answer: ok
- Answered: 2026-12-05

## Q-108
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: Retro P1: send the workflow a proposal to split gw-orchestrate-dealer/SKILL.md (350k tokens dragged)?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-109
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: Retro P2: send the workflow the merge-branch.sh fix for the metrics ledger (false CONFLICT, worktrees left behind)?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-110
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: Retro P3: send the workflow a check that rejects empty decision entry sections at a chunk's merge?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-111
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: Retro P4: send the workflow a change so gw-reviewer does not fork a nested review agent?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-112
- Refs: T4
- Status: answered
- Asked: 2026-12-05
- Question: Retro P5: add T36 to 0.2, a sweep of the six open T4 minors on state persistence?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-113
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Card source: read the workflow's files directly in Rust instead of running its Python scripts?
- Recommendation: Yes: gvade-core parses the log's state table, the questions file and the three keys it needs from .claude/gw.json; no Python needed on the person's machine (Windows), fast, and one parser serves the sibling repos; the --json blocker of Galivelop-workflow stays 'when a panel needs it'
- Answer: ok
- Answered: 2026-12-05

## Q-114
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Which log fields does the card show, given that sibling repos may use other labels?
- Recommendation: Known labels in English and Spanish (task, next step, check, last stable point) on top; every other row of the first state table ('Current state' / 'Estado actual' / 'Status') shown below as label and value, in the log's order, so a repo with other labels still shows its state. With logRows, the row of the workspace's current branch first and the other branches' rows below
- Answer: ok
- Answered: 2026-12-05

## Q-115
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Branch: from git or from the log's Branch cell?
- Recommendation: From git, as the header already shows it; the log's Branch cell is just one more row
- Answer: ok
- Answered: 2026-12-05

## Q-116
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: What does 'check' show on the card?
- Recommendation: The log's Check cell as text; the branch's CI status comes with T12 (GitHub) and running the check from the ADE with T11
- Answer: ok
- Answered: 2026-12-05

## Q-117
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Open questions: what does the card show, and can the person answer from the ADE?
- Recommendation: The number of open questions on the folded card; expanded, each open one with its id, question and recommendation, read-only. Answering from the ADE is a new task (T37, in 0.1 after T5) because it writes the file the way questions.py does
- Answer: ok
- Answered: 2026-12-05

## Q-118
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Add the number of pending items (pendingFile) to the card?
- Recommendation: Yes, only the number of '- ' entries of pendingFile, one line, no list
- Answer: ok
- Answered: 2026-12-05

## Q-119
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Where does the card go, given the 960x600 minimum window?
- Recommendation: A band under the workspace header, folded to one line (task · next step · N open questions · N pending); a click or Ctrl+I expands it to all the fields, at most 50% of the window height with its own scroll; the tree and the file view keep the rest
- Answer: ok
- Answered: 2026-12-05

## Q-120
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: What does a workspace without .claude/gw.json show?
- Recommendation: No band at all
- Answer: ok
- Answered: 2026-12-05

## Q-121
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Paths and broken sources: how are the log, questions and pending files found, and what if one is missing or malformed?
- Recommendation: Read log, questions.path and pendingFile from .claude/gw.json with the workflow's defaults (docs/handoff.md, docs/questions.md, docs/records/pending.md); each source missing or unreadable gives its own notice inside the card and the others still show; a gw.json that cannot be parsed falls back to the defaults with a notice
- Answer: ok
- Answered: 2026-12-05

## Q-122
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Refresh: same triggers as the workspace (F5, window focus), read off the UI thread?
- Recommendation: Yes: with the workspace refresh (F5 and window focus), read off the UI thread; no file watcher (as T4)
- Answer: ok
- Answered: 2026-12-05

## Q-123
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Markdown in the cells (bold, backticks, links): how is it shown?
- Recommendation: Plain text: ** and backticks removed, a link shown as its text; code spans in the data font are left for later
- Answer: ok
- Answered: 2026-12-05

## Q-124
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Show a summary of each repo's state (next step) in the welcome screen's lists too?
- Recommendation: No: the welcome entries keep only the workflow mark; a per-repo summary across repos is a later task
- Answer: ok
- Answered: 2026-12-05

## Q-125
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: gw-opt-tokens P1: until the workflow ships Q-111, every gw-reviewer brief says to review the diff itself and not invoke /code-review (this session it forked a background review of 266k input whose result was never read), recorded in .claude/gw/gw-opt-tokens.md?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-126
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: gw-opt-tokens P2: at the start of a design, read the roadmap row with roadmap.py show and open questions with questions.py instead of sed ranges of roadmap.md, GLOSSARY.md and questions.md (each read 4 times here, ~220k dragged), recorded in .claude/gw/gw-opt-tokens.md?
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-05

## Q-127
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: gw-opt-tokens P3: once a design is closed and recorded, the orchestrating session moves to Sonnet medium (the selector's rule for orchestrating sessions); this session ran 74 calls, 6.05M input, on Opus, about half after the design closed. Block reviews stay on Opus gw-reviewer as the counterweight?
- Recommendation: Yes, as a recommendation the selector line gives once the design record is written
- Answer: ok
- Answered: 2026-12-05

## Q-128
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Retro P4: T38 in 0.2, a workflow card sweep that clears the six open T5 minors in docs/records/pending.md (core: the gw.json failure tests that only match the variant, read_source's stat-then-open, the pending count's '- ' rule against handoff.py; band: the '0 open questions' line when the questions file is missing, bidi and format characters in card text, notices cut to one line)?
- Recommendation: Yes, in 0.2
- Answer: ok
- Answered: 2026-12-05

## Q-129
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Retro P5 (workflow): the gw-orchestrate-dealer brief asks a worker for one red-without-fix.sh run per finding, naming its test, instead of one run over the whole test target, where a test that passes without its fix hides behind the others that go red?
- Recommendation: Yes, to the workflow
- Answer: ok
- Answered: 2026-12-05

## Q-130
- Refs: T5
- Status: answered
- Asked: 2026-12-05
- Question: Retro P6 (workflow): the Stop hook that reports uncommitted changes stays quiet while a dealt subagent is still running (its own commit carries them); this session it asked twice to commit a log the worker was about to commit?
- Recommendation: Yes, to the workflow
- Answer: ok
- Answered: 2026-12-05

## Q-131
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: ¿Cómo escribe el ADE la respuesta: en Rust nativo o ejecutando questions.py answer?
- Recommendation: Rust nativo en gvade-core: relee el archivo, cambia solo Status, Answer y Answered de esa entrada (las líneas desconocidas sobreviven), escribe atómico (temporal + rename) bajo el mismo flock que questions.py (<git dir>/gw/questions.lock, con File::try_lock de std y la espera handoff.lockWait). Un test de oro compara la salida con la de questions.py answer sobre la misma entrada. Sin Python, como en T5 (Q-113)
- Answer: ok
- Answered: 2026-12-05

## Q-132
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: ¿Cómo se responde en la interfaz: por pregunta o con un campo de lote como la CLI?
- Recommendation: Por pregunta, en la banda abierta: un botón 'ok' (acepta la recomendación, escribe 'ok' como haces tú) y un campo de texto con 'Responder' para una respuesta libre. Cada respuesta se escribe al pulsar, sola; no hay campo de lote '5. a, 6. ok'
- Answer: ok
- Answered: 2026-12-05

## Q-133
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: ¿Qué pasa si el archivo cambió desde que se leyó la tarjeta?
- Recommendation: Al escribir se relee el archivo bajo el lock; si la pregunta ya no está abierta (la respondió un agente) o el archivo no se puede leer o escribir, no se toca nada, se muestra un aviso con el motivo y la tarjeta se vuelve a leer. Tras escribir, la tarjeta se relee en el momento
- Answer: ok
- Answered: 2026-12-05

## Q-134
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: ¿El ADE hace commit de la respuesta?
- Recommendation: No hace commit: deja el archivo modificado, como questions.py; el siguiente commit del agente lo lleva. Los commits llegan con T11
- Answer: ok
- Answered: 2026-12-05

## Q-135
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: ¿Qué fecha se escribe en Answered?
- Recommendation: La fecha local del sistema, como date.today() de Python, con una dependencia pequeña para la zona horaria (jiff) solo en gvade-core; si pesa demasiado en la RAM o el binario (límite de T16), la fecha UTC con una nota en el registro
- Answer: ok
- Answered: 2026-12-05

## Q-136
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: Retro T37 P1: un commit hecho mientras corría el push subió sin pasar el pre-push y push.sh dio error. ¿Lo evitamos?
- Recommendation: Sí: una línea en .claude/gw/gw-orchestrate-dealer.md (no hacer commits mientras corre un push) y llevar al workflow que push.sh empuje el sha que comprobó
- Answer: ok
- Answered: 2026-12-05

## Q-137
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: Retro T37 P2: el aviso de revisión pendiente salió varias veces aunque el bloque A estaba revisado, porque su commit no llevaba Findings. ¿Fijamos la regla?
- Recommendation: Sí: una línea en .claude/gw/gw-orchestrate-dealer.md: el commit del log previo a fusionar un bloque revisado lleva Findings: <n>
- Answer: ok
- Answered: 2026-12-05

## Q-138
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: Retro T37 P3: medir binario y RAM en reposo se volvió a escribir desde cero (subagente de 38 llamadas, 2,5M de entrada). ¿Guardamos la medida como herramienta?
- Recommendation: Sí, dentro de T16: guardar en tools/ la medida de tamaño del binario y RAM en reposo, con puntero en docs/build.md
- Answer: ok
- Answered: 2026-12-05

## Q-139
- Refs: T37
- Status: answered
- Asked: 2026-12-05
- Question: Retro T37 P4: ¿barrido de los menores nuevos dentro de T38?
- Recommendation: Sí: sumar a T38 los menores de T37 (cifras no ASCII en questions.rs, la constante ok del botón, el foco tras responder con teclado)
- Answer: ok
- Answered: 2026-12-05

## Q-140
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Which ACP library does gvade-core use: (a) the full agent-client-protocol 5.6.1 (connection, roles, subprocess; async on futures, fast churn: 5 majors in 5 months), (b) only agent-client-protocol-schema 1.22.0 for the wire types plus our own small line-delimited JSON-RPC transport over stdio on threads, like the rest of the core, or (c) our own types?
- Recommendation: b: the schema crate keeps the wire format exact without tying the core to an async runtime or to the connection API's churn; the transport is small (one JSON message per line, ids, requests both ways) and fits the core's threads; pinned with = and wrapped behind our own Agent trait
- Answer: ok
- Answered: 2026-12-05

## Q-141
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: What does T6 deliver: (a) core only, with no UI: the ACP client, the session model in ACP terms and the Claude Code adapter, tested on recorded transcripts and fake agents, plus an ignored test the person runs against the real claude; the session pane comes with T7, or (b) also a minimal session pane (prompt box, streamed text, tool calls)?
- Recommendation: a: T6 is already large (protocol, adapter, transcripts); a pane without worktrees and approvals would be thrown away by T7 and T8; the ignored real-claude test goes under Pending outside the tests
- Answer: ok
- Answered: 2026-12-05

## Q-142
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: How are Claude Code's permission prompts handled in T6, before T8 brings the rules and the approval UI: (a) the adapter runs claude with --permission-prompt-tool stdio from day one and turns each can_use_tool into an ACP session/request_permission, answered in T6 by a policy the caller passes in (tests: allow, deny, cancel), or (b) T6 runs claude in a mode that never asks (plan or read-only) and stdio prompts wait for T8?
- Recommendation: a: it is the only way Claude Code stops before an action, which guard parity (ADR 0004) needs; a T6 policy object is the seam T8 fills with the rules and the UI; cancel answers pending prompts as cancelled, as ACP asks
- Answer: ok
- Answered: 2026-12-05

## Q-143
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Does T6 also build the generic ACP client for agents that speak ACP natively (JSON-RPC over stdio, protocol version 1), tested against a fake ACP agent built in the tests, with a real native ACP agent first used in 0.2 (gvc)?
- Recommendation: Yes: the Claude adapter and the native client meet at the same Agent trait; testing both against it in T6 keeps the trait honest, and a fake ACP agent costs little
- Answer: ok
- Answered: 2026-12-05

## Q-144
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: How does the adapter map Claude Code's tools to ACP tool kinds: as agentclientprotocol/claude-agent-acp does (Read to read; Edit, MultiEdit, Write and NotebookEdit to edit with diff content: absolute path, old text or none for a new file, new text; Bash to execute; Grep and Glob to search; WebFetch and WebSearch to fetch; TodoWrite to a plan update; anything else to other with its raw input)?
- Recommendation: Yes: same mapping as the reference adapter, so Claude sessions look like those of native ACP agents; the table goes in the record and each row gets a fixture case
- Answer: ok
- Answered: 2026-12-05

## Q-145
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Which claude does the ADE run, and how are the fixtures made: (a) the claude found on PATH (a path in the settings later), environment inherited, no API key handling until T13, never reading ~/.claude (ADR 0003); minimum version 2.1.337, read from system/init (claude_code_version), and an older one refused with that reason; fixtures recorded once from claude 2.1.337 by a script under tools/ that I run here with your login (a few short prompts in a throwaway repo, a small amount of your usage), with the version and the command written next to them?
- Recommendation: a: the person's own login of the unmodified binary is what the terms allow; refusing old versions keeps the unverified control protocol to the version we recorded; I record the fixtures only once you say ok
- Answer: ok
- Answered: 2026-12-05

## Q-146
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Where does the trust gate for untrusted repos go (headless claude runs the repo's hooks, .mcp.json servers, skills and CLAUDE.md with no trust dialog, risk R3): (a) into T8 (approvals and guard parity), before any session is offered on a repo the person did not mark as trusted, or (b) a new task of its own in 0.1 before T7?
- Recommendation: a: the gate decides what an agent may run, as approvals do, and no session reaches the person before T7 and T8; T8's row gets it written in
- Answer: ok
- Answered: 2026-12-05

## Q-147
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The recordings show claude 2.1.337 offers no TodoWrite tool by default, so with the adapter's launch flags no plan update ever arrives: (a) the adapter keeps the default launch and maps TodoWrite only when present, or (b) it adds --tools (naming the full tool list) and CLAUDE_CODE_ENABLE_TASKS=false so plans work today?
- Recommendation: a: keep done-when 7 as it is and turn TodoWrite into a plan only when claude offers it; in 2.1.337 it is not offered by default, and forcing it needs --tools, which replaces the session's whole tool list, plus CLAUDE_CODE_ENABLE_TASKS=false; mapping claude's newer task tools to a plan goes to 'Not here' for a later task
- Answer: a
- Answered: 2026-12-05

## Q-148
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: a tool_call_update sends the call's diffs again before the result text. Keep it (a) or send only the result text (b)?
- Recommendation: keep it: in ACP an update's content replaces the earlier one, so leaving the diffs out would erase them when the call completes (author and reviewer agree)
- Answer: a
- Answered: 2026-12-05

## Q-149
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: a Write shows no diff when the target is not a regular file, is not UTF-8, cannot be read or belongs to claude (~/.claude, ~/.claude.json, CLAUDE_CONFIG_DIR; ADR 0003). Keep it (a) or show the new text as a new file (b)?
- Recommendation: a: keep it, with files over 1 MiB under the same rule; a diff without old text would wrongly say the file is new (author and reviewer agree)
- Answer: a
- Answered: 2026-12-05

## Q-150
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: a Write's old text is read from disk when the assistant line arrives, so an auto-allowed Write may race it. Log it as pending (a) or correct it in C2 from tool_use_result.originalFile, under the same size and claude-owned rules (b)?
- Recommendation: a: log it as pending; it only races for auto-allowed Writes, since can_use_tool arrives after the line where the old text is read
- Answer: a
- Answered: 2026-12-05

## Q-151
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: claude's usage is mapped to ACP with the cache tokens inside the total and thought_tokens from thinking_tokens. Keep it (a) or leave the cache out of the total (b)?
- Recommendation: a: keep it
- Answer: a
- Answered: 2026-12-05

## Q-152
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: a policy answering cancelled without cancel() sends deny with interrupt, and the error_during_execution that follows is an error event. Treat it as a cancelled turn too (a) or keep the literal 'after a cancel' (b)?
- Recommendation: a: treat it as a cancelled turn too
- Answer: a
- Answered: 2026-12-05

## Q-153
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: a success result with is_error true (API errors) ends as end_turn, as done-when 12 says. Make it an error event (a) or keep it (b)?
- Recommendation: a: make it an error event
- Answer: a
- Answered: 2026-12-05

## Q-154
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Claude adapter: unknown control_request subtypes are skipped, so claude may wait for an answer. Answer them with a control_response error in a later task (a) or keep skipping them (b)?
- Recommendation: a: answer with a control_response error, in a later task
- Answer: a
- Answered: 2026-12-05

## Q-155
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The glossary defines Turn as one model reply and what the harness does with it (roadmap T19 traces per turn in that sense), but T6's code, following ACP, calls a turn everything from a prompt to its stop reason, with many replies and tool calls. a: change the glossary to ACP's meaning and name the single reply a model call; b: keep the glossary and name the code's turn differently; c: keep both meanings, each qualified (prompt turn, model turn)
- Recommendation: a: redefine Turn as ACP's prompt turn (one prompt and everything the agent does until its stop reason), name the single model reply a model call, and reword T19 to match
- Answer: a
- Answered: 2026-12-05

## Q-156
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: T6 done-when 15 asks for a test on a recording for every mapped row, but two stay tested only on hand-made lines: MultiEdit (claude 2.1.337 did not offer it, even named in --tools) and the text of thinking deltas (every thinking block recorded with haiku was empty). a: accept hand-made lines for those two and note the exception in the record; b: keep T6 open until they are recorded with another model or claude version, spending the person's claude account
- Recommendation: a: accept the hand-made lines for those two and note the exception in done-when 15
- Answer: a
- Answered: 2026-12-05

## Q-157
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: T6 C4 (Q-152): the adapter now ends a turn as cancelled when the policy answers cancelled, assuming claude then sends a result with error_during_execution. No recording shows what claude sends after a deny with interrupt and no interrupt request; only hand-made lines. a: record it with tools/record-claude.py (spends the person's claude account, one short haiku run) and replay it; b: accept the hand-made lines and note it as a third exception in done-when 15
- Recommendation: a: record that case (one short haiku run) and replay it, before closing T6
- Answer: a
- Answered: 2026-12-05

## Q-158
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P1: T6 used 6 compactions (budget 2) and its main session averaged 82k per call. a: project note in .claude/gw/gw-orchestrate-dealer.md: ask for a /clear after each merged and pushed chunk once the context passes 80k (about 6M saved per task; you type /clear more often); b: leave it to the automatic compaction
- Recommendation: a: add the note
- Answer: a
- Answered: 2026-12-05

## Q-159
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P2: the main session read T6.md 46 times and the log 37 times. a: extend the 'Long docs' line of AGENTS.md to task records, the log and the pending file (read by section, not again until they change); b: leave it
- Recommendation: a: extend the rule
- Answer: a
- Answered: 2026-12-05

## Q-160
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P3: three T6 chunks ran to 33-43 calls (about 2.5-3M each), over the ~30 cap. a: project note: plan chunks of one done-when group each (one more start and review per extra chunk); b: leave it
- Recommendation: a: add the note
- Answer: a
- Answered: 2026-12-05

## Q-161
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P4: a T6 replay test passes only because /work/repo/new.txt does not exist on the host. a: add to REVIEW.md 'Project rules': a test reads only what it creates, and a path in a recording is moved into the test's folder; b: leave it
- Recommendation: a: add the rule
- Answer: a
- Answered: 2026-12-05

## Q-162
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P5: a: point the T7 and T8 roadmap rows at the T6 pending observations they must settle (the two adapters differ behind Agent; a TodoWrite asks permission for a call never announced); b: leave the rows
- Recommendation: a: add the pointers
- Answer: a
- Answered: 2026-12-05

## Q-163
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro P6 (sweep): the Claude adapter has the most open T6 minors. a: add T39 to 0.2 with its three minors (write-denied replay reads a real host path; symlink guard of text_before untested; Q-154 unknown control_request unanswered) and the observed behaviour (new result subtype leaves the turn open; close loses the error of a claude dying then; requests stay pending after a policy cancel; blank line ends the session; assistant text without deltas lost); b: T39 with the three minors only; c: no sweep
- Recommendation: a: T39 with the minors and the behaviour observations
- Answer: a
- Answered: 2026-12-05

## Q-164
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The agent branch origin/agent/T6-policy-recording is still on the remote; its commit cb32857 is contained in t6-acp-core. a: delete the remote branch; b: keep it
- Recommendation: a: delete it
- Answer: a
- Answered: 2026-12-05

## Q-165
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The Linux check of PR #10 does not start (GitHub billing); Windows is green and the full check passed locally on 427152f. a: fix billing and rerun; b: accept the local check as checked only locally
- Recommendation: a: fix billing and rerun (moot if the repository goes public, where Actions minutes are free)
- Answer: a
- Answered: 2026-12-05

## Q-166
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Anonymising this repository alone does not hide the owner: 15 other public repositories of the account carry the real name or email in their commits and the GitHub profile shows the real name. a: anonymise and publish this one now, the rest later; b: include all public repositories; c: drop the anonymisation and publish as is
- Recommendation: a: finish this repository now and treat the others as a separate task
- Answer: a
- Answered: 2026-12-05

## Q-167
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: How to publish with an anonymised history. a: new public repository with the rewritten history, the current one renamed and kept private (PRs #1-#10 stay private, PR #10 is reopened); b: force-push over this repository (the old commits stay reachable through the refs of PRs #1-#10); c: as b after GitHub Support purges those refs; d: new repository with a single commit and no history
- Recommendation: a: new public repository, the current one renamed and kept private
- Answer: a
- Answered: 2026-12-05

## Q-168
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: There is no LICENSE file. a: MIT; b: Apache-2.0; c: none (all rights reserved)
- Recommendation: a: MIT, Copyright (c) 2026 Zeldris
- Answer: a with the copyright line of the person's other repositories instead of the recommended one
- Answered: 2026-12-05

## Q-169
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The docs describe private repositories (galivelop-developer, galivelop-evaluator and two more). a: remove the notes on those two others from the whole history; b: publish as is; c: remove every research note on private repositories from the history
- Recommendation: a: drop the notes on those two others from the whole history, keep the rest
- Answer: a
- Answered: 2026-12-05

## Q-170
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Publishing cannot be undone in practice: code, whole history, log, questions, research, brand and token metrics become visible, and clones, forks and caches cannot be recalled. a: understood, publish once the previous answers are applied; b: prepare everything and do not publish yet
- Recommendation: a, once the GitHub email settings are on
- Answer: a. Both of the person's addresses (the one in `LICENSE` and the GitHub account's) may be public: the GitHub email settings are not needed
- Answered: 2026-12-05

## Q-171
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: The public front page is main, 101 commits behind version/0.1.0 and without a LICENSE. a: add the LICENSE to main now; b: leave main as it is until 0.1.0 reaches it
- Recommendation: a: a one-file pull request with LICENSE to main right after publishing, as an exception to the branch flow, merged with green CI
- Answer: a
- Answered: 2026-12-05

## Q-172
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: Retro of the publication (docs/records/retro-2026-12-05-publish.md on license-main), needed before the LICENSE goes to main. a: P1 (test TMPDIR out of /tmp) applied in the next work branch, P2 sent to the workflow, P3 no rule; b: only P2; c: reject all
- Recommendation: a
- Answer: a
- Answered: 2026-12-05

## Q-173
- Refs: T6
- Status: answered
- Asked: 2026-12-05
- Question: PR #1 (T6, t6-acp-core into version/0.1.0). a: merge it once its CI is green; b: wait
- Recommendation: a
- Answer: a
- Answered: 2026-12-05

## Q-174
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: T7 scope: a: core (worktrees, branches, session list, adapter contract) plus a session pane with per-request approvals; b: core and cleanup view only, the pane later; c: a, plus a model and effort picker
- Recommendation: a: core plus a session pane (prompt box, streamed text, tool calls one line each with their status, the plan, stop button, spend at turn end); each permission request shown in the pane with the agent's own options, answered by the person one by one; T8 adds rules and guards over it. Model and effort stay claude's default (picker later)
- Answer: ok
- Answered: 2026-12-05

## Q-175
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Where does a session's worktree go: a: sibling folder <parent>/<repo>.sessions/<name>; b: the app data dir; c: <repo>/.claude/worktrees/<name>, as Claude Code --worktree and the workflow's subagents do
- Recommendation: a: a sibling folder <parent>/<repo>.sessions/<name>: short paths (Windows MAX_PATH with cargo target dirs), nothing written inside the repo, not listed by repos folders (not a git repo itself); app data dir paths are long, and <repo>/.claude/worktrees needs an ignore entry in every repo
- Answer: ok
- Answered: 2026-12-05

## Q-176
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Session name, branch and base: a: name asked at creation (task id or s<n> prefilled), branch <agent prefix><name>, cut from the workspace's current HEAD recorded as base; b: generated name with no dialog; c: the person picks the base branch too
- Recommendation: a: the new-session dialog asks for a short name, prefilled with the log's task id in a workflow repo, else s<n>; branch <prefix><name> with prefix branchPrefixes.agent of a workflow repo, else agent/; cut from the workspace's current HEAD, which is recorded as the session's base; a name already used as branch or folder is refused
- Answer: ok
- Answered: 2026-12-05

## Q-177
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Settling the T6 observation (Q-162): a: one contract for both adapters on the Agent trait, tested by one sequence over both (version fails start_session, session_id None until told, Protocol after a malformed line); b: document the differences and leave the code
- Recommendation: a: one contract for both adapters, written on the Agent trait and run by one test sequence over both (fake agents): a wrong or missing agent version fails start_session (Claude runs claude --version first); session_id stays None until the agent tells it, documented, and the ADE keys sessions by its own id; after a malformed line every call returns Protocol naming the line, in both
- Answer: ok
- Answered: 2026-12-05

## Q-178
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Sessions after a restart: a: kept in the app state file and shown as ended, worktree openable, no resume; b: also resume the conversation (claude --resume, ACP session/load) in T7
- Recommendation: a: sessions recorded in the app state file (schema bump): id, repo, name, branch, base, worktree, agent, created, ended; after a restart every session shows as ended (no resume and no transcript until T14 and session/load), its worktree still openable as a workspace
- Answer: ok
- Answered: 2026-12-05

## Q-179
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Cleanup view: a: ended sessions of the active workspace with merged, dirty and unpushed state; remove worktree and branch, a second confirmation forces an unmerged or dirty one; forget a missing one; b: remove only merged and clean sessions, the rest by hand
- Recommendation: a: the cleanup view lists the ended sessions of the active workspace: branch, base, merged into base or not, uncommitted changes, commits not pushed; remove = git worktree remove + git branch -d; an unmerged or dirty one asks a second confirmation naming what is lost, then forces; a session worktree missing on disk is offered to forget
- Answer: ok
- Answered: 2026-12-05

## Q-180
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Closing the app or a workspace with running sessions: a: close them (asking first if a turn is running), worktrees and branches stay; b: keep the agents running in the background
- Recommendation: a: closing the app or the workspace ends its running sessions with close(); if a turn is in progress it asks first; worktrees and branches stay
- Answer: ok
- Answered: 2026-12-05

## Q-181
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Worktree location, reopening Q-175 with the research: a: <repo>/.claude/worktrees/<name> plus a .git/info/exclude entry where it is not ignored; b: keep the sibling folder <parent>/<repo>.sessions/<name>
- Recommendation: a: <repo>/.claude/worktrees/<name>: the workflow's merge-branch.sh and doctor.py clean and check only there, Claude Code and its desktop app use it, workflow repos already ignore it; in a repo that does not, the ADE adds it to .git/info/exclude (local, never committed). Replaces Q-175 a
- Answer: ok
- Answered: 2026-12-05

## Q-182
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Session name in a workflow repo: a: <task id>-<topic> (branch agent/<id>-<topic>, D16 Refs), prefilled with the log's task id and a dash; b: the task id alone
- Recommendation: a: in a workflow repo the name is <task id>-<topic> (D16 reads the task id from agent/<id>-<topic> for Refs), the dialog prefilled with '<log task id>-'; elsewhere s<n>; branch agent/<name>
- Answer: ok
- Answered: 2026-12-05

## Q-183
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Lock a live session's worktree (workflow D136, Claude Code does it): a: git worktree lock with gvade, pid and session id, unlocked at end, stale locks offered to unlock in the cleanup view; b: no lock
- Recommendation: a: git worktree lock --reason 'gvade <pid> <session id>' while the session runs, unlocked when it ends; the cleanup view refuses a lock held by a live gvade process and offers to unlock a stale one (dead pid)
- Answer: ok
- Answered: 2026-12-05

## Q-184
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Creating a session while the workspace has uncommitted changes: a: cut from HEAD and say the session will not see them; b: refuse, as gvc does; c: carry them over, as Codex does
- Recommendation: a: cut from HEAD anyway; the dialog says the workspace has uncommitted changes and that the session will not see them
- Answer: ok
- Answered: 2026-12-05

## Q-185
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Setup of a new worktree: a: copy what .worktreeinclude matches, warn on an absolute core.hooksPath, setup commands later with the repo manifest; b: also a setup command per repo in T7; c: nothing
- Recommendation: a: on creation copy the files that .worktreeinclude matches and git ignores (same file as Claude Code and Codex); warn when core.hooksPath is absolute (the session would run the main checkout's hooks); setup commands, ports and shared build caches wait for the repo manifest
- Answer: ok
- Answered: 2026-12-05

## Q-186
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Merged detection in the cleanup view: a: merge-base --is-ancestor against the base, git branch -d as backstop, PR state with T12; b: also the PR state through gh in T7
- Recommendation: a: merged = git merge-base --is-ancestor <branch> <base> (as the workflow's doctor.py), with git branch -d refusing as the backstop; squash merges show as not merged until T12 reads the PR state through gh
- Answer: ok
- Answered: 2026-12-05

## Q-187
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Session states and their marks: a: running ●, needs input ◌, idle ✓, ended, failed ✗ in GVTerm's status colours, unknown never guessed; b: only running and ended
- Recommendation: a: states running (celeste ●), needs input: an approval waits (amber ◌), idle: turn over, session open (green ✓), ended (ink, no icon), failed (magenta ✗); unknown shown as unknown, never guessed; GVTerm's status colours and icons, no spinner
- Answer: ok
- Answered: 2026-12-05

## Q-188
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Where sessions live in the window: a: under their workspace in the sidebar, the pane in the main area instead of the file view, the tree shows the session's worktree; b: a separate sessions screen; c: a split beside the file view
- Recommendation: a: sessions listed under their workspace in the sidebar; selecting one puts its pane in the main area instead of the file view and the tree pane shows its worktree; Esc or the workspace row returns to the file view
- Answer: ok
- Answered: 2026-12-05

## Q-189
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How an approval looks: a: an amber bordered box in the pane with the agent's options as buttons and 1..n keys, the session row amber, nothing answered without the person; b: a modal dialog
- Recommendation: a: each permission request is an amber bordered box in the pane with the agent's options as buttons, 1..n as keys; the session row turns amber; nothing is answered without the person (fails closed)
- Answer: ok
- Answered: 2026-12-05

## Q-190
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Rules the ADE gives the agent: a: none, the repo's own instructions and hooks apply; b: prepend the workflow's subagent rules (no push, no log edits, WIP commits)
- Recommendation: a: the ADE injects no rules: the session follows the repo's own instructions (AGENTS.md, CLAUDE.md, hooks) as Claude Code run by hand does
- Answer: ok
- Answered: 2026-12-05

## Q-191
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Safety of a forced removal: a: keep the tip and the uncommitted changes under refs/gvade/removed/<name>, restorable or purged from the cleanup view; b: no copy, the second confirmation is enough
- Recommendation: a: before a forced removal the ADE keeps the branch tip and a commit of the uncommitted changes under refs/gvade/removed/<name>, listed in the cleanup view to restore or purge; no archive state
- Answer: ok
- Answered: 2026-12-05

## Q-192
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Worktrees the ADE did not create: a: listed in the cleanup view, marked, removable with the same rules, never removed on their own; b: ignored
- Recommendation: a: the cleanup view also lists worktrees under .claude/worktrees/ the ADE did not create (Claude Code, workflow subagents) and gvade worktrees missing from the state, marked as such, removable with the same rules; nothing is removed on its own
- Answer: ok
- Answered: 2026-12-05

## Q-193
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How are sessions stored in the app state file, whose loader sets aside any file not of its schema?
- Recommendation: a: bump the state file to gvade.recent/2, which reads a /1 file as /2 with no sessions (a /1 file is not set aside); each session record holds the ADE id, name, agent, workspace root, worktree path, branch, base commit, created and ended times, last state and the agent's session id when known
- Answer: ok
- Answered: 2026-12-06

## Q-194
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Which agents can a session run in T7?
- Recommendation: a: Claude Code through its adapter, plus a small built-in table of ACP agents (Gemini CLI, opencode, Codex through codex-acp) shown when their program is on PATH; custom commands wait for the per-repo config; agents not tried on a device are pending outside the tests
- Answer: ok
- Answered: 2026-12-06

## Q-195
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: What does the new-session dialog ask and show?
- Recommendation: a: the dialog asks agent, name (prefilled, Q-182) and an optional first prompt, shows the base (HEAD and its short hash) and the notices of Q-184 and Q-185; Enter creates, Esc cancels
- Answer: ok
- Answered: 2026-12-06

## Q-196
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How does the session pane render what the agent sends?
- Recommendation: a: plain wrapped text for messages (markdown rendering is a later task); a tool call is one line with its kind as a neutral tag, its title and its state icon; the plan as a checklist; thoughts folded under one line; the pane follows the end unless the person scrolled up
- Answer: ok
- Answered: 2026-12-06

## Q-197
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How does the person write to and stop a session?
- Recommendation: a: input box at the bottom; Enter sends, Shift+Enter breaks the line; while a turn runs the box stays writable but Send waits (no queue); a Stop button and Ctrl+C with no selection cancel the turn
- Answer: ok
- Answered: 2026-12-06

## Q-198
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How does a session that needs the person get attention when its pane is not shown?
- Recommendation: a: a session needing input shows amber in the sidebar and the window title counts sessions waiting; no system notification in T7
- Answer: ok
- Answered: 2026-12-06

## Q-199
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Does T7 need a trust gate before running an agent in a repo, given headless agents load the repo's hooks, MCP servers and instructions (Q-146)?
- Recommendation: a: no trust gate in T7: sessions start only in workspaces the person opened, and T8 (the gate) closes before 0.1 is released; the record says so
- Answer: ok
- Answered: 2026-12-06

## Q-200
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: What spend does a session show?
- Recommendation: a: the pane header shows the session's running cost when the agent reports it and 'unknown' otherwise; the ADE writes no ledger rows; spend per task waits for T14
- Answer: ok
- Answered: 2026-12-06

## Q-201
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: Is there a limit on sessions running at once?
- Recommendation: a: no limit on sessions at once in T7; the sidebar shows how many run per workspace; a limit comes only if measurements on the Deck ask for it
- Answer: ok
- Answered: 2026-12-06

## Q-202
- Refs: T7
- Status: answered
- Asked: 2026-12-05
- Question: How is T7 split into chunks?
- Recommendation: a: four chunks: A core sessions (create, lock, remove, records, state /2), B the adapter contract over both adapters, C the session pane and the new-session dialog, D the cleanup view; each with its own review
- Answer: ok
- Answered: 2026-12-06

## Q-203
- Refs: T7
- Status: answered
- Asked: 2026-12-06
- Question: T7 D2b: Forget in the cleanup view drops the session record but not git's worktree entry (git worktree prune would), because core's forget_entry is private and remove() also deletes the branch. a) add a public core::session::cleanup::forget(git, record) and call it from a job; b) leave the git entry (git prunes it on its own after gc.worktreePruneExpire) and say so in the view.
- Recommendation: a: add a small public core function (forget_entry plus a check against the worktree list, like drop_worktree), called from a job; the session record and the git entry go together
- Answer: a
- Answered: 2026-12-06

## Q-204
- Refs: T7
- Status: answered
- Asked: 2026-12-06
- Question: T7 retro P3: open T40 in 0.2, a session-model sweep of crates/gvade/src/model.rs? a) the ten T7 minors b) also the six T4 ones c) no
- Recommendation: a: yes, the ten T7 minors of model.rs (pending lines 120, 124, 131, 140, 150, 160, 161, 167, 172, 173); the T4 ones stay
- Answer: a
- Answered: 2026-12-06

## Q-205
- Refs: T7
- Status: answered
- Asked: 2026-12-06
- Question: T7 retro P4: add a REVIEW.md rule 'no blocking I/O (child stdin, git, fs) under model.write() on the UI thread; it goes in a job' (found twice in T7 only as a minor)? a) yes b) no
- Recommendation: a: yes, one bullet under Project rules
- Answer: a
- Answered: 2026-12-06

## Q-206
- Refs: T7
- Status: answered
- Asked: 2026-12-06
- Question: T7 retro P5: send the worker call cap (a hook that stops a worker past ~35 calls) and the chunk size rule to the workflow? a) yes b) no
- Recommendation: a: yes, move pending 178-179 into the retro's For Galivelop-workflow section
- Answer: a
- Answered: 2026-12-06

## Q-207
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: Where do T8 approval rules live and who applies them: a: the ADE makes every agent ask and applies one set of rules itself (repo .claude/settings.json permissions plus personal overrides per repo in the app data folder), what is left goes to the person; b: each agent applies its own rules and the ADE only answers what reaches it
- Recommendation: a: one rule engine in gvade-core for every agent: the ADE forces each agent to ask (Claude: default mode plus injected ask rules for Edit, Write, MultiEdit, NotebookEdit and Bash via --settings; Gemini: session/set_mode default; opencode: edit and shell set to ask through its config env; Codex: see the next question), then resolves each request with deny > ask > allow from .claude/settings.json permissions plus a personal file per repo in the app data folder; what no rule resolves goes to the person. settings.local.json is read as personal, never written
- Answer: ok
- Answered: 2026-12-07

## Q-208
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: How do the workflow guards run for agents other than Claude (ADR 0004): a: the ADE runs the repo's PreToolUse hook commands itself with Claude-shaped hook JSON mapped from the ACP request; b: ask Galivelop-workflow for guard entry points outside Claude Code's hook runner and wait for them
- Recommendation: a: run the repo's PreToolUse hooks from .claude/settings.json for ACP agents, with Claude-shaped JSON on stdin (execute -> Bash with rawInput.command; edit -> Edit/Write with the path from locations), honouring deny/ask/allow and exit 2 (block, with the hook's message shown); Claude runs them itself, so the ADE does not repeat them; when the input cannot be built (Gemini shell has no rawInput), the request goes to the person marked 'guards not run'. No workflow change needed now
- Answer: ok
- Answered: 2026-12-07

## Q-209
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: Codex (codex-acp) has no mode where every shell command asks: a: Codex sessions run in its read-only mode, as ADR 0004 says for agents that cannot be stopped; b: let it run in workspace-write and accept the weaker guarantee
- Recommendation: a: Codex sessions start in its read-only mode (every write asks; read-only commands run unasked, which cannot change the worktree), and the session header says 'read-only: Codex cannot ask before every command'; a later task can lift it if execpolicy asks are verified
- Answer: ok (for now; a real test with Codex is logged as pending for when the ADE versions close, to look for a way to make every Codex action ask; the first MVP is Claude)
- Answered: 2026-12-07

## Q-210
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: Trust gate for repos (Q-146): a: per workspace, listing the per-agent repo files that exist with their hash, asked before the first session and again when a hash changes, no session until trusted; b: one trust flag per workspace with no file list; c: also offer a session with the repo's config turned off (claude --setting-sources user, OPENCODE_DISABLE_PROJECT_CONFIG, Gemini untrusted)
- Recommendation: a: a gate per workspace (repo root): before the first session, list the files each offered agent loads from the repo (table Q3 of docs/research/approvals.md) that exist, with their hash, and ask to trust; hashes kept in the app data folder; a change in any of them asks again before the next session starts (running sessions are not stopped, the pane says the config changed). No session until trusted; running with the repo config off goes to 'Not here'
- Answer: ok
- Answered: 2026-12-07

## Q-211
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: Where does 'allow always' go: a: into the ADE's personal rules for that repo, never into the agent's or the repo's files; b: pass it to the agent (Claude updatedPermissions to session or localSettings, opencode always)
- Recommendation: a: the person's 'always' becomes an allow rule in the personal file of that repo (app data), shown and removable in settings later; the ADE never sends updatedPermissions to Claude nor writes the repo's settings files
- Answer: ok
- Answered: 2026-12-07

## Q-212
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: The TodoWrite permission request for a call never announced (Q-162): a: the adapter allows TodoWrite and Task* by itself; b: show it to the person as any other request
- Recommendation: a: the Claude adapter allows TodoWrite and the Task* tools at once without asking the person (they have no side effects and docs say they need no permission), and the record says why (Q-162)
- Answer: ok
- Answered: 2026-12-07

## Q-213
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: Agent modes that approve by themselves: a: not offered in 0.1 (all approval goes through the ADE's rules); b: offered with a warning that guards may not run
- Recommendation: a: in 0.1 the ADE does not offer the agents' auto-approve modes (Claude acceptEdits/bypassPermissions/auto, Gemini auto_edit/yolo, Codex agent/full-access); the person gets speed from rules and 'always' instead, so guards never get skipped
- Answer: ok
- Answered: 2026-12-07

## Q-214
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust list: table Q3 names no exact folder for Gemini's extensions and .toml commands nor Claude's subagents; the worker used .gemini/extensions, .gemini/commands and .claude/agents. Keep them?
- Recommendation: Confirm: .gemini/extensions, .gemini/commands and .claude/agents (folders, hashed whole)
- Answer: ok
- Answered: 2026-12-07

## Q-215
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust list: left out what is not a file of the workspace (@skills-dir plugins, AGENTS.md of parent folders, opencode 'instructions' globs, Codex skills marked [U]). Log as pending?
- Recommendation: Log them as pending (outside the workspace or [U]); the gate lists only files inside the workspace
- Answer: ok
- Answered: 2026-12-07

## Q-216
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust list: trust is one path→hash map per workspace. Listing only the offered agents marks an uninstalled agent's files as Gone and asks again. a) keep the offered agents only (as done-when 9 says) b) all four agents of table Q3
- Recommendation: b: compute the list over the four agents of table Q3, not only the offered ones, so an agent installed or removed does not re-ask for files already trusted; one path→hash map per workspace stays
- Answer: b
- Answered: 2026-12-07

## Q-217
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 C Claude: no recording shows Claude changing mode after init; the worker assumed system/status.permissionMode (the SDK's SDKStatusMessage) and tests use hand-made lines. Log a real-install check as pending?
- Recommendation: Log as pending: record a real mode change from Claude (who: the person, on the Deck) and fix the parser if the line differs
- Answer: ok
- Answered: 2026-12-07

## Q-218
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 C Claude: --settings gets inline JSON; nobody checked that a Windows .cmd shim passes it intact. Log it as a Windows pending check?
- Recommendation: Add it to T8 'Pending outside the tests' (Windows machine); if the .cmd shim mangles the JSON, switch to a temp file
- Answer: ok
- Answered: 2026-12-07

## Q-219
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 C Claude: Task (subagent tool) is not in the auto-allowed list, only TodoWrite and TaskCreate/Get/List/Update. Keep it so?
- Recommendation: Keep Task (the subagent tool) asking: it starts an agent that can edit; only the to-do tools Q-212 names skip the person
- Answer: ok
- Answered: 2026-12-07

## Q-220
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 A rules: .claude/settings.local.json is read from the workspace (where Claude keeps it), not from the config folder. Keep it so?
- Recommendation: Yes: read the workspace's own .claude/settings.local.json (where Claude keeps it, gitignored), from the workspace root, not the session worktree; T8.md is reworded to say so
- Answer: ok
- Answered: 2026-12-07

## Q-221
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 A rules: an unreadable rules file gives a notice and turns off all allow rules while it lasts (fail closed). Confirm?
- Recommendation: Confirm: an unreadable rules file gives a notice and turns off every allow rule (fail closed); deny and ask rules of readable files still apply
- Answer: ok
- Answered: 2026-12-07

## Q-222
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust: the trust list hashes hook command lines, not the scripts they run, so editing .claude/hooks/x.sh after trusting changes nothing. Hash the scripts a hook names too?
- Recommendation: Yes: hash the script files a hook command line names when they sit inside the workspace (path argument resolved against the workspace); a script outside it is marked like an outside symlink
- Answer: ok
- Answered: 2026-12-07

## Q-223
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust: table Q3 misses Claude's CLAUDE.local.md, .claude/CLAUDE.md and .claude/rules/, and Gemini's context.fileName. Add them?
- Recommendation: Yes: add CLAUDE.local.md, .claude/CLAUDE.md, .claude/rules/ and Gemini's context.fileName (read from its settings) to the Q3 table and the list
- Answer: ok
- Answered: 2026-12-07

## Q-224
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust: a symlink that leaves the workspace is recorded as outside:<target>, so the person can trust it but a change of the outside content is not detected. Keep that, or never trust such a link?
- Recommendation: Keep it trustable, but list it in the dialog as 'outside the workspace: <target>, its content is not checked'; the person decides
- Answer: ok
- Answered: 2026-12-07

## Q-225
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D trust: on Windows the rename of trust.json has no retry when another process holds the file open. Log as pending for the Windows checks?
- Recommendation: Log as pending: the Windows-held-file retry goes with the Windows checks of T8
- Answer: ok
- Answered: 2026-12-07

## Q-226
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 A2: a Bash command containing '*' gets no 'Always' rule (no escape exists in Claude's Bash syntax). Should the box hide 'Always' in that case?
- Recommendation: Yes: chunk E hides 'Always' for a Bash command with '*' (Claude's Bash rules have no escape for it), and keeps allow-once
- Answer: ok
- Answered: 2026-12-07

## Q-227
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 A2: approving a Write call with 'Always' saves Write(<path>), not Edit(<path>). Keep it so?
- Recommendation: Keep Write(<path>): it is narrower than Edit(<path>), which Claude also applies to writes
- Answer: ok
- Answered: 2026-12-07

## Q-228
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D2a: a hook script outside the workspace is listed only if it exists and is a regular file; '~/...' always. Keep it so?
- Recommendation: Keep it: an outside hook script is listed only when it exists as a regular file (so /dev/null is not), '~/...' always; /usr/bin/python3 shows as 'outside'
- Answer: ok
- Answered: 2026-12-07

## Q-229
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D2b: which Gemini user/system settings files does the gate read for context.fileName?
- Recommendation: Both: ~/.gemini/settings.json and /etc/gemini-cli/settings.json, so a context.fileName set there is listed too
- Answer: ok
- Answered: 2026-12-07

## Q-230
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 D2b review (serious): the gate hashes the root's working tree, but the agent runs in a new worktree checked out from HEAD, so an uncommitted edit or deletion of a committed hook/CLAUDE.md hides what the session really reads. How should the gate cover it? a) gate after creating the worktree (root + worktree files, Cancel removes the worktree); b) before creating it, also hash HEAD's version of each agent file and list it when it differs; c) refuse to start while agent files have uncommitted changes
- Recommendation: a) After creating the session worktree, gate the root's files plus the new worktree's files (keyed by the root, worktree entries shown apart); the dialog shows both; Cancel removes the new worktree
- Answer: a
- Answered: 2026-12-07

## Q-231
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 E/B: when an allow rule matches a request, should the guards of chunk B still run before the agent gets its allow-once?
- Recommendation: Still run them: an allow rule settles only the person's part; guards run after it, as Claude's PreToolUse hooks run before its own allow rules
- Answer: ok 232. ok
- Answered: 2026-12-07

## Q-232
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 E1: rules are re-read from the workspace root on every request, so an allow rule added to .claude/settings.json after the trust dialog applies without the person seeing it. How should a mid-session change be treated?
- Recommendation: Re-read per request, but a workspace settings file whose content differs from what the trust dialog recorded is skipped with a notice ("not checked") until the person trusts it again; the personal file (where 'Always' writes) is always read
- Answer: ok
- Answered: 2026-12-07

## Q-233
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 E2a: the 'Always' button has no key, while the agent's options have digits 1..9. Should it get one?
- Recommendation: Yes: the next free digit after the agent's options (shown in the button label), so the box stays keyboard-only like the rest
- Answer: ok
- Answered: 2026-12-07

## Q-234
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 E2a: Q-227 (Always on a Write saves Write(<path>)) is never reached from ACP, because the request mapping turns every edit into Edit. Leave it so, or map Claude's Write calls to Write?
- Recommendation: Leave it: ACP edits map to Edit, so Always saves Edit(<path>) for them; Write(<path>) applies only where a request arrives as Write (Claude's own shape). Note it in T8.md under done-when 12
- Answer: ok
- Answered: 2026-12-07

## Q-235
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 E2b: Codex 'workspace-write' runs commands inside its sandbox without asking. Should a mode update to it also show the auto-approve warning?
- Recommendation: Yes, warn on Codex workspace-write too: it runs sandboxed commands without asking, which is what the warning is for; opencode has no auto-approve mode id to warn on (its asks come from its config env, chunk C)
- Answer: ok
- Answered: 2026-12-07

## Q-236
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 B1: the guard runner added the regex crate to gvade-core (Cargo.toml, one line in Cargo.lock) for Claude's regex hook matchers. Keep it?
- Recommendation: Keep it: regex 1.13.2 was already in Cargo.lock (no new package) and Claude's matchers are regexes such as mcp__.*; hand-written matching would cover only part of them
- Answer: ok
- Answered: 2026-12-08

## Q-237
- Refs: T8
- Status: answered
- Asked: 2026-12-07
- Question: T8 B2: hooks are read only from the workspace's .claude/settings.json. Should the ADE also run PreToolUse hooks from .claude/settings.local.json and/or the person's ~/.claude/settings.json?
- Recommendation: B2 also reads hooks from the workspace's .claude/settings.local.json, through the same trusted read (the trust gate already hashes it), as Claude does; the person's user-level ~/.claude/settings.json stays out for 0.1 (logged as pending)
- Answer: ok
- Answered: 2026-12-08

## Q-238
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: opencode's current docs (V2) name the permission key `permissions` (array of {action, resource, effect}, action `shell`, per-agent `agents.<id>.permissions`); we send the V1 form (`permission`, `bash`, `agent.build/plan.permission`). opencode is not installed here, so which form the person's opencode reads is unchecked. a) send both forms; b) V2 only; c) keep V1 and check on the real agent
- Recommendation: a) send both forms in OPENCODE_CONFIG_CONTENT (V1 permission/bash + V2 permissions/shell array), if opencode ignores unknown keys; check on the real agent stays in pending
- Answer: a
- Answered: 2026-12-08

## Q-239
- Refs:
- Status: answered
- Asked: 2026-12-08
- Question: gw-update 0.10.2: ¿dónde se aplica? a) en t8-approvals (rama actual), b) rama nueva gw-update-0.10.2 desde t8-approvals con su propio PR, c) rama nueva desde origin/version/0.1.0 con su propio PR
- Recommendation: a) aplicar en t8-approvals, en un commit propio: es un parche (0.10.1→0.10.2), los ganchos nuevos rigen ya para el resto de T8 y viaja en el PR de T8 a version/0.1.0; review-scope --workflow deja fuera las copias
- Answer: a
- Answered: 2026-12-08

## Q-240
- Refs:
- Status: answered
- Asked: 2026-12-08
- Question: gw-update 0.10.2: ¿borro de .claude/settings.json la entrada PreToolUse vieja de review-before-main.sh, que queda duplicada tras el merge?
- Recommendation: sí: el merge añade la entrada nueva '^mcp__.*github.*__|^Bash$' con review-before-main.sh y deja la vieja '^mcp__github__(...)$|^Bash$' con el mismo comando, así que el guardián correría dos veces en cada Bash; borrar la vieja
- Answer: ok
- Answered: 2026-12-08

## Q-241
- Refs:
- Status: answered
- Asked: 2026-12-08
- Question: gw-update 0.10.2: ¿paso core.hooksPath de ruta absoluta a relativa?
- Recommendation: sí: git config core.hooksPath .githooks (relativa); con la ruta absoluta cada worktree de subagente corre los ganchos del checkout principal (otra rama). Solo cambia .git/config local
- Answer: ok
- Answered: 2026-12-08

## Q-242
- Refs:
- Status: answered
- Asked: 2026-12-08
- Question: gw-update 0.10.2: plantillas rellenas: a) tomar upstream (solo AGENTS.md cambia de texto, una línea), b) mantener el texto del proyecto y subir solo la marca de versión
- Recommendation: a) tomar lo de upstream: AGENTS.md línea 54 pasa a nombrar el valor de branchCheck (related) además de la clave; CLAUDE.md, REVIEW.md, GLOSSARY.md, la bitácora y las notas solo cambian la marca de versión
- Answer: a
- Answered: 2026-12-08

## Q-243
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Gasto T8, sesion principal: 10 sesiones, 731 llamadas, 61M de entrada (53 % de los 116M de T8), contexto medio 84k, techos de 116k y 7 compactaciones (presupuesto 2). La regla 'tras mergear un chunk con el contexto por encima de 80k, pedir /clear' ya esta en gw-orchestrate-dealer.md y no se cumplio. Bajar el medio a ~68k ahorraria ~12M por tarea como T8. Riesgo: un /clear pierde decisiones no escritas; contrapeso: el log al dia antes del /clear (ya es regla) y recover.py --state.
- Recommendation: a: send it to the workflow (retro, For Galivelop-workflow): after merge-branch.sh or a push, a hook that prints the context estimate when it passes 80k and asks to log and /clear
- Answer: a
- Answered: 2026-12-08

## Q-244
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Gasto T8, workers: ~55M (47 %). Cada worker hizo 40-88 llamadas con contexto medio de 62-76k; el de E3 + Q-235 llego a 88 llamadas y 5,8M. Partir esos chunks a la mitad bajaria el contexto medio a ~45k: ~8-10M por tarea. Riesgo: mas briefs (14k de arranque cada uno) y mas merges y reviews; contrapeso: cortar siempre por grupo de 'done when', para que el review siga teniendo sentido.
- Recommendation: a: in .claude/gw/gw-orchestrate-dealer.md, one done-when group per chunk and no extra question bundled into it; to the workflow, a gw-worker hook that warns at 40 calls to commit and hand back (the brief cap is not enforced)
- Answer: a
- Answered: 2026-12-08

## Q-245
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Gasto T8, relecturas: T8.md se leyo 7-12 veces por sesion (85-169k arrastrados), pending.md 4-7 y questions.md 4; ademas merge-branch.sh se leyo 4 veces (105k) y el SKILL.md del dealer entero (126k) para entender como funcionan. Las reglas (leer por seccion, una vez) ya existen. Ahorro: ~3-4M por tarea. Riesgo: bajo (es un aviso, no un bloqueo).
- Recommendation: a: to the workflow: whole-read.py also warns on the 3rd read of the same record file (task, pending, questions) in a session, and merge-branch.sh --help says what it does so the script is not read
- Answer: a
- Answered: 2026-12-08

## Q-246
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Retro T8 P1: pending.md's Workflow section holds project code minors (D2b, E1, E2a, 7 T8 B2 review, T7 flaky test). Move them?
- Recommendation: a: move them to the T8/T7 sections; keep only the merge-branch.sh ledger item under Workflow
- Answer: a
- Answered: 2026-12-08

## Q-247
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Retro T8 P2: tools/cargo.sh picks the host cargo even without a C linker, so every push needs ~/.cargo/bin out of PATH. Fall back to the box when cc is missing?
- Recommendation: a: host cargo only with cc present, else the gvade-build box
- Answer: a
- Answered: 2026-12-08

## Q-248
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Retro T8 P3: sweep task for the hook-guard minors (guard.rs, sessions.rs: 13 open) and T8 model.rs minors into T40?
- Recommendation: a: T41 in 0.2 for the 13 guard.rs/sessions.rs minors; the T8 model.rs minors join T40
- Answer: a
- Answered: 2026-12-08

## Q-249
- Refs: T8
- Status: answered
- Asked: 2026-12-08
- Question: Retro T8 P4: send the workflow items (Q-243..Q-245, merge-branch ledger, Workflow-section safeguard) to the gw repo with gvsd send?
- Recommendation: a: send the five workflow items of the retro to gw with gvsd send
- Answer: a
- Answered: 2026-12-08

## Q-250
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 scope: which changes of a session does the diff view show?
- Recommendation: c: two parts: uncommitted changes (worktree against its HEAD, untracked files as new) with accept and reject, and the session's commits since its base, listed read-only with their diff
- Answer: c
- Answered: 2026-12-08

## Q-251
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 accept and reject: what do they do in git, and at what grain?
- Recommendation: a: accept stages (git add for a file, git apply --cached for a hunk), reject discards (restore from the index and HEAD, delete an untracked file); per file and per hunk, no line level
- Answer: a
- Answered: 2026-12-08

## Q-252
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 reject is destructive: how is it made safe?
- Recommendation: a: before discarding, the rejected patch is saved under the common git dir (gvade/rejected/<session>/<time>.patch) and the view offers Undo for the last reject; no confirm dialog
- Answer: a
- Answered: 2026-12-08

## Q-253
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 when can the person act, and when does the view refresh?
- Recommendation: a: accept, reject and commit are disabled while a turn runs (working or needs input); the view refreshes when a turn ends, on window focus and with F5, no file watcher; an ended session keeps its view while its worktree exists
- Answer: a
- Answered: 2026-12-08

## Q-254
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 commit: who writes the message and what runs?
- Recommendation: a: the person types the message in a box, prefilled '<log task id>: ' in a workflow repo (in 'type(id): ' form with commitFormat conventional); git commit in the worktree commits only what is accepted, with the repo's hooks (never --no-verify), and a refusal shows the hook's output; no push (T11)
- Answer: a
- Answered: 2026-12-08

## Q-255
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 layout, colours and syntax highlighting?
- Recommendation: a: a Changes tab in the session pane: file list (status, +/- counts) and a unified diff, stacked below 1200 px wide; colours from marca.md (+ done green, - peligro magenta, with glyphs); no syntax highlighting in T9: a new task T42 brings freya-code-editor to the file view and the diff with its size measured
- Answer: a
- Answered: 2026-12-08

## Q-256
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: T9 limits and git safety: binary, huge files, renames, external diff tools?
- Recommendation: a: git runs with --no-ext-diff --no-textconv -M and core.quotepath=off; a binary file shows 'binary file, N KiB'; a file diff over 2 MiB or 5000 lines shows its counts and a 'Show anyway' button; mode changes and symlinks show as one line
- Answer: a
- Answered: 2026-12-08

## Q-257
- Refs: T9
- Status: answered
- Asked: 2026-12-08
- Question: Inbox P-pqw2yy from galivelop-runtime: T18 and T27 read grun status --json (grun.status/0). Accept?
- Recommendation: a: accept P-pqw2yy: rows T18 and T27 of docs/roadmap.md name grun status --json (grun.status/0) as their source; deliver with that commit (gvsd deliver --commit)
- Answer: a
- Answered: 2026-12-08

## Q-258
- Refs: T9
- Status: answered
- Asked: 2026-12-10
- Question: Retro T9 P1: one gw-reviewer asks both 'what is missing' and 'what breaks across chunks' when the last wave closes the task (saves about 1M tokens per task)?
- Recommendation: apply
- Answer: a
- Answered: 2026-12-10

## Q-259
- Refs: T9
- Status: answered
- Asked: 2026-12-10
- Question: Retro T9 P2: at session start use recover.py --state instead of reading docs/handoff.md whole (AGENTS.md steps 1 and 2 merged)?
- Recommendation: apply
- Answer: a
- Answered: 2026-12-10

## Q-260
- Refs: T9
- Status: answered
- Asked: 2026-12-10
- Question: Retro T9 P3: add a REVIEW.md rule on jobs that outlive their tab, session or worktree?
- Recommendation: apply
- Answer: a
- Answered: 2026-12-10

## Q-261
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Scope: does T11 act on both the workspace's own checkout and on agent sessions?
- Recommendation: Yes: both. The workspace checkout gets status, branches, commit, fetch, push and bringing in upstream; agent sessions get merging an ended session into its base branch
- Answer: ok
- Answered: 2026-12-10

## Q-262
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Workflow scripts: in a workflow repo, do push, merge and bringing in the protected branch go through the workflow's scripts instead of plain git?
- Recommendation: Yes: in a workflow repo (.claude/gw.json and .claude/gw/scripts present) push = push.sh, merging a session = merge-branch.sh, bringing in the protected branch = merge-main.py, the check = check.sh; elsewhere plain git with the same rules
- Answer: ok
- Answered: 2026-12-10

## Q-263
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Trust: do the git operations that can run repo code need the workspace trusted (T8 gate), leaving untrusted workspaces read-only?
- Recommendation: Yes: every operation that can run repo code (commit, switch, merge, fetch, push, the workflow scripts) needs the workspace trusted through T8's gate; an untrusted workspace gets read-only status, branches and diff, with the trust prompt offered
- Answer: ok
- Answered: 2026-12-10

## Q-264
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Hard rules: are force push, --no-verify, rebase, reset --hard, branch -D and stash never offered, and is pushing a workflow repo's protected branch refused by the ADE?
- Recommendation: Yes: never --no-verify, force push, rebase, reset --hard, branch -D or stash; the ADE never pushes the protected branch of a workflow repo (button disabled: 'by pull request, T12'); repos without the workflow have no protected branch
- Answer: ok
- Answered: 2026-12-10

## Q-265
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Branches: which branch operations does T11 offer (list, switch, create, delete merged only)?
- Recommendation: Yes: list local branches (upstream, ahead/behind) and remote-only ones; switch (git refuses what would lose changes and its reason is shown; a remote-only branch is switched to as a tracking branch); create from HEAD; delete only merged ones (git branch -d); no rename
- Answer: ok
- Answered: 2026-12-10

## Q-266
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Fetch and pull: fetch only on demand, and pulling as a merge (fast-forward first), never a rebase?
- Recommendation: Yes: fetch only on demand, never in the background; 'Bring in upstream' = git merge --ff-only @{u}, and when diverged a merge commit after confirming; in a workflow repo also 'Bring in <protected>' through merge-main.py
- Answer: ok
- Answered: 2026-12-10

## Q-267
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Network and credentials: no interactive prompts, existing credential helpers, and a failure that says how to log in?
- Recommendation: Yes: network commands never prompt (GIT_TERMINAL_PROMPT=0; ssh BatchMode=yes unless the person set their own ssh command); they use the credential helpers already configured; an authentication failure says how to fix it (gh auth login now, the ADE login with T12)
- Answer: ok
- Answered: 2026-12-10

## Q-268
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Merge conflicts: no in-ADE conflict editor, only listing conflicted files and 'Abort merge'?
- Recommendation: Yes: no conflict editor; a conflicted merge shows the conflicted files, 'merge in progress' in the status, and 'Abort merge' (git merge --abort); resolving is done in an agent session or an editor and committed from the Changes view
- Answer: ok
- Answered: 2026-12-10

## Q-269
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Merging an agent session into its base branch: when, from where and how?
- Recommendation: Yes: only for ended sessions, from the cleanup view and the session pane; the workspace checkout must be on the session's base branch and clean; workflow repo: merge-branch.sh with a message prefilled 'Merge <branch>' plus the Next: trailer when commitNext asks for it (the script runs the check and removes worktree and branch); elsewhere git merge --no-ff and the worktree stays for the cleanup view
- Answer: ok
- Answered: 2026-12-10

## Q-270
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Long jobs (push hooks and merge-branch.sh run the check): how are their output and cancellation shown?
- Recommendation: Yes: one git job per workspace at a time; a job strip with its live output (plain text, ANSI stripped) and Cancel (kills the process group); the result line stays until the next job; no terminal pane needed (T10)
- Answer: ok
- Answered: 2026-12-10

## Q-271
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Workspace changes: does T9's Changes view also serve the workspace checkout, outside sessions?
- Recommendation: Yes: T9's Changes view on the workspace checkout: accept, take back, reject with the patch saved under <git dir>/gvade/rejected/workspace/, undo and commit, with the same stale-view and disabled rules
- Answer: ok
- Answered: 2026-12-10

## Q-272
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Git status marks in the file tree (left out of T4): letter and glyph per file and folder?
- Recommendation: Yes: a letter and glyph per file in the tree (M, A, D, R, ? untracked, U conflicted), never colour alone; a folder shows a mark when it holds changes; refreshed on focus, F5 and after each job, no watcher
- Answer: ok
- Answered: 2026-12-10

## Q-273
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Running the check from the ADE (left out of T5): a 'Run check' button on the workflow card?
- Recommendation: Yes: a 'Run check' button on the workflow card runs check.sh as a job; the card shows the CHECK ok/FAILED line of the last run with its commit
- Answer: ok
- Answered: 2026-12-10

## Q-274
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Layout: where do the git controls go in the workspace screen, at 960x600 and wider?
- Recommendation: Yes: the header's branch opens a branch menu (list, switch, create, delete merged); the header gets Fetch, Bring in and Push with ahead/behind counts and 'N changes', which opens the workspace Changes view where the file view is; a job strip at the bottom of the workspace screen, one line folded, open with the output; under 1200 px wide the three buttons fold into one 'Git' menu
- Answer: ok
- Answered: 2026-12-10

## Q-275
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Push target: which remote and branch does Push use?
- Recommendation: Yes: the branch's upstream when it has one; otherwise push.sh in a workflow repo, git push -u origin <branch> elsewhere; no origin and no upstream: refused, saying so; several remotes and no upstream: origin
- Answer: ok
- Answered: 2026-12-10

## Q-276
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: WIP push: does a workflow repo get 'Push as WIP' (push.sh --wip)?
- Recommendation: Yes: in a workflow repo, 'Push as WIP' (push.sh --wip) only when HEAD's subject starts with 'WIP:' and the branch is not the protected one
- Answer: ok
- Answered: 2026-12-10

## Q-277
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Session branches in the branch list: grouped apart and without switch or delete?
- Recommendation: Yes: branches of a live session or worktree (agent/*) shown in their own group, without switch or delete: the cleanup view owns them
- Answer: ok
- Answered: 2026-12-10

## Q-278
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Interpreters for the workflow scripts, above all on Windows: how are bash and python found, and what if they are missing?
- Recommendation: Yes: bash found as T8's guards do (CLAUDE_CODE_GIT_BASH_PATH, then Git for Windows' bin/bash.exe); python as python3, then python, then py -3; when one is missing the workflow operations are refused naming it, never replaced by plain git in silence
- Answer: ok
- Answered: 2026-12-10

## Q-279
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Concurrency: can workspace jobs run while session turns run, and what is offered while a merge is in progress?
- Recommendation: Yes: workspace jobs run while session turns run (separate worktrees); check.sh's lock refusal shown as 'another check is running (pid, commit)'; while a merge is in progress only Abort merge and Commit are offered
- Answer: ok
- Answered: 2026-12-10

## Q-280
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Commit in the workspace checkout: the same as T9, without a combined 'commit and push'?
- Recommendation: Yes: as T9 (message prefilled '<task id>: ' from the log, the repo's hooks run, nothing accepted refused before git); no combined 'commit and push'; after the commit Push shows the commits ahead
- Answer: ok
- Answered: 2026-12-10

## Q-281
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Glossary: add Workspace checkout, Git job and Bring in?
- Recommendation: Yes: Workspace checkout (the repo folder opened as a workspace, its own working tree, as against session worktrees); Git job (one long git or workflow-script command the ADE runs for a workspace, with live output and Cancel); Bring in (merge an upstream or the protected branch into the current branch, never a rebase; avoid pull, sync)
- Answer: ok
- Answered: 2026-12-10

## Q-282
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: ADR: record the git rules (workflow scripts, trust gate, hard rules) as ADR 0007?
- Recommendation: Yes: ADR 0007, git operations go through the workflow's scripts in workflow repos, behind T8's trust gate, with the hard rules of Q-264: reversing any of it changes what the ADE guarantees
- Answer: ok
- Answered: 2026-12-10

## Q-283
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: A merge whose check fails after merging (merge-branch.sh leaves the merge done): what does the ADE offer?
- Recommendation: Yes: the output is shown and 'Undo merge' offered as git reset --keep HEAD^1, only while HEAD is still that merge commit and not pushed (reset --keep refuses to lose local changes; reset --hard stays banned)
- Answer: ok
- Answered: 2026-12-10

## Q-284
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: Trust for git (Q-263): which repo files does T8's gate cover for git operations, and does a change to them ask again?
- Recommendation: Yes: T8's trust list of the workspace also holds the git hooks folder when core.hooksPath points inside the workspace, .claude/gw.json and .claude/gw/scripts in a workflow repo, so a change to any of them asks again; the dialog says that git operations and the check run the repo's hooks and the commands of its check (build scripts, tests), which cannot be hashed. One list per workspace, shared with the agents
- Answer: ok
- Answered: 2026-12-10

## Q-285
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: When a branch is created from the T11 branch menu, should the checkout switch to it?
- Recommendation: Yes: the branch menu creates the branch and switches to it (the core keeps both as separate calls)
- Answer: ok
- Answered: 2026-12-10

## Q-286
- Refs: T11
- Status: answered
- Asked: 2026-12-10
- Question: En un repo con el flujo, si una rama que no es la protegida tiene como upstream origin/<protegida>, traer el upstream la fusiona con git a secas y no con merge-main.py. ¿Qué hacemos? a) pasarlo por el camino protegido (merge-main.py); b) rechazarlo y pedir que se use traer la rama protegida; c) dejarlo como está.
- Recommendation: a: pasarlo por bring_in_protected (merge-main.py)
- Answer: a
- Answered: 2026-12-10

## Q-287
- Refs: T11
- Status: answered
- Asked: 2026-12-11
- Question: Repo con el flujo: una rama de trabajo cuyo upstream es origin/<protegida> sube con push.sh a origin/<rama>, y su upstream pasa a ser ese, así que Traer deja de traer la protegida (Q-286). ¿Qué hacemos? a) aceptar el cambio de upstream; b) rechazar el push diciendo por qué; c) subir sin cambiar el upstream (con git a secas, fuera de push.sh).
- Recommendation: a: subir a origin/<rama>, y en B1 ofrecer traer la rama protegida como entrada aparte del menú de ramas
- Answer: a
- Answered: 2026-12-11

## Q-288
- Refs: T11
- Status: answered
- Asked: 2026-12-11
- Question: Repo sin el flujo: una rama cuyo upstream se llama distinto (p. ej. feat sigue a origin/main) hoy sube a main, tal como dice el punto 7 de T11. ¿Qué hacemos? a) subir a origin/<rama> con -u; b) rechazar el push diciendo por qué; c) dejarlo así (siempre al upstream).
- Recommendation: a: subir a origin/<rama> y fijar ahí el upstream
- Answer: a
- Answered: 2026-12-11

## Q-289
- Refs: T11
- Status: answered
- Asked: 2026-12-11
- Question: A git switch or merge can bring a changed git hooks folder (or workflow script) and run it before anyone trusted it. What should the ADE do when the target changes a file of the trust list's git group?
- Recommendation: Refuse before touching the tree, naming the changed files, and tell the person to do that switch or merge from a terminal (the next ADE operation asks trust again). Later: let the T8 dialog trust the target's files in advance (own task)
- Answer: a
- Answered: 2026-12-11

## Q-290
- Refs: T11
- Status: answered
- Asked: 2026-12-11
- Question: Merging a session needs a clean checkout, and a Claude session run in the workspace itself leaves docs/metrics/ledger.jsonl modified, so the merge is refused. What should the ADE do when that ledger is the only change?
- Recommendation: a) Keep the strict rule; when the ledger is the only dirty path in a workflow repo, refuse naming it and offer to commit just the ledger (as merge-main.py does) before merging. b) Leave the ledger out of the count (git merge would still refuse when the session branch touches it). c) Leave it as it is
- Answer: a
- Answered: 2026-12-11

## Q-291
- Refs: T11
- Status: answered
- Asked: 2026-12-11
- Question: With a merge in progress on the workspace checkout, a resolution that equals HEAD's content leaves nothing accepted, so Commit is refused and the merge can only be aborted or finished from a terminal. Should Commit conclude it when MERGE_HEAD exists?
- Recommendation: a) Yes: allow the commit while MERGE_HEAD exists, as git does (fixed in chunk A4c). b) No: leave it to a terminal
- Answer: a
- Answered: 2026-12-14

## Q-292
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: freya-terminal 0.5.4 hardcodes the 16 ANSI colours (a private WezTerm table in colors.rs) and draws the cursor in the foreground colour; only foreground, background and selection can be set. How does the ADE get the GVTerm palette (docs/marca.md, Q-40)?
- Recommendation: a) Patch it: a vendored copy of freya-terminal 0.5.4 under vendor/freya-terminal wired with [patch.crates-io], with the smallest diff that adds a palette setter (16 ANSI colours, cursor, cursor text); ADR 0006 amended; a pull request offered upstream to Freya (sent only with the person's OK) and the patch dropped when a release has it. b) Use Freya's fixed WezTerm colours (breaks Q-40: ANSI red shows red). c) Wait for an upstream release before T10
- Answer: a
- Answered: 2026-12-14

## Q-293
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: Where does the terminal live and in which folder does it start?
- Recommendation: a) One bottom panel in the workspace column, toggled with Ctrl+` and resizable with a drag handle (height kept in the state file); it shows the terminal of what is open: the open session's worktree, else the workspace root. Each place's terminal starts the first time it is shown and stays alive while you switch. b) A third tab in the session pane (only sessions get a terminal). c) A tab next to Changes for the workspace and one per session
- Answer: a
- Answered: 2026-12-14

## Q-294
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: Which shell does the terminal run?
- Recommendation: a) $SHELL on Linux (fallback /bin/sh, as a login shell is not forced); on Windows pwsh.exe if on PATH, else powershell.exe, else %COMSPEC%; TERM=xterm-256color and COLORTERM=truecolor; no setting to change it in T10 (a pending item). b) Add a shell setting now
- Answer: a
- Answered: 2026-12-14

## Q-295
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: Which keys does the terminal take from the ADE's shortcuts when it has focus?
- Recommendation: a) While the terminal has focus every key goes to the shell (Ctrl+C, Ctrl+W, Ctrl+B, Ctrl+N, Ctrl+O, Ctrl+I, Escape, F5 included), except Ctrl+Shift+C and Ctrl+Shift+V (copy and paste), Ctrl+` (toggle the panel) and Ctrl+Tab / Ctrl+Shift+Tab; clicking outside or Ctrl+` gives focus back to the ADE. b) The ADE's shortcuts keep winning and the shell loses those keys
- Answer: a
- Answered: 2026-12-14

## Q-296
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: How many lines of scrollback does each terminal keep?
- Recommendation: a) 5,000 lines per terminal, with the idle RAM of a terminal after 10 MB of output measured against the 180 MB limit in T10; lowered if it does not fit. b) Freya's default of 1,000. c) 10,000
- Answer: a
- Answered: 2026-12-14

## Q-297
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: How many terminals can each place (workspace root, session worktree) have?
- Recommendation: a) One terminal per place in T10 (the workspace root and each session worktree); several terminals per place with tabs is a later task. b) Tabs of several terminals per place now
- Answer: a
- Answered: 2026-12-14

## Q-298
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: What happens when the shell exits (exit, Ctrl+D, a crash)?
- Recommendation: a) The panel keeps the last screen, adds a line 'The shell ended' and a Restart action (button, or Enter while the panel has focus); nothing restarts by itself. b) Close the panel when the shell ends. c) Restart the shell at once
- Answer: a
- Answered: 2026-12-14

## Q-299
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: What happens to live terminals when the ADE closes?
- Recommendation: a) Closing the ADE ends every terminal (hang-up to the shell's process group, killed after a short grace) without asking; the close confirmation keeps asking only for a running turn or a held permission. b) Add live terminals to the close confirmation
- Answer: a
- Answered: 2026-12-14

## Q-300
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: What happens to a session's terminal when its worktree is removed?
- Recommendation: a) Removing a session's worktree (cleanup, Forget after merge) ends that session's terminal first, and the confirmation says so in one line; on Windows a shell inside the folder would block the removal. b) Refuse to remove while the terminal lives
- Answer: a
- Answered: 2026-12-14

## Q-301
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: Is the terminal panel shown at start, and how is it found besides Ctrl+`?
- Recommendation: a) Closed at start; opened with Ctrl+` or a Terminal button at the right end of the job strip; open or closed is not remembered between runs, the height is. b) Remember open or closed per workspace
- Answer: a
- Answered: 2026-12-14

## Q-302
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: May the agent propose the palette setter upstream to Freya from the person's GitHub account?
- Recommendation: a) Yes: once the palette patch works and is tested, the agent opens an issue on Freya's GitHub with the person's gh account proposing the palette setter, and links it from ADR 0006; the pull request follows only if the maintainers want it. b) The person sends it themselves; the agent leaves the text in docs/records. c) Nothing upstream
- Answer: a
- Answered: 2026-12-14

## Q-303
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: Ctrl+` (abrir el terminal) se compara por carácter y en teclado español ` es tecla muerta, así que puede no dispararse. ¿Acepto también la tecla física?
- Recommendation: Sí: en C2, aceptar también la tecla física (Code::Backquote) y probarlo en la Deck
- Answer: ok
- Answered: 2026-12-14

## Q-304
- Refs: T10
- Status: answered
- Asked: 2026-12-14
- Question: La selección del terminal queda semitransparente (50 %), porque el componente la pinta encima del texto; el color selection_text de la marca no se usa. ¿Vale así?
- Recommendation: Sí: opaca taparía las letras y la alternativa es modificar código de terceros
- Answer: sí
- Answered: 2026-12-15

## Q-305
- Refs: T10
- Status: answered
- Asked: 2026-12-15
- Question: Al abrir el panel con Ctrl+`, ¿debe darse el foco al terminal sin tener que hacer clic?
- Recommendation: Sí: es lo que se espera al abrir un terminal; entra en C2b
- Answer: sí
- Answered: 2026-12-15

## Q-306
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: How does the ADE reach GitHub, and what happens without gh installed?
- Recommendation: a) gh is the only way to GitHub in T12: every read, the pull request creation and the login run gh as a child process; without gh the GitHub views say how to install it. The own device flow moves to a new roadmap task. b) Own device flow, HTTPS client and keyring in T12 when gh is missing: needs an OAuth app registered by the person and three new dependencies
- Answer: a
- Answered: 2026-12-16

## Q-307
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: How does the person log in from the ADE?
- Recommendation: a) A login dialog in the ADE: shows the one-time code with Copy, and Open browser for github.com/login/device, waits and can be cancelled; github.com and HTTPS only; no logout or account switch. b) Open the terminal panel with gh auth login typed in
- Answer: a
- Answered: 2026-12-16

## Q-308
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Which GitHub repo belongs to a workspace?
- Recommendation: a) The repo of the origin remote, on github.com only; another host or no origin: the GitHub parts are hidden, saying why in the view. Forks' parents and GitHub Enterprise stay out. b) gh's own resolution (gh repo set-default), which can point at a fork's parent
- Answer: a
- Answered: 2026-12-16

## Q-309
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Where do pull requests live in the window?
- Recommendation: a) A Pull requests view where the file view is, as the workspace Changes view, opened from a header button; the list on one side, the chosen one or the create form on the other, one at a time under 1200 px. b) A tab in the sidebar
- Answer: a
- Answered: 2026-12-16

## Q-310
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What does the list show?
- Recommendation: a) Open ones by default, newest updated first, at most 50, with a switch to closed and merged; each row: number, title, author, head -> base, draft, CI state and review decision; the current branch's one first and marked. b) Also filters by author, label and text
- Answer: a
- Answered: 2026-12-16

## Q-311
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What does the view of one pull request show?
- Recommendation: a) Read-only: title, state, author, branches, description as plain text, checks one by one with state and duration, number of commits and changed files, conflicts or not, and Open in browser. Files, comments, review and merge stay in T21. b) Also the diff, read-only
- Answer: a
- Answered: 2026-12-16

## Q-312
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: From which branches can a pull request be created?
- Recommendation: a) From the workspace checkout's branch only; an agent session's branch goes into the base by Merge (T11) first. b) Also from an ended session's branch, pushing it
- Answer: a
- Answered: 2026-12-16

## Q-313
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What does the create form hold and what is prefilled?
- Recommendation: a) Title, description, base and draft. Base: the last one used in this workspace if it still exists, else the repo's default branch, always visible and changeable. Title: the only commit's subject, else the branch name. Description: the repo's pull request template, else empty. b) Base always the default branch
- Answer: a
- Answered: 2026-12-16

## Q-314
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What if the branch has commits not pushed?
- Recommendation: a) Create is disabled with 'n commits not pushed' and a Push button beside it (T11's push); never both in one click. b) Create pushes first by itself
- Answer: a
- Answered: 2026-12-16

## Q-315
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Which rules apply to creating a pull request?
- Recommendation: a) In a workflow repo the ADE runs the workflow's own guards (review-before-main.sh, agent-signatures.py) on the exact gh pr create command before running it; a refusal is shown as it is, with no way round; creating needs the trusted workspace. Reading pull requests and checks works untrusted. b) The ADE does not check, as the person is the one pressing
- Answer: a
- Answered: 2026-12-16

## Q-316
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Where is the CI status shown and who decides it?
- Recommendation: a) In the header beside the branch, for the last pushed commit: green, red, pending or no CI, with glyph and word; clicking lists its checks with links. In a trusted workflow repo the verdict comes from ci-status.py (it honours ciIgnore, as the merge guard does); elsewhere, and in the list, from GitHub's own check summary. b) GitHub's summary everywhere
- Answer: a
- Answered: 2026-12-16

## Q-317
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: When is GitHub read again?
- Recommendation: a) On opening the workspace, window focus, F5 and after a push or create; while a CI is pending and the window has focus, every 30 s; nothing else in the background. b) A fixed poll every minute
- Answer: a
- Answered: 2026-12-16

## Q-318
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Squash merges: does the cleanup view take a merged pull request as merged?
- Recommendation: a) Yes, without ever using branch -D: a session whose branch tip is the head of a merged pull request shows 'merged by PR #n' and can be removed; the branch goes with git branch -d, which accepts it while its pushed upstream ref exists, and when git refuses the branch stays and the view says so. b) Leave it as not merged; the person cleans it up from a terminal
- Answer: a
- Answered: 2026-12-16

## Q-319
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: After the login, is git set up to use it?
- Recommendation: a) The login dialog has a box, ticked, 'Use this login for git push and fetch too', which runs gh auth setup-git (it writes gh's credential helper for github.com into the person's global git config); unticked, git is left as it is. b) Never touch the git config; T11's error keeps saying what to run
- Answer: a
- Answered: 2026-12-16

## Q-320
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What happens to the CI status and the Pull requests button under 1200 px?
- Recommendation: a) The CI glyph and word stay beside the branch; the Pull requests button folds into the Git menu with Fetch, Bring in and Push. b) Both fold into the Git menu
- Answer: a
- Answered: 2026-12-16

## Q-321
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: Where does the own login without gh (left out by Q-306) go?
- Recommendation: a) T45 in 0.3 (GitHub), after T13 brings the system keyring; it needs the person to register an OAuth app. b) No task: gh is a requirement for GitHub for good
- Answer: a
- Answered: 2026-12-16

## Q-322
- Refs: T12
- Status: answered
- Asked: 2026-12-16
- Question: What if the current branch already has an open pull request?
- Recommendation: a) The button of the current branch says 'PR #n' and opens it instead of the create form; GitHub allows one open pull request per branch and base, so a second one to another base is made on the web. b) Allow a second one from the ADE when the base differs
- Answer: a
- Answered: 2026-12-16

## Q-323
- Refs:
- Status: answered
- Asked: 2026-12-20
- Question: ¿Aplico apply.py --update de v0.11.0, que reescribe .claude/gw/scripts/ y .githooks/?
- Recommendation: Sí: el run reemplaza 118 archivos del workflow (scripts, skills, hooks, check.yml); settings.json no se toca
- Answer: ok
- Answered: 2026-12-20

## Q-324
- Refs:
- Status: answered
- Asked: 2026-12-20
- Question: ciOnPush: ¿true (actual) o false (lo que recomienda v0.11.0)?
- Recommendation: Mantener true: el CI corre en cada push fuera de main; con false solo en PR y etiqueta (los PR a version/* siguen con CI) y los push usan ci-local.py --record
- Answer: ok
- Answered: 2026-12-20

## Q-325
- Refs:
- Status: answered
- Asked: 2026-12-20
- Question: releaseCheckBranches: ¿mantener version/*?
- Recommendation: No tocar: version/* se conserva; v/* solo si cambiáis el nombre
- Answer: ok
- Answered: 2026-12-20

## Q-326
- Refs:
- Status: answered
- Asked: 2026-12-20
- Question: ¿Pongo core.hooksPath relativo?
- Recommendation: Sí: git config core.hooksPath .githooks (ahora es absoluta y las otras worktrees usan los hooks de este checkout)
- Answer: ok
- Answered: 2026-12-20

## Q-327
- Refs: T16
- Status: answered
- Asked: 2026-12-20
- Question: Disco al 89 % y target/ ocupa 67 GB (P-1wrxaf): ¿libero espacio antes de compilar en release para T16?
- Recommendation: Sí: borrar target/pre-push (25 GB, el pre-push lo rehace) y podar en target/debug/build los gvade* de días anteriores; no tocar la worktree del spike hasta cerrar T16
- Answer: ok
- Answered: 2026-12-20

## Q-328
- Refs: T16
- Status: answered
- Asked: 2026-12-20
- Question: ¿Qué dispara una release? a) etiqueta v* empujada, b) a mano (workflow_dispatch), c) las dos
- Recommendation: a: workflow release.yml que se dispara al empujar una etiqueta v* (p. ej. v0.1.0), reutiliza check.yml y publica un borrador de release
- Answer: a
- Answered: 2026-12-20

## Q-329
- Refs: T16
- Status: answered
- Asked: 2026-12-20
- Question: ¿Qué paquetes lleva la release de 0.1? a) .tar.gz Linux + .zip Windows + SHA256SUMS, b) además AppImage, c) además instalador MSI/firma
- Recommendation: a: Linux .tar.gz (binario + LICENSE) y Windows .zip (gvade.exe), con SHA256SUMS; sin firma de código ni instalador en 0.1
- Answer: a
- Answered: 2026-12-20

## Q-330
- Refs: T16
- Status: answered
- Asked: 2026-12-20
- Question: ¿Dónde se comprueba el límite de 180 MB en reposo? a) medición local en la Deck con la herramienta + tamaño en CI, b) también en CI con un compositor sin pantalla
- Recommendation: a: la RAM en reposo (límite 180 MB) se mide en la Steam Deck con tools/measure; en CI solo el tamaño del binario (límite 50 MB) falla la build
- Answer: a
- Answered: 2026-12-20

## Q-331
- Refs: T48
- Status: answered
- Asked: 2026-12-21
- Question: Retro T48 P1: set roadmapFiles to docs/roadmap.md in .claude/gw.json, so 'roadmap.py show <id>' works (it fails today and the roadmap is read by sed, ~138k tokens dragged)? It also turns on the in-place edit guard on that file.
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-21

## Q-332
- Refs: T48
- Status: answered
- Asked: 2026-12-21
- Question: Retro T48 P2: for a pre-PR diff under 300 changed code lines, tell gw-reviewer to review it itself instead of calling /code-review (T48: a nested second opus context, 407k of 5.2M tokens)? The next retro compares the accepted findings.
- Recommendation: Yes
- Answer: ok
- Answered: 2026-12-21

## Q-333
- Refs: T20
- Status: answered
- Asked: 2026-12-21
- Question: Siguiente tarea de 0.2: (a) T20, salud de Ollama/llama-server, y pedir el modo ACP para T17; (b) T19, traza de llamadas al modelo; (c) T44, escrituras fuera del hilo de interfaz
- Recommendation: a: T20 ahora y enviar ya la Petición de modo ACP a galivelop-developer para T17
- Answer: a
- Answered: 2026-12-21

## Q-334
- Refs: T32
- Status: answered
- Asked: 2026-12-21
- Question: Petición P-enf5n8 de galivelop-social-manage (los AppImage viven en ~/Desktop/galivelop-apps/): ¿aceptar o rechazar?
- Recommendation: aceptar: solo se anota la regla en la tarea T32
- Answer: aceptar
- Answered: 2026-12-21

## Q-335
- Refs: T18
- Status: answered
- Asked: 2026-12-21
- Question: Siguiente tarea de 0.2: (a) T18, vista del bloqueo de GPU (grun status --json); (b) T19, traza de llamadas al modelo; (c) T44, escrituras de estado y stdin fuera del hilo de interfaz
- Recommendation: a: grun ya responde en esta máquina; T17 sigue esperando a que galivelop-developer acepte P-053t31
- Answer: a
- Answered: 2026-12-21

## Q-336
- Refs:
- Status: answered
- Asked: 2026-12-21
- Question: Avisos de galivelop-models (A-9knfb0, A-g7qp4r): ¿será el ADE la pantalla de escritorio de gmod (inventario de modelos, gmod inventory --json)? (a) sí: se anota como tarea futura y se contesta en el hilo; (b) no por ahora: se anota y no se contesta
- Recommendation: b: el inventario aún no está especificado (H23, gmod 0.12) y 0.2 ya tiene el selector de T17
- Answer: b
- Answered: 2026-12-21

## Q-337
- Refs: T19
- Status: answered
- Asked: 2026-12-21
- Question: T19 pide prompt renderizado, tokens y muestreo por llamada, pero `gdev.event/1` (trace.jsonl, en vivo, por tarea) solo trae modelo, hora, turno, acciones, diff, check y fin; los tokens van en la línea gdev.worker/0 del benchlog y el muestreo no se guarda. ¿Qué hacemos? (a) pedir a galivelop-developer que añada prompt, tokens y muestreo al evento (gdev.event/2); (b) leer también la línea gdev.worker/0 para los tokens y dejar prompt y muestreo fuera; (c) construir ya la vista de traza con los campos que hay (acciones y resultados por turno) y marcar lo demás como pendiente de developer
- Recommendation: c: lo que `gdev.event/1` ya trae se muestra hoy y el resto se pide a developer cuando T17 tenga ACP
- Answer: c
- Answered: 2026-12-21

## Q-338
- Refs: T19
- Status: answered
- Asked: 2026-12-22
- Question: ¿Dónde vive la vista de traza? (a) un diálogo que se abre con un botón «Trazas» de la cabecera, como Modelos y GPU: lista de tareas y, al elegir una, sus llamadas al modelo con acciones, diff y check; (b) una pestaña dentro del panel de sesión, que hoy solo tiene sesiones de Claude
- Recommendation: a: igual que Modelos (T20) y GPU (T18); reutiliza el patrón y no ocupa sitio cuando no hay trazas
- Answer: a
- Answered: 2026-12-22

## Q-339
- Refs: T19
- Status: answered
- Asked: 2026-12-22
- Question: ¿Qué trazas se listan? gvc las guarda en <datos>/tasks/<nombre de carpeta>/<tarea>/trace.jsonl. (a) solo las del workspace abierto y sus worktrees, por nombre de carpeta; (b) todas las de la máquina, agrupadas por repo
- Recommendation: a: gvc guarda la traza por nombre de carpeta, sin ruta; se avisa en la vista de que otro repo con el mismo nombre comparte la lista
- Answer: a
- Answered: 2026-12-22

## Q-340
- Refs: T19
- Status: answered
- Asked: 2026-12-22
- Question: ¿Cómo se actualiza la traza de una tarea en marcha? (a) botón Actualizar, como en GPU; (b) relectura automática cada pocos segundos mientras la vista está abierta
- Recommendation: a: basta para ver una tarea en marcha y no gasta en reposo; el seguimiento en vivo llega con T17 por ACP
- Answer: a
- Answered: 2026-12-22

## Q-341
- Refs: T19
- Status: answered
- Asked: 2026-12-22
- Question: Aviso A-3pqq8z: galivelop-runtime 0.10 renombra grun a gvrun, sin alias, y grun.status/0 a gvrun.status/0. ¿Qué hacemos con la vista de GPU (T18)? (a) tarea pequeña ahora: probar gvrun y, si no está, grun, y aceptar los dos esquemas; (b) cambiar solo a gvrun cuando se instale la 0.10; hasta entonces, nada
- Recommendation: a: hoy solo está instalado grun y la 0.10 lo quita sin alias; así T18 no se rompe el día que se actualice
- Answer: a
- Answered: 2026-12-22

## Q-342
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: Cuando envías un prompt, el texto pasa a una cola y la interfaz no espera al agente. Si el agente está atascado y no lee, ¿qué ves? a) el prompt sale como enviado y a los 10 s un aviso dice que el agente no lee; b) sale como «enviando» hasta que el agente lo lee, y solo entonces se vacía la caja
- Recommendation: a: se ve como enviado y, si a los 10 s el agente no lo ha leído, un aviso dice que el agente no lee; Detener y cerrar siguen funcionando. Si la escritura falla, un aviso lo dice y el texto sigue en la transcripción para copiarlo
- Answer: a
- Answered: 2026-12-22

## Q-343
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: Si pulsas Detener con el agente atascado, la interrupción queda en la cola detrás del prompt sin leer y no llega. ¿Qué hacemos? a) esperar 5 s y ofrecer terminar la sesión; b) terminarla solos pasados 5 s; c) solo avisar
- Recommendation: a: esperar 5 s a que el agente lea la interrupción y, si no, ofrecer terminar la sesión en un aviso; nunca matarla sin preguntar
- Answer: a
- Answered: 2026-12-22

## Q-344
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: El archivo de estado (workspaces, sesiones, tamaños) se escribirá en segundo plano, en orden y guardando solo lo más nuevo. Si una escritura falla, hoy se avisa y no se reintenta hasta el siguiente cambio. ¿Y ahora? a) aviso y reintento automático; b) como hoy
- Recommendation: a: aviso y reintento automático, a los 5, 15 y 60 s y luego cada 60 s, además de con el siguiente cambio; el aviso desaparece cuando se guarda
- Answer: a
- Answered: 2026-12-22

## Q-345
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: Al salir puede quedar una escritura del estado pendiente o fallida. ¿Qué hace la ventana? a) espera hasta 3 s y, si no se guardó, pregunta si reintentar o salir sin guardar; b) espera hasta 3 s y sale igualmente, perdiendo ese último cambio
- Recommendation: a: esperar la última escritura hasta 3 s; si falla o no llega, la ventana sigue abierta y pregunta: reintentar o salir sin guardar
- Answer: a
- Answered: 2026-12-22

## Q-346
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: Con «Permitir siempre», hoy se contesta al agente y se escribe la regla en el mismo paso. ¿Orden nuevo? a) contestar al momento y guardar la regla después en segundo plano; b) guardar primero la regla y contestar al agente cuando esté guardada
- Recommendation: a: el agente recibe el permiso al momento y la regla se escribe después, de una en una; si falla, el aviso de hoy
- Answer: a
- Answered: 2026-12-22

## Q-347
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: Cerrar una sesión, un workspace o la app también congela la ventana: espera a que cada agente termine, hasta 5 s por sesión y una tras otra. No es una escritura y T44 no lo nombra. a) entra en T44; b) tarea propia después de T44
- Recommendation: b: fuera, como tarea propia de 0.2 justo después de T44; así T44 se queda en escrituras
- Answer: b
- Answered: 2026-12-22

## Q-348
- Refs: T44
- Status: answered
- Asked: 2026-12-22
- Question: El aviso de los 10 s (Q-342) salta cuando un texto no se ha podido escribir en la entrada del agente. Un prompt corto cabe en el búfer del sistema (normalmente 64 KiB en Linux) y cuenta como escrito aunque el agente no lea, así que ahí normalmente no saltará. a) dejarlo así y anotar el límite; b) avisar también si el agente no da ninguna señal tras un prompt
- Recommendation: a: dejarlo así y anotar el límite; saber si el agente lee de verdad exige una respuesta suya, que no todos dan
- Answer: a
- Answered: 2026-12-22
