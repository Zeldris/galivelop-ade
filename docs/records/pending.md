# Pending

What is still open; the log only points here. Add and remove items in this file.

## Pending

- T11 (A3c review, minor): `merge_made` reads HEAD after the job slot is freed.
- T7: before opening a PR, run `clippy` for the Windows target too (`bash tools/cargo.sh clippy -p gvade-core --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings`): an unused `mut` outside Unix reached PR #10's Windows run. `gvade` does not build for that target here (Skia needs Visual C++); for its tests, swap `#[cfg(unix)]` for `#[cfg(any())]`, run `clippy` on that test and put it back (T10: three unused helpers).
- Public docs review, minor: `CHANGELOG.md` has a `0.0.0 (untagged)` heading with no link target; add one when `v0.0.0` or `v0.1.0` is tagged.
- Public docs review, minor: `CHANGELOG.md` lists T8 as added while `docs/roadmap.md` on `version/0.1.0` still shows it `pending`; fix the roadmap row there.
- Public docs review, minor: `CONTRIBUTING.md` branch flow does not mention the docs-only exception that goes straight to `main`; decide whether to name it.
- Public docs review, minor: the log's `Phase / task` row on `main` still describes the 0.0 release; refresh it at the next `main` log edit.
- T1 Windows figures: the person runs the `measure` script of `spike/t1-footprint` on another machine with Windows (Q-48); not blocking T2, the MVP is Linux.
- T8 · Q-209 (decided 2026-12-07, when the ADE versions close): a real test with Codex (codex-acp) in the ADE, looking for a way to make every Codex command ask (execpolicy rules, hooks, a newer approval policy) so it leaves read-only mode; until then Codex runs read-only. The first MVP is Claude; the other agents follow step by step.
- T8 · chunk C/Q-237 review, minor (`crates/gvade-core/src/agent/client.rs` ~89-99 and ~356-358): a `current_mode_update` that arrives after `session/new` but before the `set_mode` answer is older than the mode the ADE set, yet `mode_reported` suppresses the synthetic update; Gemini reporting `yolo` then accepting `default` silently leaves a false auto-approve warning. Always send the synthetic update once `set_mode` is accepted, or only skip it for an update after the answer.
- T8 · chunk C/Q-237 review, minor (`crates/gvade/src/model.rs` ~732-738, `views/session_pane.rs` ~81-88): no `gvade` test that a Codex session shows the read-only header note and a Gemini one shows none.
- T8 · chunk C/Q-237 review, minor (`crates/gvade-core/src/approval/guard.rs` `extend`): a hook command in both `settings.json` and `settings.local.json` runs twice; Claude dedups identical commands. Dedup by (matcher, command) when joining, with a test.
- T8 · chunk C/Q-237 review, observation: an agent that accepts an unknown start mode id with `{}` is assumed to be in it; check `start_mode` against `availableModes` from `session/new` when given. Doc lines at `guard.rs:2` and `crates/gvade/src/sessions.rs:205` pass the line width.
- T8 chunk C (person, with the real agents installed): check against a real `gemini --acp`, `opencode acp` and `codex-acp` that the start modes (`default`, `read-only`) are accepted and that opencode asks before edits and commands with `OPENCODE_CONFIG_CONTENT` = `OPENCODE_ASK_CONFIG` of `crates/gvade-core/src/agent/offered.rs`, which carries both the V1 (`permission`, `bash`) and V2 (`permissions` rule list, `shell`) forms (Q-238): check that opencode starts with it (the other version's unknown keys are not rejected) and asks before edits and shell commands. Only the fake agent tests cover it now.
- T8 · Q-237: PreToolUse hooks from the person's ~/.claude/settings.json are not run by the ADE in 0.1; only the workspace's `.claude/settings.json` and `.claude/settings.local.json` are (trust-gated). Reading the personal file needs its own trust path; revisit after 0.1.
- `install`/`setup` in `.claude/gw.json` are empty: a cloud session with no cargo and no box fails at `tools/cargo.sh`; add a rustup install there when the project is worked from the cloud.
- T33 · T3 review, minor (brand scan, `crates/gvade/tests/brand.rs`): `#` plus 3/4/6/8 hex digits in any string is a hex colour (`"PR #482"`, `"#cafe"`); accept only `#rrggbb`/`#rrggbbaa` or a `#` that starts the string.
- T33 · T3 review, minor (brand scan): `0x10ffff` (highest code point, terminal code) is a hex colour; tie the rule to a colour context.
- T33 · T3 review, minor (brand scan): `Color::TRANSPARENT` is flagged; allow it or document the exemption, when the first pane needs a "no background".
- T33 · T3 review, minor (brand scan): every file named `tokens.rs` under `crates/` is skipped, not only `crates/gvade-core/src/tokens.rs`.
- T33 · T3 review, minor (brand scan): string tracking restarts on each line (a CSS colour on the second line of a multi-line string is missed) and a `'"'` char literal flips it.
- T3 review, minor (`crates/gvade/src/main.rs`): `window_uses_the_dark_theme_colours` checks the label's ink, not the `fondo` background.
- T34 · T3 review, minor (`tools/tokens.py`): malformed JSON (a non-dict child or `$extensions`, a missing `space`/`espacio`/`letra`/`duracion`/`font` group) crashes instead of listing errors; other groups or colours nested deeper than `color.<group>.<leaf>` are dropped silently.
- T34 · T3 review, minor (`tools/tokens.py`): `json.dumps` writes non-ASCII as `ñ`, not valid in Rust strings (`ensure_ascii=False`); `write_text` writes CRLF on Windows (`newline="\n"`).
- T34 · T3 review, minor (`tools/tokens.py` `compare`): it copies the arithmetic of GVTerm's `theme()` instead of reading GVTerm's generated output; a change of hue order there goes unseen.
- T34 · T3 review, minor (`tools/tokens.py`): no tests; nothing covers `validate`'s messages or the `compare` parsers (`css_color`, `css_shadow`, `css_blocks`). One test per error message checking its text, plus small CSS and Python samples.
- T3 review, minor (`crates/gvade-core/src/contrast.rs`): `peligro`, `ok-texto` and `alga` are not in `texts()`; they equal state colours today, but a change to them alone goes unchecked.
- T34 · T3 review, minor (`tools/tokens.py` `compare`): `css_blocks` keeps a variable's first definition (CSS uses the last), takes descendant selectors such as `:root[data-tema='oscuro'] [style*=…]` as theme blocks, and `norm` does not lowercase the shadow colour.
- T36 · T4 chunk B review, minor (`crates/gvade-core/src/state.rs:182`, `presence_of`): with `repo/.git` unreadable (`chmod 000`) git says "not a git repository" or answers for a parent, so the repo is Missing and removal is offered; before Missing, return Unverified when `path/.git` exists but cannot be read, with a real-git test.
- T36 · T4 chunk B review, minor (`crates/gvade-core/src/state.rs:352`, `set_aside`): checks the name is free, then `rename` overwrites on a possibly stale `find()`; two instances can lose the original. Claim the name without clobbering (hard link + remove, or a `create_new` placeholder) or lock; a vanished source is Nothing.
- T36 · T4 chunk B review, minor (`crates/gvade-core/src/state.rs:383`, save): a `.tmp` left by a crash is named `pid.0`; a later run with the same pid fails its first save on `create_new` with AlreadyExists. Retry with the next counter on AlreadyExists.
- T36 · T4 chunk B review, minor (`crates/gvade-core/src/state.rs:519`, `decode`): does not truncate `recent` to `RECENT_LIMIT` nor dedup `recent`/`open_workspaces` (a hand-edited file keeps 30 entries; a duplicate open path survives one close). Dedup and truncate in `decode`, with a test.
- T36 · T4 chunk B review, minor (`crates/gvade-core/tests/state.rs:237` and `:284` first half, `crates/gvade-core/tests/repos.rs:158`): the failure tests check only the variant (a report exists, Write, Folder), not the reason; assert the reason or the `io::ErrorKind` (AGENTS.md "Checking").
- T4 chunk C review, minor (`crates/gvade-core/src/content.rs:108`, `read`): the path is resolved three times, so a concurrent writer can swap the file for an outside symlink or a FIFO (hang). Open once with `O_NONBLOCK|O_NOFOLLOW`, check `is_file()` and containment on the handle; on Windows check the final path or record the race.
- T4 chunk C review, minor (`crates/gvade-core/src/tree.rs:43`, `entries`): any stat error keeps the path as a file, also `InvalidFilename`; one deeply nested index entry (`a/` x 5000, 50 MB) grows memory with depth squared. Leave those out and cap the component count, with a test.
- T4 chunk C review, minor (`crates/gvade-core/src/tree.rs:33`, `entries`): a tracked folder replaced by an outside symlink shows as a folder with the indexed names found there. Drop paths with a symlink ancestor (cached per folder), with a real-git Unix test.
- T4 chunk C review, observation (not run on Windows): a repo symlink to a UNC path would be followed by `canonicalize` (`content.rs:96`) or `entries()` before refusal, contacting the host; reject non-normal components and check `read_link` targets first.
- T36 · T4 chunk D review, minor (`crates/gvade-core/src/state.rs:247`, `restore`): a stored root later replaced by a symlink (repo moved, link left) restores with `Workspace.root` = target while the state keeps the link path, so reopening adds a second entry and a listing of the target repeats it under Recent. Re-key the state to the resolved root, with a Unix test.
- T4 chunk D review, observation (`crates/gvade-core/src/welcome.rs:51`): a symlink beside its target in one repos folder gives two rows in one section, counted as one by `single_match`.
- T4 chunk E review, minor (`crates/gvade/src/model.rs`, `apply` of a tree scan): a re-read of the open file after the scan was queued does not change the ticket, so an older scan can put back content from before an outside edit. Add a read counter to the open file and drop the scan's file after a newer read; same shape for a repos folder removed and re-added in one welcome round (per-folder sequence).
- T4 chunk E review, minor (`crates/gvade/src/model.rs`, `save`): the whole state is written without looking at the disk, so two running instances overwrite each other's recent list with no notice. Merge or notify when the file holds a valid state that differs from the last saved one, or enforce a single instance.
- T4 chunk F review, minor (`crates/gvade/src/views/tree_handle.rs:52`): the grab is cleared only on global pointer up, so a cancelled touch or a release the OS never delivers leaves it set and the next move resizes the tree. Clear it also on touch cancel and on loss of app focus, ignore non-primary ups, with a test.
- T4 chunk F review, observation (`crates/gvade/src/lib.rs:36`): a panicking job re-raises in a UI-thread task; catch it and report an error outcome.
- T4 chunk G review, minor (`crates/gvade/src/views/welcome.rs:125`): on Linux with no portal and no zenity `rfd` answers `None` and "Open folder" does nothing. Show a notice that points to the path field.
- T4 chunk G review, minor (`crates/gvade/src/views/welcome.rs:136`): `open` and `open_known` run git on the UI thread, so a slow mount freezes the window. Queue the opening as a job.
- T4 chunk G review, minor (`crates/gvade/src/views/welcome.rs:318`): while filtering, a folder with no repos says no name matches, and broken repos are listed whatever the filter.
- T4 chunk G review, minor (`crates/gvade/src/model.rs:295`): `notify` does not deduplicate notices as `save` does.
- T4 chunk G, not tested: the native folder dialog (`crates/gvade/src/views/dialog.rs:24`) on the Deck with and without a portal (the person, on the Deck) and on Windows; copy and paste in the own field (the headless runner uses the real system clipboard); input method composition and the look of the fields in a real window.
- T4 chunk H review, observation (`crates/gvade/src/views/workspace.rs:78`): only the oldest notice shows, nothing says more are waiting, no test covers two notices, and `max_lines(4)` can cut a long error.
- T4 chunk H review, observation (`crates/gvade/src/views/sidebar.rs`): tooltip and menu are overlays, so scrolling with a menu open carries it over the title or the "Open" entry; a long name in the folded tooltip near the bottom can run off the window; two entries with the same initials look alike until hovered.
- T4 chunk I review, minor (`crates/gvade/src/views/file_view.rs:425`): every row sends y=1 to `EditableEvent::Down`, so two quick clicks at the same x on different lines count as a double click and copy a word. Tell lines apart, with a test.
- T4 chunk I review, minor (`crates/gvade/tests/file_tree.rs:436`): the "Read-only" block cannot fail (passes with `with_allow_changes(true)`). Assert through the editor or drop it.
- T4 chunk I, accepted limit (Q-105): the file view has no selection by touch, and dragging past the edge scrolls only vertically and only while the pointer moves; a finger drag has to scroll. Revisit after trying it on the Deck.
- T4 chunk I review, minor (`crates/gvade/src/views/file_view.rs:454`): once scrolled sideways, line numbers leave and code lies under the resize handle's 44 px, so a press there resizes the tree. Keep the gutter fixed and clip the text.
- T4 chunk I review, minor (`crates/gvade/src/views/file_view.rs:284`): tests replace the clipboard with `Copier`, the real `Clipboard::set` is never run and its error is dropped. Add a smoke test or record the manual check.
- T4 chunk I review, observations: with `tree_error` and no rows the pane also says "No files" and the error note has no line limit; switching workspaces loses the file view's scroll and selection; Ctrl+A, Ctrl+C drops the final newline; no tests for Shift+click or dragging past the top; a very long line is laid out whole.
- T4 chunk I, not tried: the real system clipboard and a touch device (the person, on the Deck); Windows.
- T4 chunk J1 review, observation (`crates/gvade/src/model.rs:455`): refreshes during a scan coalesce, so a git scan that never answers (no time limit) blocks F5 and focus refresh until the workspace is reopened; no test closes or switches while a follow-up refresh is queued.
- T4 chunk J1 review, observations: a held Ctrl+W (key auto-repeat) would close one workspace per repeat; hiding and showing the tree with Ctrl+B resets its scroll; a window that starts unfocused might scan twice at start (`crates/gvade/src/views/keyboard.rs:96`, not tried in a real window).
- T4 chunk J1, not tested: the real window focus event and the native folder dialog on Ctrl+O (the person, on the Deck); AltGr and the shortcuts on Windows.
- T4 chunk J2 review, minor (`crates/gvade/src/views/tree_pane.rs`): a focused tree row that a refresh pushes out of sight, or whose file is deleted, is unmounted and the focus is lost, so the arrows stop until Tab or a click.
- T4 chunk J2 review, observations: Ctrl+Tab with the context menu open closes it without returning focus, and "Close workspace" from the menu leaves focus on nothing (`crates/gvade/src/views/sidebar.rs:259`); switching back to a workspace shows its tree at the top, so the selection may be out of sight; welcome rows around `Pressable` are unkeyed and may drop focus when rows shift (not tried).
- T4 chunk J2 review, cleanup: the path-hash `DiffKey` is written three times (sidebar, tree pane, welcome) and `file_view.rs` draws its own focus border instead of using `ringed`.
- T38 · T5 chunk A review, minor (`crates/gvade-core/tests/workflow.rs` ~113-143): the three gw.json failure tests (parse error, not an object, key not a string) only match `Problem::Unparseable(_)`, so any cause passes any test; assert the reason's text.
- T38 · T5 chunk A review, minor (`crates/gvade-core/src/workflow.rs` read_source): the path is stat'ed then opened by name, so a file swapped for a FIFO in between blocks the scan thread, and a parent swapped for an outside symlink is read; open once (O_NONBLOCK|O_NOFOLLOW on Unix) and check the handle, as the pending item for content.rs. Also: a stray `## ` heading inside a question ends the entry here but not in questions.py, and is_heading ignores code fences in the state section.
- T38 · T5 (minor, block B review): the folded band always says "N open questions", so a missing or unreadable questions file shows "0 open questions" (its notice only shows open), and BAND_EMPTY can never show; leave the count out when a Questions notice exists, or make the core's questions an Option like pending (crates/gvade/src/views/workflow_band.rs summary).
- T38 · T5 (minor, block B review): card text is cleaned only of control characters, and only in notice paths; bidi and format characters (U+202E, U+2066-2069, U+200B) from a repo's log, questions or gw.json reach the band and can reorder or hide text; clean every card text and test with U+202E (crates/gvade/src/views/workflow_band.rs one_line).
- T38 · T5 (minor, block B review): each notice in the open band is one line with an ellipsis, so with a long configured path the reason is cut off at narrow widths; show notices wrapped (crates/gvade/src/views/workflow_band.rs).
- T38 · T5 (minor): the card's pending count takes only '- ' lines, while handoff.py's PENDING_ITEM also counts '*', '+', '1.' and '1)' items, so both can disagree on a file using those markers; align them, updating the test pending_counts_the_top_level_entries (crates/gvade-core/src/workflow.rs pending_count).
- T38 · T37 chunk A review, minor (`crates/gvade-core/src/questions.rs` heading parse): Python's `\d` takes non-ASCII digits, so `## Q-٣` is entry Q-3 to `questions.py` (which rewrites it as `## Q-3`) while the Rust write keeps that line inside the previous entry; accept Unicode decimal digits or refuse such a heading with its reason, with a fixture.
- T38 · T37 chunk B review, minor (`crates/gvade/src/views/workflow_band.rs` ok button): the answer written to the file is the button's label `strings::ANSWER_OK`, so translating it would change what is written; write a constant `"ok"` kept apart from the label.
- T38 · T37 chunk B review, observation (`crates/gvade/src/views/workflow_band.rs` answer controls): after answering by keyboard the focus goes back to the window root, so the next Tab starts from the top; move it to the next open question's field, with a headless keyboard test.
- T6 · A1 review, minor (`crates/gvade-core/src/agent/jsonrpc.rs` `send_request`): `on_response` runs on the reader or supervisor thread, so a callback that calls `close` waits forever and one that calls `call` waits out its timeout; document the `RpcHandler` rules on `send_request` or make `close` return at once from those threads.
- T6 · A1 review, minor (`crates/gvade-core/src/agent/process.rs` line reader): `read_until` has no length limit, so a child that writes without a newline grows memory and the session never ends as malformed; cap the line (e.g. 64 MiB), report it with its line number, with a test.
- T6 · B review, minor (`tools/record-claude.py` sanitizer): only `system`/`init` lines are cut to known keys; `result`, the top level of `rate_limit_event` and other `system` lines pass unknown keys through; print the unknown keys of non-`init` line types to stderr.
- T6 · B review, minor (`tools/record-claude.py` `missing()`): it only checks that the interrupt was sent, so a rerun whose turn ends first leaves a success result in `interrupt.jsonl`; also require an `error_during_execution` result or an aborted assistant line.
- T6 · A2 review, observation (`crates/gvade-core/src/agent/client.rs` permission handler): a request that arrives after a cancel is answered `cancelled` at once but still sent as a `Permission` event, so T8's UI would ask about something already answered; flag the event or do not send it.
- T6 · C1 review, minor (`crates/gvade-core/tests/agent_claude.rs` write-denied replay): the adapter reads the real host path `/work/repo/new.txt`, so the test passes because that file is absent; have the fake replace the `/work/repo` placeholder in `out` lines with the session folder (`GVADE_FAKE_FOLDER`). → T39.
- T6 · C1 review, minor (`crates/gvade-core/src/agent/claude/updates.rs` `text_before`): its guards are tested only on literal paths; add a hand-made `Write` through a symlink into a claude-owned folder set with `CLAUDE_CONFIG_DIR`, so removing `canonicalize` fails a test. → T39.
- T6 · C1 review, observations (`crates/gvade-core/src/agent/claude.rs`, `claude/updates.rs`): an `assistant` text block that had no deltas is lost (claude's non-streaming fallback and synthetic API errors; not in the recordings); a blank line from claude ends the session as malformed; a too old `claude` still runs the first prompt for up to the close grace, because `init` arrives only after it. → T39: the lost text block without deltas and the blank line.
- T6 · C1 fixes, observations (`crates/gvade-core/src/agent/process.rs`, `claude/updates.rs`): the process group is killed only when the close grace expires, so an agent that exits by itself may leave children; on Unix a terminal's Ctrl+C no longer reaches the agents; the 1 MiB cap does not bound an `open` on a hung mount.
- T6 · Q-150 (`crates/gvade-core/src/agent/claude/updates.rs`): a `Write`'s old text is read when the `assistant` line arrives, so an auto-allowed `Write` may race it; `tool_use_result.originalFile` could correct it under the same size and claude-owned rules.
- T6 · C2 review, observations (`crates/gvade-core/src/agent/claude.rs`, `claude/permissions.rs`): a `can_use_tool` after `cancel` is answered at once but still sent as a `Permission` event (as the A2 one in `client.rs`); answered requests stay in `asked` for the session; a `result` with a new non-error subtype is skipped and leaves the turn open (`TurnInProgress` until the process ends); `close` sets `closing` before it waits, so a `claude` dying mid-turn at that moment loses its error event. → T39: the non-error `result` subtype and the error lost by `close`.
- T6 · C2 observations (`crates/gvade-core/src/agent/`): a permission still pending when the turn's end arrives stays pending, in both adapters; tool input floats re-serialize through `serde_json` without `float_roundtrip`; the cancel-window fix in `client.rs` has no client-level test (only the desk's, `tests/agent_permission_race.rs`).
- T6 · wave close, observations (`crates/gvade-core/src/agent.rs`, `agent/client.rs`, `agent/claude.rs`): the two adapters differ behind `Agent` and no test runs both through one sequence: a wrong protocol version is an `Err` of `start_session` in ACP, an old or missing `claude` version only an error event after the first prompt; `session_id()` is `None` for Claude until the first `init`; after a malformed line `prompt` and `cancel` return `Ended` in ACP and `Protocol` in Claude. The trait's doc states only the session id; T7 needs the rest.
- T6 · wave close (T8): a `TodoWrite` becomes a plan and never a `tool_call`, yet its `can_use_tool` is a permission request for that `tool_use_id`, so the approval UI is asked about a call it never saw announced; neither the record nor a doc says so.
- T6 · Q-154 (decided 2026-12-05, a later task; `crates/gvade-core/src/agent/claude.rs`): a `control_request` of a subtype other than `can_use_tool` is skipped, so `claude` may wait for an answer; answer it with a `control_response` of subtype `error`. → T39.
- T6 · C4 review, observations (`crates/gvade-core/src/agent/claude.rs`, `claude/turn.rs`, `claude/permissions.rs`): after the policy cancels one request, the other requests of the turn stay pending and new ones still reach the policy; the error of a failed `success` reads "ended the turn with `success`: …". The C4 worker adds: a dropped `PermissionReply` stays pending until `cancel` or the process ends, and moving `begin_turn` under the state lock closes a race no test reaches deterministically. → T39: the requests left pending after a policy cancel.
- T6 · C3, observation (`tools/record-claude.py` `answer_to`): file tools are allowed only inside the throwaway repo, but a case that allows `Bash` allows any command `claude` asks to run (from chunk B); check the command before answering `allow`.
- T6 · C3 review, observation (`crates/gvade-core/tests/agent_claude.rs`): the drop of a subagent's text deltas is tested only on hand-made lines (the subagent recording holds its messages, with `parent_tool_use_id`).
- T7 · A1 review, observations (`crates/gvade-core/src/session.rs`): `create_dir_all` and `fs::copy` of `.worktreeinclude` follow symlinks in the worktree's parent folders, so a copy can land outside the worktree; an MSYS-style `core.hooksPath` on Windows (`/c/hooks`) is not `is_absolute()` and gives no notice; the exclude line has no gvade marker, so a later cleanup cannot tell it from the person's own. → A2/D or a later task.
- T7 · B review, observations (`crates/gvade-core/src/agent/`): the Windows PATH lookup ignores PATHEXT (`.bat`, `.com`; npm `.cmd` and native `.exe` work); a `claude --version` that exits non-zero throws away its stderr.

## T7 A2c (minor, from the reviews)

- `is_gone_worktree` compares a `..` inside a gitdir lexically; a `..` that passes `canon` is not handled.
- A forced removal keeps neither ignored files nor the files of an untracked nested repo.
- `-head` / `-wip` names under `refs/gvade/removed/` share the branch namespace (a branch `x-wip` can collide; fails closed).
- A `claude/x` branch and a session named `claude` collide on `refs/gvade/removed/claude` (fails closed).
- A refused `HeldByOther` after `keep` can leave refs written.
- The fail-closed re-list check after `forget_entry` has no test that reaches it.
- `git status` in a folder whose `.git` file is gone walks up to the main repo (reads Clean); a `read_dir` error in the listing lists nothing.

## T7 C1 (minor, from the review)

- `end_unfinished` runs in `Model::load` on the UI thread: one `git worktree list` per unfinished session (plus `tasklist` or PowerShell per kept one on Windows); list the locks once per workspace root or run it as a job.
- A start job that panics or whose answer is dropped leaves `starts[ticket]` at Starting for good, and a panic after `lock_worktree` leaves a worktree locked by our live pid; catch the panic in the job, answer Failed and unlock. `starts` also grows without bound: remove entries once the dialog has read them.
- `started()` adds the session even if its workspace was closed while the job ran, and the agent is unreachable; close the live session at once and report Failed.
- A start that fails at `lock_worktree` or at the agent leaves branch and worktree unrecorded and the name taken, and the message does not name the leftover; `lock_worktree`'s `AlreadyLocked` is ignored (a foreign lock then runs unowned and is never released): treat it as `StartError::Lock`.
- `pump_sessions` runs on the UI thread each tick and `LiveSession::pump` spawns `git worktree unlock` when a session ends; unlock as a job.

## T7 C2 (minor, from the review)

- `crates/gvade/src/model.rs` preview job: `GitCli::default()` is built inside the job, bypassing the injected `SharedGit`, so a test's fake git does not reach `suggested_name` or `preview`; let both take the `Git` trait (`head` is on it, `run` and `read` are not).
- "detached" and the `branch (hash)` layout are literals in `Model::previewed`; an unborn HEAD gives `Base: ` with nothing, and the refusal (`NoCommits`) only comes after Create. Move to `strings::base_detached` and `base_unborn`, and disable Create with a note when there is no commit.
- `crates/gvade/src/views/new_session.rs`: `return rect()` comes before `use_state` and `use_a11y`, so the hook count changes by render; it works only because `lib.rs` mounts the dialog when it is `Some`. Take the hooks first or pass `dialog` as a prop.
- `crates/gvade/src/views/new_session.rs`: with no agent offered, Create stays enabled, `submit("", "", "")` runs and `NO_AGENT` shows twice; disable Create and show the text once.
- `crates/gvade/src/views/new_session.rs`: the card is not modal for the pointer (the sidebar behind it still takes presses); add a backdrop that takes pointer events. Esc is global to the window, not to the dialog.
- Observations (C2): Ctrl+N without an active or Ready workspace does nothing and says nothing; the `agent` buttons have no mark beyond the "Agent: X" line; a start that fails after its dialog was dropped is shown as a notice with the raw reason.
- T7 chunk C3, `model.rs`: the session's worktree tree is read once in `open_session` and never refreshed while the agent creates files; queue a `SessionTree` job on tool-call completion or on F5/focus.
- T7 chunk C3, `views/keyboard.rs`: Esc is global, so it also closes the pane when meant for the sidebar menu/tooltip or a field, and every Esc with no pane open does `model.write()`; emit `CloseSessionPane` only when `opened_session().is_some()` and not already handled by a popup.
- T7 chunk C3, `views/session_pane.rs`: only a wheel with `delta_y > 0` stops following (sign unverified against Freya), not scrollbar drags, touch or keys; the scroll-to-End on each render runs before the new rows are laid out; confirm the sign in a test and read the position from the scroll controller.
- T7 chunk C3, `model.rs`: `note_user` after `prompt` and the `UserMessageChunk` arm both push User entries, so an adapter that echoes the prompt (ACP replay) shows it twice; check the adapters and keep one path.
- Observations (T7 C3): no rendered UI test for the pane (follow-the-end and Esc untested in a window); Windows: tree names use `file_name()` so `\` is fine, the pending Windows clippy item still applies; theme: no hard-coded colours.

## T7 C4a (minor, from the review)

- `views/session_pane.rs`: after Stop the tracker stays Working until the agent's `TurnEnded`, so Stop stays shown and each click sends another interrupt; if the agent never ends the turn, Send stays disabled. Add a "Stopping" state with Stop disabled.
- `model.rs` `send_prompt` and `cancel_turn` run under `model.write()` on the UI thread and `claude.rs` writes the stdin line synchronously: a stuck child or a very large prompt can freeze the window. A Job cannot hold the `LiveSession` today; give the agent a send queue (T44).
- `views/widgets.rs` `Field::render`: the box-follows-model clear writes the editor during render when `value` is empty and the editor holds text; a paste or IME commit that bypasses `value.set_if_modified` would be wiped. Drive the clear from the `Sent` result.
- `views/keyboard.rs`: Ctrl+C with no selection and no turn is swallowed; Enter with Ctrl or Alt also sends (only Shift is checked).
- Observation (T7 C4a): the input has no rendered UI test (multiline height, wrapping, emptying after Send are untried by hand).

## T7 C4b2 (minor, from the review)

- `views/close_confirm.rs`: not a real modal: only the card is focusable, global shortcuts (Ctrl+W, Ctrl+Tab, new session) still run behind it, and focus goes to the card, not to "No, keep it". Gate the keyboard handler on `pending_close` and autofocus No.
- `model.rs` `request_close` on a root not open sets `closing` (invisible) and a second request replaces the first; return `Closed` when the root is not in `self.sessions`. `close()` returns early for such a root, so live sessions of it would not be closed (fine today).
- Esc closes via `on_global_key_down` and also fires when the session input (Stop/Esc) has focus: check it does not double-act.

## T7 C4b3 (minor, from the build)
- App exit not tried in a real window (the person checks on the Deck: close with a turn running asks; Yes exits; No keeps; closing an idle app exits within a tick, 250 ms). `ExitGate`'s 3 s valve has no test.
- `Model::end_all` (exit) runs `close_all`'s git calls on the UI thread, as `close` does.

## T7 C4b1 (minor, from the review)

- `model.rs` `select()` writes the answer to the agent's stdin under `model.write()` on the UI thread (a stuck child freezes the window), like `send_prompt` (T44).
- A request the agent withdrew is not detectable: the box keeps showing it until answered, and the answer is then not delivered.

## T7 D1 (minor, from the review)

- `views/cleanup.rs`: the view stacks with the new-session dialog and the close confirmation (the pointer reaches the sidebar behind it) and one Esc closes both. One modal at a time, with a backdrop that takes pointer events.
- Missing tests: a stale cleanup answer (reopen or switch before apply), the drop on switch and close, the shortcut gate (`views/keyboard.rs` `run`); also a row error and the short-commit base. The list scroll is untried in a window.

## T7 D2a (minor, from the review)

- `crates/gvade/src/model.rs` (removal refused): a `Refusal::Unreadable` offers «Remove anyway», but core's forced remove always fails for an unreadable worktree; treat it like `Locked` (shown under refused, no force) and test it.
- `crates/gvade/src/model.rs` (Remove job): a panic in the job leaves `removing` set and every Remove button disabled until restart; catch it in `Job::run` and answer `Removal { result: Err(..) }`.
- `crates/gvade/tests/session_cleanup_view.rs`: no tests for switching workspace or reopening the view with a removal or confirmation pending, nor for the Err path (text under refused and re-read; notice when the view is closed).

## T7 D2b (minor, from the review)

- `crates/gvade/src/model.rs` (`unlocked`): it filters by `view.ticket`, but any `load_cleanup` with the Unlock in flight changes the ticket (Forget in `forget_session`, the end of a Removal), so with the view open on the same root the Unlock's `HeldByOther`/`Err` is lost silently. Fix: filter by root (and by the view still being open) instead of by the read's ticket, or give the Unlock its own ticket; test: Forget while the Unlock is in flight with the lock already changed => `refused` is still shown.

## T7 D2c (minor, from the review)

- `crates/gvade/src/model.rs` (`forgotten`): if the worktree folder comes back between the Forget job and its answer, `forget_missing_session` returns false and the view says «not forgotten», but git's entry is already gone and a record is kept whose worktree git does not list. Fix: tell that case apart (entry dropped, folder back, record kept) and say so, or check `try_exists` again in core right before `forget_entry` and write down the window left.
- `crates/gvade/src/model.rs` (`forgotten`): a Forget refusal is filtered by `view.ticket == ticket`, but `forget_session` is not blocked by `unlocking`; an Unlock answer arriving with a Forget in flight calls `load_cleanup`, changes the ticket and the refusal is lost silently (the reverse of the D2b `unlocked` item). Fix: filter the refusal by root and open view, as the `Err`; test: Unlock answered with a Forget in flight shows `refused`.
- `crates/gvade/tests/session_cleanup_view.rs` (`entry_listed`): compares only `file_name()`; enough in a scratch repo but weaker than core's `listed`.

## T7 close (minor, from the Windows CI fix of PR #3)

- `crates/gvade-core/src/session/lock.rs` (`same_path`): canonicalises both sides but falls back to the raw path when one is gone, so on Windows a deleted worktree (`C:/…` from git against `\\?\C:\…` or a different case) may not match. Fix: canonicalise the parent and keep the missing leaf, as the `canon` helper of `crates/gvade-core/tests/session_cleanup.rs` does; test on the Windows CI with a gone folder.
- `crates/gvade/src/model.rs` (`submit_new_session`): Enter or Create while the dialog's preview is pending is dropped without a word (the button is disabled, but Enter on a field is not); seen as a Windows CI timeout in `enter_on_a_bad_name_shows_why_in_the_dialog`. Fix: keep the request and submit when the preview lands, or show «waiting for the preview».
- Flaky test: `agent_contract.rs:385` `a_version_that_never_comes_is_given_up_with_everything_it_started` waits only 5 s for the killed grandchild; red on CI run 47926121141 (`104b296`), green on rerun. Fix: wait longer (or poll on exit) before asserting.

## T8 wave 1 (minor, from the reviews)

- `crates/gvade-core/src/approval/source.rs` (append of "Always"): the temp file has a fixed name (`<key>.json.tmp`), no lock and no fsync; two appends at once lose a rule or leave invalid JSON, which turns all allow rules off. Fix: unique temp name in the same folder, `sync_all` before `rename`, a file lock around read-modify-write.
- `crates/gvade-core/src/approval/rule.rs` (`fold`) and `source.rs` (`workspace_key`): case folding only under `cfg!(windows)`, never run. Check on the person's Windows: `C:\Repo` against `c:\repo` and `\\?\` paths; add to "Pending outside the tests" of `docs/tasks/T8.md`.
- `crates/gvade-core/src/trust.rs` (`record`): a corrupt file is moved to a fixed `.bad`, overwriting an earlier one; reuse StateFile's `*.bad.N`. No lock against concurrent writes.
- `crates/gvade-core/tests/trust.rs`: one test escapes with `.codex/..` instead of a symlink; the `.bad` test does not check the moved file's content.
- Trust list (Q-215): what is not a file of the workspace is left out: `@skills-dir` plugins, `AGENTS.md` of parent folders, opencode `instructions` globs, Codex skills marked [U]. A later task decides how the gate covers them.
- Observations from the chunk A review, for chunk E or a question: an ACP `edit` is always mapped to `Edit`, so a `Write(x)` deny never applies; an unreadable deny/ask rule is dropped while allow rules stay on (fails open, unlike Q-221); a prefix allow approves redirections that write files (`Bash(echo *)` → `echo x > .git/hooks/pre-commit`); on macOS and Windows `Edit(.env)` does not stop `.ENV` (and on Windows `.env.`, `.env::$DATA`); `append_allow` stores text as is, so an "Always" made from a command with `*` approves far more than what was approved.

## T8 wave 2 (from the reviews)

- `RuleSet::always_rule` takes one call: chunk E must not build "Always" from only the first location of a request with several.
- `updates::locations` hardcodes Claude tool names (`file_path`, `notebook_path`) with no dated source; add it to `docs/research/approvals.md`.
- D2a fixes: the 9 new trust tests went red only by not compiling (API change), none by an assertion; no negative test that `Shown` cannot be built outside `gate()`; check whether this repo's own hooks give "command not understood" markers (D2b, when the dialog shows them). Sources of `HOOK_SETTINGS`, the workspace variables and `context.fileName` are [U, 2026-12-07]: verify with web access.
- Trust list: `CLAUDE.md`/`GEMINI.md` of subfolders are not listed [U].
- Trust list, not covered yet (D2a): `statusLine.command`, `apiKeyHelper`/`headersHelper`, `command`/`args` of `.mcp.json`, hooks in skill and agent frontmatter, Codex hooks.
- T8 B1 review: matching hooks run one after another, so the worst wait is the sum of their timeouts (n×60 s); Claude runs them in parallel and drops identical commands. Spawn them all and join under one deadline.
- T8 B1 review: `DEFAULT_TIMEOUT = 60` (`guard.rs`) carries no date or source, and Claude Code may have raised the command-hook default to 600 s (v2.1.x, unverified); check https://code.claude.com/docs/en/hooks, add date and URL, and update done-when 4 if it changed.
- T8 B1 review: matchers use the `regex` crate, not JS RegExp: lookaround and backrefs give BadHook and that guard does not run (Q-236); unanchored search assumed to match Claude, not verified against its source.
- T8 B1 review: exit 0 JSON reads only `hookSpecificOutput.permissionDecision`; Claude also honours `continue: false` and the deprecated top-level `decision: approve|block`.
- T8 B1 review: hook stdin leaves out `transcript_path`, `permission_mode` and `tool_use_id`, and Edit/Write `tool_input` carries no `old_string`/`new_string`/`content`, so a hook that inspects the content sees nothing.
- T8 B1 review: hooks come only from root `.claude/settings.json`, not `settings.local.json` or `~/.claude/settings.json`, which Claude also runs (Q-237 open).
- T8 B1 review: hook stdout/stderr buffers have no size limit, so a hook that floods its output grows memory until it ends.
- T8 B1 review: a `try_wait` error is reported as `GuardNotice::NotStarted`, not as its own notice.
- T8 B1 review: on Windows `taskkill /T` cannot reach a process whose parent already ended (`x & exit 0` past the timeout); a Job object would; on unix a process that leaves the group (`setsid`) still holds the pipes and its reader thread is left behind.
- D2b minors (review `4993b56`): `Model::new` and `app`/`app_with`/`app_offering` default to `TrustGate::Off` (fail open for a new constructor; default to `Unavailable`, tests opt into `Off`); Gemini system settings paths in `sessions.rs` cite only Q-229, no date or source (check on real installs, also `system-defaults.json`/`GEMINI_CLI_SYSTEM_DEFAULTS_PATH` and `%ProgramData%`); `trust.json` path built by hand beside the state file instead of `TrustStore::in_config_dir`, `trust_gate()` untested.
- D2b leftovers (`85eb6de`): a start whose gate answer arrives after `end_all` can open the dialog during exit and leave its worktree; the trust-after-close and late-start discard paths in `model.rs` have no test red without them; no gate `TrustError` test after the worktree is prepared; the core trust unit test uses a fixed temp folder per process; trust records from before the worktree entries ask once more.
- E1 minors (review of `agent/T8-e1-policy`, `b38cbf5`): `RuleSet::notices()` is never surfaced, so an unreadable settings file silently turns its allows off (forward to `Model::notices` in E2); `session_policy.rs` leaves NoAllowOnce, deny without reject-once (cancel) and Unmapped untested, and the production loader `sessions::session_rules` is never exercised (tests inject their own).
- E2a minors (review of `agent/T8-e2a-always`): keeping an ended session's last rule notices (`model.rs`, taken before the queue removal) has no test; the rules file is written synchronously on the UI thread on an Always press (small file, but a slow config folder would stall the pane; T44).
- T8 B2 review: when a session's guard queue is dropped, jobs still waiting load settings and run their hooks before `queue.upgrade()` fails, so the cancel arrives n×timeout late; check the weak ref before `(guards.load)()` (`gvade/src/sessions.rs` ~359).
- T8 B2 review: no test reaches the production wiring (`launch_with` passing agent id and trust to `session_guards`); add one through `launch_trusted` with an untrusted settings file (hook not run, request NotChecked).
- T8 B2 review: `Model::trust` defaults to `TrustGate::Off`, which now also runs untrusted repo hooks; make the default `Unavailable` and set Off only in test builders (`gvade/src/model.rs` ~850). The real app is safe (`window()` uses `trust_gate`).
- T8 B2 review: a hanging hook blocks every later request of that session (including ones no hook matches) up to its timeout; requests settled by a deny rule can overtake queued ones.
- T8 B2 review: Claude is detected by the string `"claude"`; key on `Way::Claude` or a shared constant. `Resolver::Guard` allow arms (sessions.rs ~445, `strings::allowed_by`) are dead code.
- T8 B2 review: with rules not checked and a guard asking, the result is NotChecked and the guard's message never reaches the box.
- T8 B2 review: settings are read from the workspace root but hook scripts run from the worktree copy, hashed at the gate (Q-230) but not re-hashed per request as the settings file is.

## T8 close (from the Windows CI fix of PR #4)

- `crates/gvade-core/src/approval/rule.rs:416` (`rule::resolve`): stops at a trailing `..`; for a path that does not exist yet (`root/link/../new.rs`) it returns it unchanged and `components()` resolves `..` by text, so the "given vs followed" link check can miss a link followed by `..` and an allow rule can apply where Claude would act elsewhere. Security-relevant, pre-existing. Fix: carry `..`/`.` as the last part, then walk up to the parent.
- 8.3 short names on Windows (`RUNNER~1`): a path given with a short name never matches an allow rule (compared with its long canonical name), so it always goes to the person. Fails safe; a real fix needs `GetLongPathNameW`.
- `trust::slashes` now drops the `\\?\` prefix on Windows: trust records written before show their outside-the-workspace entries as changed once. Also, on Linux a `\` inside a file name is still shown as `/` (old behaviour).

## T9 A1 (minor, from the review)

- `crates/gvade-core/src/changes.rs` `merged()` checks the limit on each side separately: 3000 accepted + 3000 pending lines in one file come back as a 6000-line Text body. Fix: check the merged counts when `limit` is set.
- `changes.rs` `read` uses `?` on both parts, so a NoBase error also hides the uncommitted changes; NotAncestor with no merge base reports "the session base is gone". Fix: return the uncommitted part regardless (commits as a Result), separate NoBase message.
- `changes.rs` `{sha}^1` fails for a root commit in the range (after `merge --allow-unrelated-histories`). Fix: diff a parentless commit against the empty tree (`diff-tree --root`).
- `changes/untracked.rs` `count_lines`: a file over the byte limit still has its lines scanned up to 5001 (a file without newlines is read whole). Fix: skip counting, or cap the bytes read, once the size alone is past the limit.
- Observation: a path deleted in the index but still on disk comes back twice (Deleted and Untracked); `load_whole` picks the first.
- Observation: raw and patch come from two git calls and race with an agent writing; one `--patch-with-raw -z` call would remove it.
- Observation: a symlink→regular type change shows only the symlink line.
- Observation: pending hunks' `@@` numbers count from the index, not HEAD (two numberings in the view).
- Observation: `load_whole` re-reads every file to load one.
- Tools: something rewrites `docs/metrics/ledger.jsonl` in an agent worktree, and the worker committed it; merging then refused over the main tree's own uncommitted ledger (resolved by hand). For the retro.

## T9 A2, A3, B1 (minor, from the reviews)

- **A2 actions:** the clash suffix and a clock set back break "newest" patch (`actions.rs:457`); a second undo re-picks the same patch (`:240`); `read_dir` errors reported as nothing to undo (`:246`); a failed untracked delete gets the wrong error and leaves its patch behind (`:182`); raw pathspec git errors on take-back of an untracked file and on accept of an already-staged deletion (`:110`, `:118`). Observations: an agent write between `reject_file` reading the diff and restoring is lost unsaved (only outside the app, actions are off during a turn); an untracked nested repository is neither refused nor handled (accept adds a gitlink); accepting the symlink hunk of a regular-to-symlink change first fails as Stale; a hunk with repeated context can apply at another copy once the file shifted; reject folder names Windows refuses fail as a Save error; `tests/changes_actions.rs:305` fails if run as root; each file action reads the whole worktree status.
- **A3 commit:** observations: no identity gives git's "Author identity unknown" text as Refused; `commit.gpgsign` with a slow gpg or GUI pinentry blocks `GitCli::run` (no timeout): B2 runs commit in a job; the sha returned is HEAD after hooks (a post-commit amend changes it).
- **B1 tab:** a commit row's name never says folded/unfolded (`:319`); `worktree.is_dir()` stats the disk on every pane render (`session_pane.rs:49`); an empty added/untracked file says "No change in the content" (`changes.rs:416`). Observations: one Label per diff line in a plain ScrollView, no virtual scroll (5000 lines, unlimited after "Show anyway"); side by side picked by window width, not pane width; B2's refresh must reset the `selected` and `whole` indexes or a stale index panics (`:160`, `:162`).
- **B1 tests missing after the fixes:** no test switches to another session while the tab reads (the test cannot write the model's State from outside the pane), and none covers the "Show anyway" retry or the ignored press while it loads (a failing `load_whole` is hard to set up). The fix commit `7aaafba` was re-made with `--no-verify` to drop the ledger (its message had passed commit-msg first).
- **A2 stale stamp:** binary and too-large files are compared by a `stamp` (index blob, size, mtime), not a content hash: a rewrite keeping the same size within one mtime tick passes as unchanged.
- **B2a keys:** the hunk's focus key includes its accepted/pending state, so after `a` or `u` the re-read remounts it and focus is lost (`views/changes.rs:811`).
- **B2a reject:** file-level Reject is offered on a file with an accepted hunk and core always refuses it (`views/changes.rs:207`).
- **B2a undo:** a reject that fails after saving its patch leaves the older reject in `undoable`, while Undo applies the newest patch on disk (`model.rs:1457`): clear `undoable` when a reject fails. Observations: a prompt can be sent while an action runs, so git and the agent write at once; `strings::CHANGES_BLOCKED` omits take back; `a`/`u`/`r` act on a focused file row that is not the one shown, and do nothing on the header buttons; "Show anyway" is lost after each action; Undo does not survive an app restart; each render clones every uncommitted `FileChange`.
- **B2b-1 count:** `commit::accepted_files` lists unmerged paths too, so a conflicted merge shows a file accepted and enables Commit, which git then refuses (`commit.rs:80`: add `--diff-filter=u`).
- **B2b-1 silent hook:** a hook that fails with no output leaves a blank area under the commit box; nothing visible says the commit failed (`views/changes.rs:186`). Observations: the output scroll starts at the top of the tail, so the last error lines are out of view; the untouched prefill commits an empty subject when no hook refuses it; no test of Enter and Shift+Enter in the box; focus is probably lost after a commit. A `model.try_write()` that returns `None` after a job (`views/changes.rs:291`, `:314`) leaves `acting` set, which now also keeps Remove and Forget disabled until restart.
- **B2b-2 (observations):** the test helper `pane_under_cleanup` mounts `SessionPane` with no open session, unlike `workspace.rs`; no test asks for the changes of the session already open on Changes; the new effect in `session_pane.rs` runs on every model write; the module doc line of `views/cleanup.rs` needs re-wrapping.
- **A3 dialog:** the new-session name suggestion now comes from the shared `workflow::task_in_progress` (gated on `.claude/gw.json`, follows `taskId`): for "T4 and T5 done. In progress: T9" it suggests `T9-` (was `T4-`).

## T9 cross-chunk review (minor, phase 1 of the pull request)

- **Index lock race:** `crates/gvade/src/views/changes.rs:63` starts a read on every epoch change, even with `status.busy` set (F5, window focus, mount, "Show anyway"), and the cleanup list's `git status` (`crates/gvade-core/src/session/cleanup.rs:189`) runs at any time. A stat-dirty read takes `.git/index.lock`, so an action's `git add`/`apply --cached`/`restore` or the `git commit` in the same moment fails with a raw lock error (a commit's shows as hook output). Nothing is lost; retrying works. Fix: `GIT_OPTIONAL_LOCKS=0` on the read-only calls in `GitCli::command`, or no read while `busy`.
- Observation: a `git commit` that succeeds followed by a failing `rev-parse HEAD` is shown as a failed commit (`Controls::commit`).
- Observation: a pre-commit hook that stages files commits what the person did not accept; Q-254 allows it, but the commit box does not say so.

## T9 close (from the Windows CI of PR #6)

- Flaky on Windows, from T7: `a_stale_lock_is_offered_and_unlocked_once` (`crates/gvade/tests/session_cleanup_view.rs:554`) failed once with the lock still there after the unlock (`locks(&one)` 1), run 48568999031; it passed in the run before with the same product code. Cause not looked into; a reused PID from `dead_pid()` is one guess. Fix: reproduce on Windows CI, then correct the test or the stale-lock check.

## Workflow (for the workflow repo)

- T8 E3 (tools): `merge-branch.sh` refuses when the hooks rewrite `docs/metrics/ledger.jsonl` between the ledger commit and the merge; E3 was merged by hand; again at the PR #4 Windows fix (an uncommitted ledger blocked the merge). Fix: let merge-branch commit or carry the ledger itself.

## T11 A2 (git jobs): minor findings and observations

- Cancel is SIGKILL on the whole group, so a cancelled merge can leave `.git/index.lock`; SIGTERM first would avoid it.
- A job leads a background process group: with a `core.sshCommand` without BatchMode and the ADE started from a terminal, ssh can stop on SIGTTIN and the job hangs until cancelled. Jobs also outlive an ADE that crashes.
- Windows: the job object and suspended start are only type-checked and the runner tests are `cfg(unix)`; a `cmd /c` test with a grandchild alive after `cancel` would cover them in CI.
- Unix: a cancel in the 1 s grace after the child is reaped could `kill(-pgid)` a reused group (`job.rs`).
- A panic in a line handler drops the pipe and git dies of SIGPIPE as an ordinary failure; `Jobs::start` does not say it replaces the caller's creation flags and process group.
- `strip_ansi` ignores the C1 CSI byte and an escape split by the 16 KiB cut; "Host key verification failed." is shown as a raw git error.
- `tests/git_job.rs` leaves a `sleep 8` behind.

## T11 A3a (fetch and bring in): observations of the review
- `bring_in_protected` runs `merge-main.py`, which calls the `git` on `PATH`, not `GitCli`'s program; they differ only with `GitCli::with_program(<path>)`.
- `bring_in_protected` still merges when HEAD is the protected branch itself: with only the ledger dirty, `merge-main.py` commits it locally on that branch, which can never be pushed (done-when 7).
- `fetch` with a URL or path in `branch.<b>.remote`, or a tracked ref outside the remote's refspec, leaves `@{u}` and ahead/behind stale with no error.
- An unborn branch with an upstream configured is reported as having no upstream.
- For A3c: both merges are jobs named "bring in" and nothing records HEAD before them; Undo merge needs HEAD before and after from the caller.

## T11 A3a fixes and Q-286: minor findings and observations of the review

- `workflow::protected_branch` accepts any non-empty string; the schema's `check-ref-format` pattern (leading `-`, spaces, `..`, `@{`, trailing `/` or `.`) is not checked.
- It reads the raw `gw.json`: a person's profile that overrides `protectedBranch` makes the ADE and `merge-main.py` disagree.
- The redirect to `merge-main.py` runs after the upstream lookup, so a branch tracking `origin/<protected>` never fetched is refused as gone or without upstream.
- A broken `gw.json` refuses bringing in for every branch (fails closed); done-when 6 does not say so.
- `merge-main.py` warns a non-protected branch tracking `origin/<protected>` to `--unset-upstream`, which the ADE shows although it is its way in: handle in B1/B2.
- For A3d: `bring_in_upstream` can start repo code (`merge-main.py`), not only hooks; it needs the trust gate.
- A local upstream on the protected branch (`branch.<b>.remote = .`) still merges with plain git.
- A person's `pull.twohead=ours` also sets `git merge`'s default strategy, so a confirmed bring in may drop what the upstream brings (read from git's behaviour, not tested).

## T11 A3b (push): minor findings and observations of the review

- `GIT_CONFIG_*` overrides of a push are inherited by `pre-push` and its check, so its tests may see other git settings than CI.
- The comparison with the protected branch ignores case for ASCII only.
- The protected branch is read from the `gw.json` of the working tree.
- A workflow repo is told by `gw.json` alone: without `push.sh` the job fails with exit 127.
- The redirect for an upstream that differs from the protected branch only in case has no test.
- For the workflow repo: `push.sh` and `pre-push` read the WIP subject without `--no-show-signature`.

## T11 A3d (trust gate): minor findings and limits

- Bring in protected: a push between the ADE's check of `origin/<protected>` and `merge-main.py`'s own fetch is merged unchecked.
- Switch: the ref can still move between `still_at` and `git switch` (a switch by sha would detach HEAD).
- `Scope::Workspace` also compares the agent files, so a switch that changes `AGENTS.md` or `CLAUDE.md` asks for trust again.
- The merge message passed with `-m` loses the `merge.log` summary.
- A trust proof does not expire between the check and the operation.
- macOS NFD/NFC path forms are not compared; with git < 2.38 bring in compares HEAD with the target (possible false refusals).

## T11 A4a (merge a session): minor findings of the review

- B2: `mergeable` does not run `refuse_changed_runs`, so Merge may show as available and then be refused (Q-289).
- `merge-branch.sh` usually leaves worktree and branch of a Claude session: the Stop hook leaves the worktree's `docs/metrics/ledger.jsonl` uncommitted and `git worktree remove` refuses; no test covers a dirty worktree.

## T11 A4b (workspace changes): minor findings of the review

- `changes.rs`: on Windows `core.hooksPath=/dev/null` resolves under `<drive>:\dev\null`; not writable by the repo, but not a null path.
- `changes.rs`: the untrusted read refreshes the index and takes `index.lock` (no `--no-optional-locks`), so it can get in the way of git in a terminal; not shown failing.
- B1/B2: pass `Trust::Untrusted` and `Checkout::Workspace` for an untrusted workspace, and re-read after the trust gate (`unchanged` re-reads trusted, so an untrusted `FileChange` can come back `Stale`).

## T11 A4c (ledger-only merge): minor findings of the review

- `session_merge.rs`: `commit_ledger` checks `jobs.running` once and registers no job, so a check or push can start while the commit's hooks run. B2 closes it (run it as a job of the workspace).
- `workflow.rs` `ledger_rules`: an absolute `metrics.ledger` is read as relative and committed; `merge-main.py` refuses it.
- `session_merge.rs`: a type-changed ledger is still committed (`Mark` has no type-change; `stage-ledger` never commits it). The deleted case and `--literal-pathspecs` are done (T42).
- `merge-main.py` `git log` without `--no-show-signature` (the Rust `head_refs` is done, T42).
- `tests/git_session_merge.rs`: the hook test runs `commit-msg` only, not the real `pre-commit`.

## T11 B1a (header git state): minor findings of the review

- `crates/gvade/tests/git_views.rs`: no test reads a trusted workspace (`TrustGate::Store`), so a scan that stopped filling the gate would silently read as untrusted. B1b adds it.
- `model.rs` `git_state`: `list_branches` runs on every scan and nothing reads it until B1b's branch menu, which also shows its error.
- `views/header.rs`: a status error is the whole `git_error` text at 30 % width, so the useful part may be cut off; a gone upstream hides ↑↓ without saying so.

## T11 B1b1 (header git actions): minor findings of the review

- `views/keyboard.rs`: the merge confirmation is not in the modal guard, so Esc also runs `CloseSessionPane` and Ctrl+Tab or close workspace act behind it; add `diverged.is_some()` to the guard.
- `tests/git_actions.rs`: no header test shows an auth failure (`gh auth login` text through an ssh `origin` with a failing `core.sshCommand`) nor the protected-branch refusal ("pull request") in a workflow repo.
- `tests/git_actions.rs`: the untrusted refusal is asserted with `why.contains("trust")`, which `TRUST_GATE_OFF` also passes; assert the gate's own refusal text.
- `tests/git_actions.rs`: the merge-in-progress test only presses disabled buttons; no model test asserts the "merge in progress" reason if `run_git(Fetch|BringIn|Push)` gets through.
- T11 B2a, `gvade-core` job runner: after Cancel, a git hook's `sleep 60` survived 60 s in the job strip test (UI showed "cancelled" in ~105 ms); the hook's pgid may be the test's own process group, so the group kill may not reach the hook's child. Not investigated; check `job.rs` kills the whole tree the job spawns, then raise the test's 4 s sleep guard.
- T11 B2a: "Undo merge" shows when BringIn, MergeDiverged or BringInProtected failed and `undoable_merge` is ok; the record does not say so. B2c's session merge must feed the same flag.

## T11 B1b2-B2b (block review): minor findings, not fixed

- `model.rs` create-and-switch reads `workspace_trust` twice; if the second read fails after `create_branch` the strip says all failed though the branch exists and a retry says "already exists". Reuse the first proof or say the branch was created.
- `views/header.rs`: `a11y_alt(BRANCH_MENU)` hides the current branch from screen readers; label it "Branches: <head>".
- `tests/job_strip.rs` `the_model_keeps_only_the_last_lines_of_a_long_output`: `#[cfg(not(unix))] return;` passes silently on Windows; use `cfg_attr(not(unix), ignore)`.
- Run check is not disabled during a merge in progress (the core refuses with `MergeInProgress`, shown only as a failed job).
- `views/job_strip.rs`: `seen` is per component, not per workspace.
- The header's Fetch, Bring in and Push buttons are not disabled while a job runs, unlike the menu items.
- The branch menu's name field keeps its text when the menu is reopened.

## T11 B2c-B2d (block review): minor findings, not fixed

- (a) `model.rs` `workspace_key` uses `root.display()` and `workspace_of` rebuilds with `PathBuf::from`: non-UTF-8 paths on Unix lose bytes (`begin_change` on a wrong path; `changes_status` shows untrusted).
- (b) `views/cleanup.rs` ~98: a comment says a record whose branch is gone has nothing to merge, but the Merge toggle shows for every row (the core refuses anyway).
- (c) `model.rs` ~2061: each session merge clones the whole `AppState` only so `settle_merged_session` can say "forgotten".
- (e) `merge_box`: Enter in the message field starts the merge; only Shift+Enter adds a body line; the record does not say Enter merges.
- (f) `merge_session` does not check `acting` for the session's own id: a Changes action in that session's worktree can overlap its merge.
- (g) The header and git buttons stay enabled while a Changes action runs (refused with the reason, not greyed).
- (h) POSSIBLE BUG for the trust code: with a relative `core.hooksPath=.git/test-hooks`, a workspace accept is refused with "trusted files changed: //worktree/.git/test-hooks (new)" even right after trusting; `sessions::git_trust` seems to label workspace-checkout paths `//worktree/...` that the recorded trust does not match.

## T11 retro decisions (2026-12-12)

- Task T42 (R2, sweep, id to confirm with `handoff.py next-id`): clear the four `session_merge.rs` minors (A4a, A4c, B2c) and the `another_check` exit-3 gap in `check.rs`.

## T11 block review of the merge box ledger commit (6c1de81, 079da24): minor findings, not fixed

- T11 `model.rs:1266`: `ledger_offer` is one global `Option<String>` without a doc comment; it is cleared only by a successful CommitLedger, a new MergeSession or `toggle_merge_box`. If the person commits the ledger from a terminal, the box keeps offering it and every press fails with `NoLedgerChange`; the offer also survives closing the workspace or forgetting the session. Clear it on `NoLedgerChange` and when the workspace or session goes away.
- T11 `tests/session_merge.rs` (`another_dirty_path_does_not_offer_the_ledger_commit`): waits for "Merge failed" without checking why; an unrelated refusal (trust, missing session, Busy) also passes. Assert the plain Dirty text first. Also: `the_ledger_commit_is_disabled_once_the_workspace_is_untrusted` does not tell the cases apart (the core refuses anyway), and the fit test does not check overlap with the Merge or trust buttons.
- T11 `model.rs:1067-1077`: `CommitLedger` runs the repo's commit hooks in the worker without attaching the output to a job, so the strip shows no output and Cancel does nothing; same gap in the branch actions. Hide Cancel for jobless actions or run the commit as a `GitJob`.
- T11 observations: `session_merge.rs:152` doc line ~140 columns; `pane_alone` now also opens the workspace (changes the older fit tests' setup); the merge-test timeout went from 10 s to 60 s with no timing logged (a real hang costs a minute per wait); `strings::commit_ledger_named` has no doc comment.

## T11 Windows runtime: tests gated to unix, run pending

CI of PR #7 (6e5cde2) ran the Windows tests for the first time and five of T11's failed there for `check.sh`; they are now `cfg(unix)` and **not tested on Windows** (the person or a Windows run checks them):

- `crates/gvade/tests/workflow_check.rs` (whole file): the workflow's `check.sh` cannot create its lock under `.git/gw` on Windows ("make its folder writable: chmod u+w"), so Run check and its job strip have no Windows evidence. Whether `check.sh` should work from Git Bash on Windows is a question for Galivelop-workflow.
- `workspace_changes.rs`, `show_anyway_in_an_untrusted_workspace_runs_none_of_its_filters`, failed on Windows (and once under load on Linux) because `press_starting` looked for its row once; it now waits up to 10 s. Not gated: if Windows still fails it, gate it then.

## T11 Q-291 review minors (2026-12-14)

- Session tab: `crates/gvade/src/views/changes.rs` passes `concludes_merge: false`, so with `MERGE_HEAD` in a session worktree and nothing accepted its Commit stays disabled while the core would commit (done-when 11 parity).
- Workspace view: with unmerged paths and nothing accepted it says "Nothing accepted" when the reason is the unresolved conflicts.
- `merging` in `crates/gvade-core/src/commit.rs` duplicates `git/merge.rs`; other modules inline the same `MERGE_HEAD` check: one `pub(crate)` helper.

## T10 chunk B (2026-12-14)

- T10 `gvade_core::terminal`, Windows, not run there (CI runs the core on Windows only for what `check` covers; the PATH lookup is injected in tests): the person checks on their Windows machine that pwsh installed by MSI and from the Store (app execution alias in `WindowsApps`, `is_file()` may not see it), Windows PowerShell alone and `%COMSPEC%` alone each start a terminal.
- T10 `Place` (`terminal.rs`) hashes the path as given: build it only from `Workspace.root` or `SessionRecord.worktree`, or two spellings of one folder get two terminals.
- T10 Windows with no `pwsh`, no `powershell` and empty or unset `COMSPEC` returns `TerminalError::NoShell` (not decided in Q-294; no `cmd.exe` fallback).

## T10 chunk A2 (2026-12-14): minor findings of the review, not fixed

- T10 palette test (`theme.rs`) only goes through `map_ansi_color_with`: chunk C1 adds a headless test that mounts `Terminal` with `.palette(...)` and checks the painted colour of a cell and the cursor (`element.rs`, `rendering.rs` wiring); the `cursor_text` assertion only reads back our own conversion.
- T10 record sizes mix units (1.39 MB is 10^6 bytes; the 30.6 MB of ADR 0006 looks like MiB), and the "with terminal" build used uncommitted code: done-when 16 measures again with the real panel.

## T10 chunk C1a (2026-12-14): review findings not fixed

- T10 `Model::set_terminal_height` writes the state file on the UI thread when a drag ends, like the other 15 `self.save()` calls of `model.rs`; REVIEW.md forbids blocking I/O under `model.write()`: T44 moves every state write off the UI thread.
- T10 Ctrl+\` matches `Key::Character` only, without Shift: on a layout where \` is a dead key (Spanish) or needs Shift (German) it may never fire; chunk C2 (keys) and the person's keyboard check it.
- T10 the Terminal button of the job strip also shows with no active workspace; chunk C1b handles a panel with no place.
- T10 the job strip button and the panel title share the accessible name "Terminal" (`tests/terminal_panel.rs` looks the button up by it); C1b names the title after the place.

## T10 chunk C1b (2026-12-14): review observations not fixed

- T10 `views/terminal_panel.rs` takes `OSCURO.terminal` directly, so the terminal follows the theme only while the app is dark-only; read the theme from the model when a light theme lands.
- T10 the title test of `tests/terminal_panel.rs` runs the person's `$SHELL` with a POSIX command (`printf`, `sleep`): it fails under a non-POSIX shell.

## T10 chunk C2 (2026-12-15): review observations not fixed

- T10 `terminal_panel.rs`: a shell that failed to start shows only the notice bar, with no focusable node, so Enter cannot restart it (only the button); done-when 12 says "same Restart".
- T10 `tests/terminal_panel.rs` (~516-526): the Escape check only asserts the panel is still there; with no session pane open it passes even if Escape reaches the ADE. Open a session pane or assert the model state.
- T10 `held` (Ctrl state) only changes on key events: released while the window has no focus (Alt+Tab), the next plain click on a link opens it.
- T10 `on_pointer_down` starts a selection for the right and middle buttons too.
- T10 `Live` asks `handle.write(&[])` whether the shell ended when it mounts: it also drops the selection and snaps the view to the bottom, once per mount (the vendored `write_raw` is private). Replace it with a pub "is closed" accessor if upstream (F) or the patch gets one.
- T10 not verified headless: the release of a drag outside the terminal (`on_global_pointer_up`), the wheel in mouse mode and alt screen, AltGr on Windows. The person checks them with the "Pending outside the tests".
- T10 `gvade --test workflow_check` is flaky under load: its 10 s waits (`Window::wait`) time out when the machine runs many cargo jobs at once (load average 21: 3-4 of 8 failed in `merge-branch` and `pre-push`); with `--test-threads=1` all 8 pass. Raise the wait or serialise those tests.

## T10 chunk D (2026-12-15): review observations not fixed

- T10 `PtyBackend` `Drop` calls `kill()` on a pid the reader thread may already have reaped: a pid-reuse window of milliseconds. Idea: a shared `AtomicBool` "reaped" that makes `process_id()` return `None` and the drop skip the kill.
- T10 no test runs the real `PtyBackend` `process_id`, `Drop` or the `setsid` of the shell: the tests use a stub backend and plain `sh`. Add a unix smoke test.

## T10 review of `0398081` (2026-12-16): minors not fixed

- T10 a forced removal that fails after the terminal was ended (a worktree git cannot read, the branch that cannot be kept) leaves the session without its terminal; Restart brings it back.
- T10 `terminal.rs`: with the shared grace, a pid reused within 1.5 s could match `pid == shell` in a later look (only plausible).
- T10 macOS has no `/proc`: only the shell's own group is ended, so a job in its own group that ignores the hang-up survives.
- T10 on exit the wait for the terminals runs on the UI thread (up to 1.5 s + 2 s) and walks `/proc` once per terminal.
- T10 the result of `terminal::end` is ignored: the removal goes ahead even when something of the terminal is still alive.
- T10 on Windows `kill_group` waits for `taskkill` with no limit, and `terminal::end` waits for the shell only: a slow child could hold the folder for a moment.
- Workflow: `worktreeLinks` shares `target` between the main checkout and the `pre-push` worktree; a build during a push mixes the test binaries (2026-12-16, a false red of `bfc12da`). For T10's retro.
- T12 A4: `ci.rs` reads at most 100 check runs per commit (`per_page=100`, no pagination); a commit with more is cut off. B1 builds the `CiScript` and passes the last pushed sha (None when unpushed).
- T12 A: the `github_*` tests use only the fake `gh`; add an env-gated or `#[ignore]` smoke test against the real `gh` (`pr list --state closed --json`, `auth status --json hosts`).
- T12 A: `refuse_token` also scans the pull request's title and body, so a body starting with `--show-token` refuses with an odd message.
- T12 A: on Windows `find_in` accepts `gh.cmd`; batch-file argument escaping may reject a multi-line `--body`.
- T12 A: `repo_from_origin` runs `git` with no time limit and no `CREATE_NO_WINDOW`.
- T12 B1: the 30 s poll of a pending CI reads `is_app_focused` on the 250 ms tick; the header's CI mark and list, the refresh and Cancel buttons have no freya-testing view test (the model code is tested in `tests/github_read.rs`).
- T12 B1: `last_pushed_sha` runs plain `git rev-parse` of the upstream (no `GitCli`, no time limit); a read for a branch whose upstream was force-moved shows the CI of the new tip only after the next read.
- T12 B1: the list of open pull requests is read with every refresh although nothing shows it until B3; "Closed" is not read.
- T12 B1: the CI list opens any `http(s)` check link (an external CI's too), not only `https://github.com/`.
- T12 B2: the GitHub dialog and the header chip have no freya-testing view test (the model code is tested against a fake `gh` in `tests/github_login.rs`); the dialog's Copy and Open browser go through `Clipboard` and `Platform::open_url` unchecked.
- T12 B2: the dialog has no per-workspace state: it stays open over a switch of workspace and shows the active one's GitHub state; a login's `gh` is not found again if `gh` is installed while the dialog is open (press Refresh).
- T12 B2: `Phase::Failed` after the 10 minutes says "the 10 minutes ran out" (the limit is core's `LOGIN_LIMIT`, not read from it); strings are English only.
- T12 B review: `Key` lacks `trusted`/`workflow`, so an answer read before a trust change is still taken (the next read fixes it).
- T12 B review: `github_dialog` and `login_tickets` live in `model.rs`; move them into `GithubModel` (done-when: new state in its own file).
- T12 B review: `Job::is_github` is used only by `tests/model.rs` (to drop GitHub jobs); keep or replace it with a test helper.
- T12 B review: `a_cancelled_read_changes_nothing` cancels before the job runs; no test cancels a `gh` that is running.
- T12 B review: after a failed read the header keeps the last CI mark (e.g. passing) and only the CI list shows the failure reason; the mark itself does not say "stale".
- T12 B review: removal asks `gh` twice (`merged_pull_number` pre-check, then `remove_with_pulls`); a passing failure of the second after the terminal ended falls back to plain remove = Refused NotMerged. Check git's merged state first and pass the decision in (`model.rs` removal).
- T12 B review: the cleanup and removal `gh` calls (`github_pulls.rs` `merged_pull_number`, `model.rs` removal) use `Cancel::new()`, not cancelled at exit; 30 s x rows can stall. Use the app's exit cancel.
- T12 B review: `github_create.rs` `git()` builds its own `Command::new("git")` without `GIT_NO_LAZY_FETCH`, `GIT_ALLOW_PROTOCOL=""`, inherited `GIT_DIR` cleared, `CREATE_NO_WINDOW` or a time limit, and `read_prefill` runs it in untrusted checkouts. Go through `GitCli`.
- T12 B review: the form's fields and draft toggle stay editable while a guard's question is shown, and `remember_base` stores the edited base. Disable them; remember the pending request's base.
- T12 B review: `finish_prefill` for another branch leaves the prefill `NotRead` and the form on "Reading the branch…"; read again for the current branch.
- T12 B review: `gvade-core` `github/create.rs` `refuse` does not refuse an empty base: `--base ""` uses the default branch and is not remembered.
- T14 A review: `session/store.rs` `read_header` and `load` read lines with no length cap (`read_until`/`split`); a foreign `.jsonl` with no newline is read whole. Read the header through `take(64 KiB)` and cap the line length. Same for `spend.rs` `from_file`.
- T14 A review: `SessionWriter` does `flush()` only (no `sync_data`) and reopens the file and runs `create_dir_all` on every event; a power cut can lose the last events. Keep the handle open and `sync_data` at turn end.
- T14 A review: `spend.rs` sums with `saturating_add`, so a `u64::MAX` row gives a plausible total with no signal; `list` and `load` do not compare the header's `session`/`repo` with the file name.
- T14 A review: the fixes of the review have no `red-without-fix.sh` run; confirm each new test fails without its fix.
- T14 B6: `LiveSession::record_problem()` (write error or unavailable store) is not shown anywhere in the UI; the History tab only appears for a session with a worktree.
- T14 B review: `ReadOnlyView` renders every row of a stored session with no cap on the rows (a very long session builds them all).
- T14 B review: `Recorder.tools` is never pruned after a trim, and `send_new` walks up to 2000 entries on every record.
- T14 B review: the History tab has no MergeBox for an ended session.
- T16 review: the no-telemetry deny list misses `curl-sys`, `hyper-util`/`hyper-rustls` without `hyper`, `surf`, `minreq`, `awc`; `segment*` also matches unrelated crates.
- T48 review, minor (`crates/gvade/src/strings.rs`, `agent_not_started`, `first_prompt_not_sent`, `prompt_not_sent`, `turn_not_cancelled`): core's `AgentError` sentence is English inside the Spanish one. Fix: map the variants in `strings.rs`, keeping core's text only for `Protocol` and `Rejected`.

## T20 (minor, from the review, 2026-12-21)

- T20: `providers.rs` states outside behaviour with no date or source (llama-server answering 503 while loading; Windows taking about 2 s to refuse a loopback connect).
- T20: no smoke test against a real server. The person checks the view against a real Ollama and a real `llama-server`; neither is installed on this machine. Unverified there: `/api/ps` and `/props` shapes, `llama-server` with `--api-key` (would show HTTP 401) and in router mode.
- T20: `Unreadable::Io` shows std's English text in the Spanish interface (`strings.rs`).
- T20: GiB figures use a decimal point in Spanish (`strings.rs`).
- T20: the keyboard modal guard (`views/keyboard.rs`) does not count the providers dialog: Esc also closes the session pane, other shortcuts act behind it, and it stacks with the GitHub dialog. The GPU view (T18) can stack with it too and one Esc closes both.
- T20: the providers dialog does not scroll; many loaded models run off the screen.

## T18 (minor, from the review, 2026-12-21)

- T18: `gpu.rs` runs `group.kill` after the leader was reaped on every clean probe (pid reuse; same class as the `job.rs` entry).
- T18: `gpu.rs`: a `grun` whose shebang interpreter is missing is shown as not installed.
- T18: the unreadable and not-installed states do not say "do not assume the GPU is free", and Ollama `reachable: false` is not shown.

## T19 and T50 (minor, from the review, 2026-12-22)

- T19: no test over the real app for the dialog's mount (`crates/gvade/src/lib.rs`), its keyboard guard (`views/keyboard.rs`) and Escape.
- T19: `traces.rs` `O_NOFOLLOW` covers only the last component: a task or checkout folder swapped for a link between the list and the read is followed.
- T19: a check shows the first 20 lines of its output, though a failure is usually explained at the end; ANSI codes are shown raw.
- T19: worktrees `Foo` and `foo` on a case-insensitive disk list the same tasks twice.
- T19: a task row's accessible name does not say how the task ended.
- T19: galivelop-developer's aider path (`gdev/task.py`) writes a null `exit_code` without a reason for a check that could not start; it is shown as timed out.
- T50: no test that the default probe is `gvrun` then `grun`, nor of a hanging `gvrun` with `grun` there (`crates/gvade-core/tests/gpu.rs`).
- T50: `gpu.rs`: a PATH folder that cannot be searched gives EACCES with no `gvrun` installed, so `grun` is never tried.
- T50: `gpu.rs`: a `gvrun` whose shebang interpreter is missing gives ENOENT and falls back to `grun` without saying so. A PATH lookup of our own fixes this and the entry above.
- T50: when the fallback `grun` fails, the message does not say which program it was.

## T44 (minor, from the reviews of chunks 1 and 2, 2026-12-22)

- T44: `agent/process.rs`: the send queue has no size limit.
- T44: `agent/process.rs`: `close()` takes up to about 8 s when a process out of reach holds stdin (T51).
- T44: `agent/process.rs`: a process that exited by itself is reaped before the late `kill_group`, so an empty group's id could name another group; closing the gap needs `waitid` with `WNOWAIT`.
- T44: on Windows a writer thread stuck on a process left behind stays until that process exits; not tried on a machine.
- T44: `git_check.rs:153`: `another_check_holding_the_lock_is_named_and_keeps_the_last_report` failed once under load (60 s waiting for "started") and passed when run again.
- T44: `waiting_since` only sees lines not yet written: a line that fits in the pipe's buffer (normally 64 KiB on Linux) counts as written even if the agent never reads it, so the 10 s notice of Q-342 does not fire for ordinary short prompts. Accepted limit (Q-348).
- T44: `agent_transport.rs`: `a_write_to_a_child_that_leaves_is_told_in_its_end` depends on the child leaving mid-write; a flag file, as in `a_failed_write_ends_the_process_and_refuses_later_lines`, would make it sure.
- T44 (for chunk 4): `model.rs`, `send_prompt`, `cancel_turn` and the first prompt: a write failure can be told twice, once in the call's error and again when the end arrives; it is dropped only on `AgentError::Ended` with the end already read. Mark it as told when the error already carries it (a flag or a typed error, not matching text), with a test of a non-`Ended` error followed by `Ended { write_failed }`.
- T44 (for chunk 6): `model.rs`, `request_exit` calls `pump_events()` without `sync_prompt_notices()`: if the only live session ends in that call and the exit is cancelled, its "not reading" notice stays and its write failure is not told.
- T44: `views/workspace.rs` and `views/welcome.rs` dismiss a notice by position, and notices now go away by themselves: a click just then can dismiss the next one. Dismiss by id.
- T44: `prompt_notices.rs` has no test of `end_all`; `write_failed` and `agent_not_reading` are not in the `samples()` of `strings_spanish.rs`.
- T44: `changes_actions` timed out 6 of its 18 tests (10 s waits) at load ~70 and passed alone with two threads.
- Workflow: the worker call cap (`tools/worker-call-cap.py`) counts a resumed subagent's calls across both of its tasks.
- T44 the send queue (`crates/gvade-core/src/agent/process.rs`) has not been built or run on Windows: `windows.yml` runs only on pull requests. Read it on the PR to `version/0.2.0`.
