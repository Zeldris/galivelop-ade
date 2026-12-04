<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `f0-ddd` |
| **Phase / task** | F0 — domain-driven design (DDD) of the ADE. Scope stated by the person; research done: five notes in `docs/research/` (`workflow.md`, `repos.md`, `brand.md`, `agent-tools.md` — its [U] items are unverified, `ui-stack.md`), summarised to the person. Q-1…Q-9 answered (`docs/questions.md`); Q-10 applied as recommended. Key answers: MVP Linux + Windows; private; own agent harness for local models is the core goal; idle RAM under 180 MB; no black boxes; answers to Q-1…Q-9 still open (Q-10 taken as recommended: all repos read-only, skipping `WMF-*`) |
| **Last stable point** | workflow v0.10.1 installed with `gw-init` |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | second research round (`docs/research/`; done: `gvterm.md`; running: `developer.md`, `local-harness.md`): reuse from `galivelop-terminal`, harness ideas from `galivelop-developer`, local-model harness practices; then `grilling` + `domain-modeling` (first decisions: the agent harness boundary, driving CLIs vs subscription terms, UI stack via a footprint spike) |
| **Check** | `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`: green (workflow checks only: there is no code or test yet) |

## For the next release

The workflow install. `main` does not exist on the remote yet: it waits for the three phases (review, environment, close).

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-04 — F0 research complete: agent-tools and ui-stack notes added.
2. 2026-12-04 — F0 research: workflow, repos and brand notes in `docs/research/` (subagents, sonnet low).
3. 2026-12-04 — F0 scope restated, gaps listed and Q-1…Q-10 asked; nothing researched or designed yet.
4. 2026-12-04 — workflow v0.10.1 installed; docs in English (secondary Spanish), code in English.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
