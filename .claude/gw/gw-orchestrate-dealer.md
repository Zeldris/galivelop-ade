# gw-orchestrate-dealer — project notes

Read by the `gw-orchestrate-dealer` skill before dealing work. Belongs to the project.

## Briefs

- **`gw-reviewer`:** each brief says "review the diff yourself, with the criteria of `REVIEW.md`; do not call
  `/code-review`". The skill otherwise forks a background review that nobody reads (266k in T5, 93k in T4). Drop this
  line once the workflow ships Q-111 (T5 retro, Q-125).

## Git while dealing

- **No commit while a push runs:** wait for its notice. A commit made during the pre-push check went up unchecked
  and `push.sh` reported failure (T37 retro, Q-136).
- **The log commit before merging a reviewed chunk carries `Findings: <n>`**, or the "review overdue" warning repeats
  on a reviewed block (T37 retro, Q-137).

## Chunks and context

- **One done-when group per chunk**, so that a worker ends near the ~30-call cap; three T6 chunks ran to 33-43 calls
  (T6 retro, Q-160).
- **After a chunk is merged and pushed, with the context past 80k, ask for a `/clear`** (log first) instead of letting
  the session compact (T6 retro, Q-158).
