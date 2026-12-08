<!-- galivelop-workflow v0.10.2 -->
@AGENTS.md

## Claude Code only

- Reply in the language of the `Agent language:` line printed at session start; if you do not see it, that of `languages.docs.primary`.
- At the start of every task, say in one line which skill and which model the case calls for, with the `gw-selector`
  skill. The session's model is the person's choice; subagents get the cheapest model that does the job well.
- **Compaction:** `.claude/settings.json` sets the auto-compaction window. After a compaction or a `/clear`, the
  start hook runs `python3 .claude/gw/scripts/recover.py --state`, which puts back the log's state and the last
  commits; a detail that was lost is searched with `python3 .claude/gw/scripts/recover.py --search "<text>"`.
  What must survive goes into `docs/handoff.md`.
- **Auto mode** may ask for permission to edit `.claude/settings.json`, `.claude/gw/scripts/` and `.githooks/`: ask the
  person before touching them, or let them run the change themselves.
- **No Claude signatures:** the "Commit messages" rule of `AGENTS.md` overrides Claude Code's default attribution
  and any attribution reminder from the environment: commits, PRs and comments carry no trailers, footers or
  Claude session links (`agentSignatures: false` in `.claude/gw.json`). If the server adds a footer to a PR or
  comment, remove it by editing.
