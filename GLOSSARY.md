<!-- galivelop-workflow v0.10.2 -->
# Glossary

Vocabulary of galivelop-ade. The workflow's terms come first; the project adds its own domain terms below and keeps
them up to date (skill `domain-modeling`). The workflow never overwrites this file once it exists.

## Workflow terms

- **Log**: `docs/handoff.md`, the state of the work for the next session: branch, task in progress, next step, check.
- **Hand-off**: one session ending and another carrying on from the log, without asking where things were.
- **Stable point**: a state with the check green, committed and pushed.
- **Check**: the project's commands that must pass on every pushed commit: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- **`WIP:` commit**: a commit pushed with something half-done or red; the log says what fails and why.
- **Protected branch**: `main`, what is published; it only receives reviewed work, with the person's
  confirmation.
- **Review mark**: `docs/records/reviewed.txt`, the committed file holding the sha of the last reviewed commit; the hooks
  accept code up to it.
- **Content vs code**: content (what matches `content` in `.claude/gw.json`) needs no code review; everything else
  is code.
- **Subagent brief**: what a subagent receives: goal, paths, constraints, the check to run and what to report back.
- **Retro**: the session retrospective before going to the protected branch; its proposals are presented to the
  person, and what they confirm is applied on the branch.
- **Proposal (`.gw-new`)**: a workflow file the update could not apply without losing local changes; merged by
  hand, then deleted.

## Project terms

<!-- **Term**: definition, and where it lives in the code. -->

**Workspace**:
One git repository opened in the ADE, whether or not it uses Galivelop-workflow.
_Avoid_: project, folder

**Repos folder**:
A folder the person names whose direct git children the ADE lists to open, newest commit first; linked worktrees are
left out. Lives in `gvade-core` (repos folder listing) and in the app state file.
_Avoid_: workspace folder, root, library

**Recent list**:
The workspaces opened in the ADE, newest first, at most 20; an entry whose path is gone stays, dimmed, until the person
removes it.
_Avoid_: history

**Agent**:
A program that works on a workspace for the person, such as Claude Code, Codex or `gvc`.
_Avoid_: bot, assistant, backend

**Model**:
The language model an agent uses.
_Avoid_: engine, AI

**Provider**:
Where a model runs: a remote API (Anthropic, OpenAI-compatible) or a local server (Ollama, llama-server).
_Avoid_: backend, engine, host

**Agent session**:
One conversation between the person and one agent, working in its own worktree and branch of a repo; the worktree is
`<repo>/.claude/worktrees/<name>` and the branch `agent/<name>` (T7). Lives in `gvade-core` (sessions) and in the app
state file.
_Avoid_: chat, thread, run

**Session base**:
The commit an agent session was cut from (the workspace's HEAD when it was created) and the branch HEAD was on; a
session is merged when its branch tip is an ancestor of that branch's current tip.
_Avoid_: parent, origin

**Session changes**:
What an agent session changed: its uncommitted changes (the worktree against its HEAD, hunk by hunk, each accepted or
pending) and its session commits since the session base, read-only (T9).
_Avoid_: edits, delta, patchset

**Accept / Reject** (of a change):
Accept puts a file or hunk of the session changes in the worktree's index, ready to commit; reject discards it from
the worktree after saving it as a patch, so the last reject can be undone (T9).
_Avoid_: approve, keep, revert

**Workspace checkout**:
The working tree of the repo folder opened as a workspace, the person's own, as against the worktrees of agent
sessions (T11).
_Avoid_: main worktree, local copy

**Git job**:
One long git or workflow-script operation the ADE runs for a workspace (fetch, push, a merge with its check, the
check), shown with its live output and able to be cancelled; one at a time per workspace (T11).
_Avoid_: task, process, run

**Bring in**:
Merge an upstream branch, or the workflow's protected branch, into the current branch; never a rebase (T11).
_Avoid_: pull, sync, update

**CI status**:
GitHub's verdict on the last pushed commit of a branch: green, red, pending, none or unknown; as against the Check,
which runs on this machine (T12).
_Avoid_: build, pipeline, check status

**Cleanup view**:
The view that lists a workspace's ended agent sessions, with whether each is merged, dirty or unpushed, plus foreign
and orphan worktrees, and removes or forgets them.
_Avoid_: trash, archive, garbage

**Harness**:
The program that turns a model's replies into actions on a repo (read, search, edit, finish) under the person's
rules; for local models it is `gvc`, not the ADE.
_Avoid_: wrapper, runner, agent loop

**Guard parity**:
The rule that every agent the ADE drives obeys the same workflow guards as Claude Code does.

**Approval**:
The person's yes or no to one action an agent asks to take.
_Avoid_: permission prompt, confirmation

**Workflow card**:
The ADE's summary of a repo that uses Galivelop-workflow: branch, task, next step, check, open questions and the
number of pending items, shown in a band under the workspace header, where each open question can be answered.
_Avoid_: dashboard, status panel

**Repo manifest**:
The file in which a repo declares, in the `gvade` namespace, what the ADE can show and run for it.
_Avoid_: project config, plugin file

**Turn**:
One prompt and everything the agent does until it gives its stop reason, with its model calls and tool calls (ACP's
prompt turn).
_Avoid_: round, step

**Model call**:
One model reply and what the harness does with it.
_Avoid_: turn, step

**GPU lock**:
The machine-wide reservation of the GPU that local model work takes in turns; the ADE shows who holds it and who
waits.
_Avoid_: Ollama turn, GPU turn

**Panel**:
A view a repo manifest declares: a file or a command's output shown as a table, list or log, with no repo code
running inside the ADE.
_Avoid_: plugin, widget, extension

**Task**:
A unit of planned work with a workflow id (`F0`, `D12`); an agent session may be tied to one, and spend is counted
per task and per session.
_Avoid_: ticket, issue (an issue is GitHub's)
