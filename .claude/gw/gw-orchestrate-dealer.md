# gw-orchestrate-dealer — project notes

Read by the `gw-orchestrate-dealer` skill before dealing work. Belongs to the project.

## Briefs

- **`gw-reviewer`:** each brief says "review the diff yourself, with the criteria of `REVIEW.md`; do not call
  `/code-review`". The skill otherwise forks a background review that nobody reads (266k in T5, 93k in T4). Drop this
  line once the workflow ships Q-111 (T5 retro, Q-125). **Every review goes to `gw-reviewer`, never `general-purpose`**
  (T11: two opus `general-purpose` reviews, startup 23.6k against 13k, 4.9M).
- **Review brief, copied whole** (T10 retro P2: without it three reviews paid a second context, 2.35M). On trial: the
  next task's retro compares the accepted findings with T10's. It also serves the review before the PR when the diff
  changes under 300 code lines; above that, that review keeps `/code-review` (T48 retro, Q-332: a nested second context,
  407k).

  ```text
  Review `git diff <base>..<head>` (chunk <id> of <task>): <what it does, one sentence>.
  Review the diff yourself, with the criteria of REVIEW.md; do not call /code-review.
  Read the diff, then the functions it touches and their callers; of docs/tasks/<task>.md only "<sections>".
  Known items are in docs/records/pending.md: search it, do not report what is already there.
  Look hard at: <the risk of this chunk: races, data loss, Windows paths, checks that fail open>.
  Change nothing, and build nothing unless a finding needs it to be confirmed.
  Return each finding with file:line, severity (serious, medium, minor), the input or state that breaks it and the fix;
  then what you read and did not read. No findings is a valid answer.
  ```

## Git while dealing

- **No commit while a push runs:** wait for its notice. A commit made during the pre-push check went up unchecked
  and `push.sh` reported failure (T37 retro, Q-136).
- **The log commit before merging a reviewed chunk carries `Findings: <n>`**, or the "review overdue" warning repeats
  on a reviewed block (T37 retro, Q-137).

## Chunks and context

- **One final review per task:** when the wave being closed is the task's last, a single `gw-reviewer` brief asks both
  what is missing and what breaks across chunks, as two separate sections of its report (T9 retro, Q-258).
- **One done-when group per chunk**, so that a worker ends near the ~30-call cap; three T6 chunks ran to 33-43 calls
  (T6 retro, Q-160). **Size each chunk for 35 calls or fewer** (one done-when group, about three files touched): T7
  chunks still ran to 50-80 calls (C2: 80 calls at 87.7k average context, 7.0M, 23 % of the subagent spend), because
  the cap is only a brief line; a hook that enforces it is proposed to the workflow (T7 retro).
  T8 workers still ran to 40-88 calls at 62-76k average context (E3 + Q-235: 88 calls, 5.8M): **never bundle a
  question's fix or a second group into a chunk**; it becomes its own chunk (Q-244). T11 workers still ran to 88, 62,
  58 and 43 calls (~17M): split a chunk into two briefs before dealing it, each with a single done-when group, and
  inline that group in the brief so the worker does not reread the task record.
  **A catalogue sweep (translating or rewording a long file such as `strings.rs`) goes at most ~75 functions per
  chunk**, and the brief says "at 30 calls, commit and stop, reporting what is left": T15 chunk 1 ran 59 calls,
  3.36M input, a third of the task's spend (T15 retro, P1).
- **Workers wait without polling:** each brief says "run `check.sh` and `tests-for` in the foreground with a `timeout`
  of 600000 when they fit; otherwise one `Monitor` with an `until` loop; never an empty wait (`sleep 1; echo
  waiting`)". T7 workers made 89 `Monitor` calls, each paying the whole context (about 5M; T7 retro).
- **After a chunk is merged and pushed, with the context past 80k, ask for a `/clear`** (log first) instead of letting
  the session compact (T6 retro, Q-158). T8 still ran to 116k ceilings with 7 compactions (budget 2); a hook that
  prints the context after `merge-branch.sh` or a push is proposed to the workflow (Q-243).
- **A new test must fail by assertion without the fix** (revert the fix, not the signature): a compile red proves
  little. The worker says under EVIDENCE which kind of red it got (T12 retro: B3a, B4 and B5 gave compile reds only).
- **A `gw-reviewer` cannot create files:** its brief says "reply with the findings; the main session writes the findings
  file" (T12 retro).
