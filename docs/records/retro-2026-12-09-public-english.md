# Retro: public English surface, straight to `main` (2026-12-09)

**Status:** P1 applied, P3 applied (b), P5 decided (a), P2 deferred.

Open: P4 (description and topics) waits for the person to say who applies it; P5 waits for the person to turn the setting on, checked with `gh api repos/Zeldris/galivelop-ade/private-vulnerability-reporting`.

Scope: branch `docs/public-english`, cut from `main` (`34a8c6d`) outside the `version/*` flow, with the README,
CHANGELOG, CONTRIBUTING, SECURITY and the GitHub templates. Spend: 24 main calls, average context 66k, one `sonnet`
reviewer, no compaction. The session is short and cheap, so `gw-opt-tokens` finds no change worth making: the two
heaviest results (a roadmap plus build doc read, and a branch listing) were 60k and 28k dragged, and a subagent
would not have cost less.

## Proposals

### P1. Treat the public text files as content (project-specific)

`content` in `.claude/gw.json` matches `README`, `CHANGELOG`, `CREDITS` and `docs/`, but not `CONTRIBUTING.md`,
`SECURITY.md` or `.github/*.md`. A markdown-only change therefore counted as 92 lines of code (limit 30) and needed a
reviewer. Add `CONTRIBUTING`, `SECURITY` and `^\.github/.*\.(md|yml)$` to `content`... except workflow YAML under
`.github/workflows/`, which is code. Cost: one line of `gw.json` (guarded file: the person edits or confirms).
Risk: a template that breaks something goes unreviewed; templates cannot break the build, so none.

### P2. A link check for the public files (project-specific, automated check)

The README links `docs/build.md`, `docs/roadmap.md` and ADRs. `main` is behind `version/0.1.0`, so a link that
resolves on one branch can break on the other. Add a small script to the check that resolves every relative link in
the root `*.md` files and fails on a missing target. Cost: about 40 lines of Python and one entry in `check`.
Risk: a false failure on an anchor; checking files only, not anchors, avoids it.

### P3. The log on a direct-to-`main` branch (decision for the person)

This branch edits `docs/handoff.md` on `main`, whose log is older than the one on `version/0.1.0`. When `main`
flows back into `version/0.1.0` the two logs conflict. Options: (a) keep the edit and resolve the conflict taking
`version/0.1.0`'s log, with a one-line note in the PR; (b) drop the log edit from this branch. Recommended: (b),
because the work is one PR and the commit and the CHANGELOG already record it; the next `version/0.1.0` session
adds the row.

### P5. Private vulnerability reporting is off (decision for the person)

The review found it (serious): `SECURITY.md` and `ISSUE_TEMPLATE/config.yml` link to GitHub's private reporting, which is
disabled on the repo, so the link leads to a page that takes no reports. Options: (a) the person turns it on in
Settings, Code security, then it works as written; (b) the files name another private contact, which the person
supplies (an email goes public, so I do not choose one). Recommended: (a), one click and no address published.
The merge waits for this.

### P4. Repo description and topics (the person applies)

Description and topics are the one public item that is not a file. Proposed text is in the PR description. Applying it
with `gh repo edit` publishes it immediately, so the person runs it.

## For Galivelop-workflow

- **A documented path for work that goes straight to `main`.** `AGENTS.md` says a work branch never goes straight to
  `main`; this task did, on the person's word. The workflow could name it (a `main-direct` task type: branch from
  `main`, PR to `main`, no version branch, log row optional) so the agent does not infer it.
- **`review-scope.py --workflow` on a version mismatch.** The copy at `../Galivelop-workflow` is v0.10.2 and `main`
  carries v0.10.1, so the script refuses to say what is vendored and the trivial count includes vendored files.
  Accept a tagged copy or fall back to the manifest in the repo.
- **`agent-map.py` on a project with no map** exits with a note, which is fine; no change.

## Skills

`gw-selector` and `gw-orchestrate-dealer` were not needed: 7 small files, written in the main session. `retro` and
`gw-opt-tokens` worked as written. No open minors cluster on a script touched here, so no sweep task is proposed.
