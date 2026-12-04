# Questions

Questions for the user, one entry each; `python3 .claude/gw/scripts/questions.py` reads and rewrites this
file (format: header of scripts/questions.py). Answer by number: `questions.py answer "5. a, 6. ok"`.

## Q-1
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Which platforms?
- Recommendation: Linux first (Steam Deck included), then Windows, macOS later

## Q-2
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Who is it for: only you or public?
- Recommendation: Own use first, designed to be publishable (licence, installer, updates, no telemetry)

## Q-3
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: How are agent CLIs integrated: embedded terminal or own UI over their protocols?
- Recommendation: Own UI over each CLI's structured protocol, terminal as fallback; subscriptions only through the official CLI

## Q-4
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Our own agent loop for APIs and local models?
- Recommendation: Not in the first version: drive existing agents and leave a seam for our own

## Q-5
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: What is the first slice of GitHub control?
- Recommendation: First repos, branches, pull requests, reviews, issues and Actions; the rest in phases

## Q-6
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: What does local-first mean here, and is sync between machines needed?
- Recommendation: Works offline, data on disk, secrets in the system keyring, no server of ours; no sync yet

## Q-7
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Which measurable lightness limits?
- Recommendation: Under 200 MB RAM idle without models, startup under 1 s, binary under 50 MB

## Q-8
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Is a code editor included?
- Recommendation: File and diff viewer plus the external editor; no full editor

## Q-9
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Only workflow repos, or any git repo?
- Recommendation: Any git repo; workflow repos get the extra features

## Q-10
- Refs: F0
- Status: open
- Asked: 2026-12-04
- Question: Which repos are reviewed for ideas?
- Recommendation: All repos in the development folder, read-only, skipping copies such as WMF-*
