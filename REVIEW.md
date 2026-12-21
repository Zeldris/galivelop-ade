<!-- galivelop-workflow v0.11.0 -->
# Review guide

What the reviewer (`/code-review`, or any agent reviewing a diff) checks in every diff of galivelop-ade, besides the
usual bugs. The mechanical part is already done by the check (`python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`) and the git hooks; this is what needs
judgement. Each rule ends in `(check: …)`, naming what enforces it, or in `(judgement)` when there is no check; a
mechanical rule marked `(judgement)` asks for its check. The project fills it in; the workflow never overwrites it
once it exists.

## How to report

- Before reporting a finding, try to refute it: look for the code, test or hook that already covers it. Only what
  survives is reported, with its path and line. (judgement)
- Findings are also written to a file outside the tree (the scratchpad, or `"$(git rev-parse --git-dir)/review.md"`),
  not only to the conversation: a compaction or a handover loses them, and that file feeds the fix briefs and the
  minor findings logged as pending. (judgement)
- Every finding cites its **anchor**: a rule of `REVIEW.md` or `AGENTS.md`, an acceptance criterion of the task
  record (`docs/tasks/<id>.md`), a plan line or a demonstrated failure. Format:
  `path:line | severity | anchor | problem. fix.` (judgement)
- What has no anchor is not a finding: it goes apart, in an «Observations» section, with no severity, and does not
  block the verdict. (judgement)
- A fact that expires (a version, a price, a quota, a limit of an outside service) written in the diff carries its
  date and source; if not, it is a finding. (judgement)
- The review ends with one verdict of three: `SHIP` (nothing to fix), `SHIP WITH FIXES` (there are fixes, none blocks)
  or `DO NOT SHIP` (something serious or breaking). (judgement)

## One fact, one place

- A fact that already lives somewhere (a config file, a data file, a constant) is not repeated by hand in code,
  docs or the README; if it must be repeated, every copy changes in the same commit. (judgement)
- The workflow's settings live only in `.claude/gw.json` and only `.claude/gw/scripts/config.py` reads them. (judgement)

## Hooks and scripts

- The repo root comes from the script's own path (`$(dirname "$0")`) or `git rev-parse --show-toplevel`, never from
  `$CLAUDE_PROJECT_DIR` or the current directory: a session may start outside the repo. (judgement)
- A push hook checks **the commit being pushed**, not the working copy. (judgement)
- Hooks **fail closed** when a fact is missing (a commit the clone lacks, an API that does not answer), with the
  command that fixes it. Reasoned exception: the path keys (`log`, `reviewMark`, `recordsDir`, `proposalsDir`,
  `ciLocalLog`) are optional with an English default, so an absent one is not a missing fact. (judgement)
- Shell scripts run on bash 3.2 (macOS): no `mapfile`, no associative arrays. (judgement)
- A command run inside a `while read … done < file` (or `<<<`) loop has its input redirected (`< /dev/null`): if it
  reads it, it eats the loop's remaining items. Its test uses at least two items. (judgement)
- A fixed-name folder in a shared directory (`$TMPDIR`, `/tmp`) is per user, created with mode 700 and refused if it
  already exists as a symlink or owned by another user; single files use `mktemp`. (judgement)
- A script that makes commits is tested with the project's git hooks installed (the strict `commit-msg` included): a
  commit with `--no-verify` in the test hides the rejection it will really get. (judgement)
- Every change to a hook or script comes with its test case; a case that expects a failure checks the reason, not
  only the exit code. It applies to the project's own scripts. (judgement)
- The scripts under `.claude/gw/scripts/` are tested in the workflow's repo and are not edited here: a change goes
  to the workflow as a proposal, with `gw-harvest` (check: `config-guard.py` asks before they are edited). (judgement)
- A hook that asks or blocks is reviewed by **trying to get around it**: wrappers whose options take a value
  (`sudo -u X`, `sudo -uX`, `env -u X`, `nice -n 5`, `timeout 5`, `xargs -I{}`), the destination of copiers (`cp`,
  `install`, `rsync`, `dd of=`, `-t DIR`), an ancestor of the protected folder and a relative path or one with `..`;
  and the usual false positives (reading or copying **from** the folder, `git restore --staged`). Each form, its case.
  (judgement)
- `pkill -f <pattern>` (and `pgrep -f`) also matches the command that launches it when the pattern is in it
  (`bash -c "… pkill -f server"`), and kills it: use a pidfile, `pgrep -x` or a pattern that does not match itself
  (`[s]erver`). (judgement)
- An outside command launched with a time limit (`timeout`, a deadline of its own) kills **its process group**, not
  just the direct process: surviving children keep the output and the lock. Launch it as a group leader
  (`start_new_session`, `setsid`) and signal the group on expiry. (judgement)
- A runbook or brief that a scheduled task follows (a session with nobody watching) is reviewed as code, even if it
  matches `content`: what it says runs as it is. (judgement)

## Tests

- A component that the tests replace with a double (fake, mock, stub) also has a smoke test against the real thing:
  start it and make one end-to-end call. It is skipped locally when the real one is missing and fails in CI.
  (judgement)
- A test does not depend on the thing it checks existing (`if (existsSync(...))`, `if os.path.exists(...)`): if it
  is missing, the test fails or is visibly marked pending, never silently switched off. (judgement)
- A check that scans source text (a lint, the brand scan) lists in its task record the samples it must flag and those
  it must pass, and its test runs every one; each new scanner rule brings its samples. (judgement)
- A test that sets process-global state (the interface language) holds its lock for the whole comparison, baselines
  included; a translation test asserts the text differs from the English one, not only that it is non-empty (T15
  retro, block review). (judgement)
- A test of a Linux-only tool (it reaches `/proc`, `os.killpg`, signals) carries
  `@unittest.skipUnless(sys.platform.startswith("linux"), …)`: CI runs the Python tool tests on Windows too (retro of
  the `0.1.0` close). (judgement)

## Brought from another repo: adapt to this repo's contracts

- Code, scripts or rules brought from another repository are checked against **this** repo, not the original:
  formats, paths, file extensions, naming patterns, constants, configuration keys and task ids. (judgement)
- What comes from a project that ships another way (straight to the protected branch, or by pull request) is
  adapted to how this one ships to `main`. (judgement)
- A table or example in a guide that a script reads is read by that script in a test. (judgement)
- Code that reads what an agent or a person writes (the selector line, trailers, answers to questions) has at least
  one test with a real sample, copied from a transcript or the log. (judgement)

## Invariants

- A change that touches an invariant (a fact in one place only, an order of steps, a state that cannot happen) is
  reviewed by looking for **the other places that uphold it**: the change must not break any of them. (judgement)

## Browsers

<!-- Optional: web projects only; delete it if it does not apply. -->

- What is checked in several browsers and on mobile: APIs missing in Safari, `100vh` (the mobile browser bar), focus
  and keyboard. (judgement)

## Visible languages

- If `languages.ui` (`.claude/gw.json`) is not empty, every new text a user sees exists in each of those languages
  (labels, alternative texts, page titles, messages), and a translation is a real one, not the same text. (judgement)

## Task record

<!-- Only if `taskRecord.enabled` is true in `.claude/gw.json`. -->

- The `commit-msg` hook checks the form of the task record and of its decision log entries; the quality is read here:
  the `Why` is the real reason (not a restatement of the change), the `Alternatives` are real (options that were
  weighed, not filler), the `Change log` of the record matches the diff, and each `Acceptance` box names a test that
  really checks it (read the test, not just the name). (judgement)

## Project rules

<!-- The project fills this in: what is never published, domain rules, accessibility, performance, security. -->

- A test reads only what it creates: a path in a recording is moved into the test's folder, never read on the host.
  (judgement)
- No blocking I/O under `model.write()` on the UI thread (the agent's stdin, git, the disk): it goes in a job, and a
  finding of it is serious, not minor (T7 retro, Q-205). (judgement)
- An action that runs in a job: check what happens if its tab is left, or its session or worktree is removed, before
  the job ends (T9 retro, Q-260). (judgement)
- A background answer is judged against the state of its own root (workspace, branch, pull request), not against the
  active one; an answer dropped because its root is not active is read again on return, and "none" or "empty" shows
  only after a read that succeeded (T12 retro, block B review findings 1, 2, 4). (judgement)
- A new dialog is covered by the modal guard in `crates/gvade/src/views/keyboard.rs`: its own Escape is the only key
  that acts while it is open (T20 retro). (judgement)
