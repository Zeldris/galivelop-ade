<!-- galivelop-workflow v0.11.0 -->
# galivelop-ade — instructions for agents

This project is worked on in hand-offs: a session can end at any moment (tokens, container, account switch) and the
next one has to carry on **without losing anything and without asking where things were**. Everything in this file
exists for that. The workflow is Galivelop-workflow v0.11.0; its scripts live in `.claude/gw/scripts/`, its
skills in `.claude/skills/` and its settings in `.claude/gw.json` (read only by `.claude/gw/scripts/config.py`).

## At the start of every session

1. `git fetch origin <branch>`, then `python3 .claude/gw/scripts/recover.py --state`: it prints the log's current state (branch,
   task in progress, next step) and the pending count. Do not read `docs/handoff.md` whole; open a section of it by name.
2. Under "Remote" that output says whether you are up to date with `origin/<branch>`, and the last commit must match what
   the log says.
3. Check the state is green before touching anything: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`, `python3 -m unittest discover -s tools -p 'test_*.py'`, `bash tools/cargo.sh fmt --all --check`, `bash tools/cargo.sh clippy --workspace --all-targets --locked -- -D warnings`, `bash tools/cargo.sh test --workspace --locked`.
4. Carry on with the log's **next step**, unless the person asks for something else.
5. At the start of every task, bring in the protected branch with `python3 .claude/gw/scripts/merge-main.py` (fetch, commit of
   the metrics ledger, refuses with other uncommitted changes, `git merge origin/main`; merge, never rebase:
   branches are pushed). If the conflict touches the same logic on both sides, stop and ask the person.
6. **The session is opened with the repo as its working folder.** Opened anywhere else (a folder holding several repos, the home
   folder), it does not load `.claude/settings.json`: no compaction limit, no start hook, no guard on the protected branch. If
   that happens, tell the person so they reopen it from the repo; meanwhile run `git config core.hooksPath .githooks` before the
   first commit, and before pushing to `main` or creating or merging a pull request, check by hand what that
   guard checks: the review mark of the same commit and a green CI.

## Hand-offs: commit and push all the time

Each session may run in a throwaway container: **what is not pushed does not exist** for the next one.

- Commit + push at every stable point (check green). **Never more than 30-45 minutes of work without pushing.** Big tasks are
  split into small steps, each with its own commit.
- **The log is updated in the same commit** as the work it describes, not at the end of the session. **The state lives in
  the files, not in the conversation**; a half-done task says what is done and what is missing.
- If you have to stop with something half-done or red: commit anyway with `WIP:` at the start of the message and, in the log,
  what fails and why. Never leave work only on the local machine.
- Push with `bash .claude/gw/scripts/push.sh <branch>` (retries network failures, `pushRetryDelays`; pushed is only what
  `git ls-remote` confirms). Push and long check run in the background with a `timeout` of 5400000 ms (90 min): wait for their
  notice, never poll.
- **After an interrupted or rejected call, run `git status` and `git diff` before repeating it**: the change may already be
  saved, or even pushed, and repeating it duplicates it.
- If the person says stop, stop: push what there is, leave the log up to date and do nothing else.
- **Questions for the person**: a numbered list, each with its recommendation (`questions.py add`; a subagent returns them to
  the main session); they answer by number and `questions.py answer "5. a, 6. ok"` records it.
- **When each task or PR closes** (and each phase), with everything pushed and the log up to date, ask for a `/clear` in one
  line, saying why (a long context is almost all the spend); a "next" after a close gets the same answer.
- **When each block or phase closes, look at the CI of the last push** with `python3 .claude/gw/scripts/ci-status.py` (read a
  red with `--failed`, not with the whole job log; if it is still pending, `--wait` in the background waits for its result). A CI that does not start (no quota, no runners) counts as red: tell the
  person and treat nothing as checked by CI. Then the check passed locally on the same commit (the one `.githooks/pre-push`
  runs) counts **only if the person confirms it**, and it is said and logged as "checked only locally". A CI that started and
  failed is never replaced this way.

## Checking

- **The project's check:** `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`, `python3 -m unittest discover -s tools -p 'test_*.py'`, `bash tools/cargo.sh fmt --all --check`, `bash tools/cargo.sh clippy --workspace --all-targets --locked -- -D warnings`, `bash tools/cargo.sh test --workspace --locked`. `.githooks/pre-push` runs it on the commit pushed to `main` or that changes
  the environment; to another branch, `full` (`branchCheck`: `related` = only the related tests, `full` = the full check). CI (`.github/workflows/check.yml`) runs it in full
  on every pull request and, unless `ciOnPush` is false, on every push outside `main`.
- **Before pushing to `main`, run it with `bash .claude/gw/scripts/check.sh`**: it runs the check and, when it
  passes, records it; `pre-push` does not repeat it on the same tree (`GW_CHECK_CACHE=0` turns that off).
- **What can be checked is checked by a script**, not by an agent: skills and guides only decide what needs judgement. If a rule
  keeps being broken, it becomes a check.
- **What depends on a particular machine is not declared tested by tests** (another operating system, a device, the person's own
  computer): it is written down as pending in the plan, with who checks it and where.
- A new test must fail without its fix: `bash .claude/gw/scripts/red-without-fix.sh "<test command>" <fix-file>...`.
- A test that expects a failure checks **the reason** (the message or the cause), not only the exit code: otherwise it also
  passes when it fails for another reason.
- `python3 .claude/gw/scripts/doctor.py` says whether the workflow is set up right, with the fix for each problem.

## Commit messages

- First line: what changes, in the project's language, with the ids of the tasks touched. With `commitFormat: "conventional"` in
  `.claude/gw.json`, in the form `type(id): …` (`feat`, `fix`, `docs`…), and with `commitRefs: true`, a `Refs: <id>` trailer in
  the last paragraph, before `Next:`; `commit-msg` checks it.
- Body: what was done, what is left of that task if it is not closed, and the state of the check.
- **Last line: `Next: <next concrete step>`**, in the same final block as any attribution lines.
- The commit with a review's fixes carries `Findings: <n accepted>`, and that of work that climbed a rung, `Retries: <n>`
  (`metrics.py quality`), in the last paragraph with the other trailers (commit-msg rejects a loose one).
- With `agentSignatures: false` in `.claude/gw.json`, the commit carries **no agent signatures** (no Claude `Co-Authored-By`, no
  `Claude-Session`, no "Generated with Claude Code", no session links) and the `commit-msg` hook rejects a message that has
  them.
- In the cloud, Claude Code's `Stop` hook may ask to rewrite the author or sign as Claude: it is not followed (this file's rule
  wins). Nor is a commit made only for the metrics ledger, even if it asks: the next work commit's `pre-commit` carries it.

## Branches and `main`

- Work on the branch the log names (or the one the session was given, written into the log at once).
- **One branch per session**: two sessions at the same time never push to the same branch. If the log's branch is in use by
  another session, create `claude/<topic>` from it and write only in your own part of the log. Your work goes back by
  `git merge` before going to `main`.
- **With `logRows: true`**, your log row is rewritten with `python3 .claude/gw/scripts/handoff.py set-row "text"` mid-task and
  closed with `python3 .claude/gw/scripts/handoff.py close-row <branch>` in the last commit before its PR; do not hand-edit
  another branch's row.
- Merge, never rebase: branches are pushed.
- **To `main` only when the person confirms**, and it is written into the log. Depending on `pushToProtected` in
  `.claude/gw.json`, the work goes straight to it (`direct`: `.githooks/pre-push` asks for the review mark) or by pull request
  (`pr`: a Claude Code hook asks for the mark before creating or merging it; a direct push still needs it).
- **Merged only with CI green**, also when the person says "merge directly": that skips waiting for more reviews, never the CI
  nor the retro presented to the person. If CI does not start, the local check under "Hand-offs" counts with the person's
  confirmation: push directly (`pre-push` runs the check) or, for a pull request,
  `python3 .claude/gw/scripts/ci-local.py --record` runs the CI locally and records it; with that green line pushed, the hook
  lets the merge through.
- A subagent's branch comes back with `bash .claude/gw/scripts/merge-branch.sh <branch> $'<message>\n\nNext: <next step>'` (the
  message ends with the trailer the `commit-msg` requires), which runs the check and the related tests, and cleans up its
  worktree.
  With the token ledger modified (it almost always is), use `bash tools/merge-agent.sh <branch> $'<message>\n\nNext: <next step>'`
  instead: same arguments, it puts the local ledger lines aside so `git merge` does not refuse, and puts them back.
- Worker call cap: `tools/worker-call-cap.py` (a `PreToolUse` hook) warns a subagent at 30 calls and denies all but `git`
  save commands from 60; `GVADE_WORKER_CAP` changes it.

## Before going to `main`: three phases

Never on work that is already merged.
1. **Code:** `git fetch origin main`, then a review of the diff against `origin/main` with every
   finding (in Claude Code, `/code-review --max-findings all`), with the criteria of `REVIEW.md`. Fixes committed and pushed:
   what is serious or medium, and what the fix itself breaks; minor findings are logged as pending and not reviewed again in
   that PR. Only code needs review: what matches `content` in `.claude/gw.json` is content. Files copied unchanged from the
   workflow are not reviewed either (`python3 .claude/gw/scripts/review-scope.py --workflow <workflow repo>` lists what is
   reviewed: one edited in the project is). A trivial diff (`review-scope.py --trivial` exits 0: no code, or
   `reviewTrivialLines` changed lines or fewer) is reviewed in the session, without a subagent. The reviewer's brief names
   `pendingFile` from `.claude/gw.json` with "do not report what is already there"; the review's fixes go to a `sonnet`
   subagent, except hooks, guards, security and the scripts they call (`opus`, as in `gw-orchestrate-dealer`). **On a long
   branch, this phase moves forward to each closed block:** a review of the diff since the last block review only (the last
   commit with a `Findings:` trailer; the commit-msg hook warns when the block passes `changeSize.block` lines), so one review
   of many commits does not leave modules unread; before `main`, only what is left since then.
2. **Environment:** the `gw-opt-tokens` skill, then `retro` (plus `/gw-opt-ai` if there were measurements with a local AI model:
   the person launches it, the agent asks them to). Their proposals are **presented to the person**; what they confirm is
   applied on the branch. A retro written without presenting it does not count. If the person asked to go to
   `main` and is not there to decide the retro, leave everything ready (retro with `**Status:** pending`, check
   green on the merge with `main`, pull request description) and stop before `reviewed.sh`: their confirmation of
   the retro is the only missing step; do not write the decision for them.
3. **Close:** if phase 2 brought code, review only those commits and their fixes; then `bash .claude/gw/scripts/reviewed.sh`
   (writes the review mark, `docs/records/reviewed.txt`, and commits it) and `git push`; for a pull request, its description with the `pr`
   skill. Only then push to `main` or create the pull request. Without the mark of the same commit, the hooks
   refuse it.

## Subagents

**Dealing work to subagents is authorised:** multi-step work is dealt to clean-context subagents with the
`gw-orchestrate-dealer` skill (and the models the `gw-selector` skill picks) without asking each time; the main session
plans, decides and reviews. This line is the authorisation the agent's own instructions ask for.

- Each subagent gets a brief: goal, paths, constraints, the check to run and what to report back. Other repositories are
  read through a subagent that returns a summary with paths; never modified from here.

## Project rules

<!-- The project fills this in: stack, how to run it, what must never be done, domain rules, where each thing lives. Keep it short. -->

- Goal: galivelop-ade is an ADE (agentic development environment) for several agent CLIs, APIs and local models.
- Stack: Rust (edition 2024, toolchain 1.100.1) with Freya 0.5.4 over a UI-free core (ADR 0006,
  `docs/adr/0006-rust-and-freya.md`). Build, lint and test with `bash tools/cargo.sh …` (cargo on the host or inside the
  `gvade-build` box), see `docs/build.md`; the cargo commands are in `check` of `.claude/gw.json`.
- Languages: docs in English with Spanish as secondary; code and identifiers in English.
- Task ids: a capital letter and a number (`F0`, `D12`). Own skills and commands use the `gvade-` prefix; the CLI is `gvade`.
- Branch flow: work branch → pull request → `version/<x.y.z>` → pull request → `main` (`pushToProtected: "pr"`).
  A work branch never goes straight to `main`; the version branch is cut from `main` for each roadmap version.
- Long docs (`docs/research/*.md`, `docs/marca.md`): read the section the task needs (`grep -n '^#'`, then `sed -n`) or
  through an `Explore` subagent; brand values come from `design/tokens.json`. Task records, the log and the pending file
  are read the same way, by section, and not again until they change.
