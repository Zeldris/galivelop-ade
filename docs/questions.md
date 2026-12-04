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
- Answer: ok
- Answered: 2026-12-04
