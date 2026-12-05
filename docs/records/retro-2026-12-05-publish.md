# Retro 2026-12-05: publishing the repository and the licence on main (T6)

**Status:** approved (Q-172 a, 2026-12-05): P1 to be applied in the next work branch, P2 sent to the workflow
(below), P3 decided: no new rule.

## Measured

Whole publishing session (`measure.py --hours 0`): 144 calls, 12.8M input (95 % cache reads), 147k output, average
context 89k, 6 compactions against a budget of 2.

## Candidates

1. **P1, project: tests leave `/tmp`.** A push failed with 20 tests on `Disk quota exceeded`: `/tmp` is a tmpfs with a
   per-user quota shared with other sessions. Change: the test run of `tools/cargo.sh` creates its `TMPDIR` under
   `~/.cache` and removes it on exit. Cost: a few lines and a test. Risk: folders left behind by a killed run.
2. **P2, general: a checklist for making a repository public.** The steps were found one by one: identities across all
   branches, `privateCheck.allowEmails` on every branch that carries the address, Actions disabled in a new repository
   (CI state `none`), a repository-local noreply email changing the detected agent language. Goes to the workflow.
3. **P3, spend: no new rule.** The history rewrite and its verification ran in the main session. `gw-orchestrate-dealer`
   already says to deal such work out; the counterweight is a `/clear` when this closes.

## For Galivelop-workflow

- P2 above.
