<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `f0-ddd` |
| **Phase / task** | F0 — domain-driven design (DDD) of the ADE. Not started; workflow v0.10.1 just installed |
| **Last stable point** | workflow v0.10.1 installed with `gw-init` |
| **Next step** | start F0: `grilling` + `domain-modeling` with the person; terms to `GLOSSARY.md`, decisions to `docs/adr/` |
| **Check** | `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`: green (workflow checks only: there is no code or test yet) |

## For the next release

The workflow install. `main` does not exist on the remote yet: it waits for the three phases (review, environment, close).

## Done (last 5)

1. 2026-12-04 — workflow v0.10.1 installed; docs in English (secondary Spanish), code in English.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
