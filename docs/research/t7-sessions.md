# Research for T7: agent sessions in the galivelop repos and in other ADEs

Gathered 2026-12-05 for T7's grilling round 2 (Q-181 to Q-192). Paths relative to each sibling repo (`../<repo>`); web
facts from official docs unless marked [S] (secondary source).

## Galivelop-workflow

- `scripts/merge-branch.sh` (cleanup, ~396-420) removes a worktree only under `*/.claude/worktrees/*`; elsewhere it
  warns and leaves it. It deletes a branch matching `branchPrefixes.agent` (default `worktree-agent-*`, `agent/*`)
  or one whose worktree is under `.claude/worktrees/`; never `keep` (`claude/*`). Merge is `--no-ff`, then check and
  related tests, then `git worktree remove` without force and `git branch -d`.
- D16: the task id is read from `agent/<id>-<topic>` and becomes the `Refs:` trailer.
- D136: a worktree locked by a live agent (`git worktree lock`) is left by `merge-branch.sh` with the commands to
  unlock and remove it; nothing in the workflow creates the lock. `doctor.py` `check_worktrees` reports worktrees
  whose branch is merged (`merge-base --is-ancestor` against `main` and `origin/main`; squash and rebase merges not
  detected) and suggests `git worktree remove -f -f` for a locked one.
- D6: `worktree.baseRef: "head"` in `.claude/settings.json` (Claude Code would cut from `origin/main` otherwise).
- Subagents in worktrees commit but never push, do not touch the log, run only related tests (the full check has one
  lock per repo) — `skills/gw-orchestrate-dealer/SKILL.md`.
- A Claude Code session started in a worktree runs the repo's hooks (`session-start.sh`, PreToolUse guards that may
  ask or deny, the `Stop` hook that may block over uncommitted work).
- An absolute `core.hooksPath` makes every worktree run the main checkout's hooks (pending E28/E29); the relative
  `.githooks` is right.
- The workflow copies no untracked files into agent worktrees (`worktreeLinks` is for the pre-push temporary
  worktree only). Workflow repos ignore `.claude/worktrees/`.
- The metrics ledger (`docs/metrics/ledger.jsonl`) is written by the `Stop` hook per agent and turn (keys `session`,
  `branch`, `refs`, tokens, model); the ADE must not write rows for a Claude Code session too, or a turn counts
  twice. Ledger lines can go missing in worktrees (pending.md:593).

## galivelop-shared-dealer

`gvsd`, a Python CLI in design that carries requests between repos through a private data repo. Nothing on sessions
or worktrees; its glossary forbids "worktree" as a project identity.

## galivelop-developer (`gvc`)

- `gdev/task.py`, `gdev/branches.py`: branch `local-<kind>/<name>`, worktree `<data_dir>/worktrees/<repo>-<hash6>-<name>`;
  preflight refuses a dirty tree, an existing branch or folder, and requires `core.hooksPath = .githooks`; on exit
  the worktree is force-removed and the branch deleted only if it has no commits beyond base.
- `gdev/schemas/event.schema.json` (`gdev.event/1`): no tool-call id, no plan, no cost, whole messages per round; the
  ADE's model stays ACP's.
- `gdev/core/permissions.py`: approvals are binary allow/deny per (kind, path); with no one to ask, deny.
- `gdev/proc.py`: stop kills the process group.

## galivelop-terminal (GVTerm)

`GLOSSARY.md` and `docs/marca.md`: status is colour plus icon — green ✓ done, celeste ● running, amber ◌ attention
(waiting for the person), magenta ✗ failure; no red, no spinner; a tool line starts with its kind as a neutral tag;
permissions and questions are amber bordered boxes; "unknown" is shown, never guessed; Esc returns from a full view.

## Other galivelop repos

No session schema or session UI anywhere. `galivelop-runtime`: the machine GPU lock `<state>/gpu.lock`, `flock`,
record `schemas/grun.lock.1.json`; lock files are never deleted (`docs/design/ddd.md:185`). Relevant to T18, not T7.

## Other ADEs

| Topic | Facts |
|---|---|
| Location and naming | Claude Code CLI: `<repo>/.claude/worktrees/<name>`, branch `worktree-<name>`, base remote default or `head` (code.claude.com/docs/en/worktrees); its desktop app: same, location and prefix configurable. Codex app: `$CODEX_HOME/worktrees`, detached HEAD until "Create branch here", uncommitted changes carried over. Vibe Kanban: temp dir, branch `vk/<id>-<slug>`. Zed: detached HEAD. Conductor: `~/conductor/workspaces/<repo>/<city>` [S] |
| Setup | Claude Code and Codex: `.worktreeinclude` copies ignored files such as `.env`. Conductor: setup script, ten ports per workspace, run script. Vibe Kanban: setup and cleanup scripts. Cursor: `.cursor/worktrees.json` [S]. Zed: `create_worktree` task hook |
| Return | Claude desktop: PR through `gh`, auto-merge, auto-archive when merged. Sculptor: merge button. Codex: hand-off to the local checkout |
| Cleanup | Claude Code locks worktrees while running; removes a clean one on exit; refuses deletion with unpushed commits; force needs a second key. Codex keeps 15 worktrees and snapshots before deleting. Zed archives a thread by saving git state and removing the folder. Vibe Kanban sweeps orphans at startup |
| Status | Claude agent view: working, needs input, idle, completed, failed, stopped; groups by "needs input" and "ready for review" (code.claude.com/docs/en/agent-view) |
| Restart | Most resume from a saved conversation; T7 does not (Q-178), T14 keeps transcripts |
