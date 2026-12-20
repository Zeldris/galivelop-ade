# 2026-12-07 · gw-worker · pending · T8

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Chunk D, core part (done-when 9 and the core of 10): `gvade_core::trust` lists, per agent id, the repo paths of table
Q3 that exist in a workspace with their SHA-256 (a folder over its files sorted by `/`-separated relative path, the
path inside the hash), keeps the trusted lists in `<config dir>/gvade/trust.json` keyed by the canonical workspace
path (written through a temporary file and a rename), and compares a current list with the trusted one: trusted, not
trusted, or changed with each path marked new, changed or gone. A corrupt or other-schema file counts as not trusted
and its error is returned beside the status; recording over it renames it `trust.json.bad`.

## Alternatives

- Trusted list per agent instead of one path-to-hash map: rejected, an agent appearing or leaving would re-ask for
  files already trusted, and two agents share files (`CLAUDE.md`, `AGENTS.md`, `.claude/skills`).
- Concrete folders for "extensions" and "custom commands" of Gemini (`.gemini/extensions`, `.gemini/commands`) and
  for Claude's project subagents (`.claude/agents`) are not named in table Q3 itself; taken from the agents' usual
  layout and to be confirmed.

## Changed because

—
