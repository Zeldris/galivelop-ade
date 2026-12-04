<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `f0-ddd` |
| **Phase / task** | F0 — domain-driven design (DDD) of the ADE. Research done: eight notes in `docs/research/` (`[U]` items there are unverified); cross-repo synthesis in `repos.md` §3. Q-1…Q-9 answered (`docs/questions.md`), Q-10 applied as recommended. Key answers: MVP Linux + Windows; private; own harness for local models is the core goal; idle RAM under 180 MB; no black boxes |
| **Last stable point** | F0 research complete (all notes committed); remote created: private GitHub repo `galivelop-ade` |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | F0 grilling round 1 answered: Q-11…Q-18 all as recommended (ADE drives gvc as the local harness over ACP; ACP internal model; Claude by API key or unmodified official CLI; Rust core with a Freya/iced/Tauri footprint spike; Windows grun lock in galivelop-runtime; repo manifest in the gade namespace; sessions as JSONL outside repos; name Galivelop ADE, GVADE; commands `gvade` / `gvade-` prefix). Round 2 answered: Q-19…Q-28 all as recommended (0.0 spike, 0.1 shell with one Claude session, 0.2 local models via gvc ACP; guard parity; worktree per session; gh login reuse; keyring; no telemetry; read workflow files now; es/en UI; Deck desktop mode first). Next: round 3 (domain terms for `GLOSSARY.md`, ADRs). When the DDD is finished, split it into versions in `docs/roadmap.md` as the sibling repos do (the person, 2026-12-04) |
| **Check** | `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`: green (workflow checks only: there is no code or test yet) |

## For the next release

The workflow install. `main` does not exist on the remote yet. The person wants `main` as the default branch, created from the install commit `15ed205`; the `review-before-main` guard blocks the agent from creating it through the API, so the person runs it (`gh api -X POST repos/Zeldris/galivelop-ade/git/refs -f ref=refs/heads/main -f sha=15ed205…` then `gh repo edit --default-branch main`). Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-04 — F0 second research round: `gvterm.md`, `developer.md`, `local-harness.md`; `repos.md` gains a synthesis of cross-repo connections (§3).
2. 2026-12-04 — F0 research complete: agent-tools and ui-stack notes added.
3. 2026-12-04 — F0 research: workflow, repos and brand notes in `docs/research/` (subagents, sonnet low).
4. 2026-12-04 — F0 scope restated, gaps listed and Q-1…Q-10 asked; nothing researched or designed yet.
5. 2026-12-04 — workflow v0.10.1 installed; docs in English (secondary Spanish), code in English.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
