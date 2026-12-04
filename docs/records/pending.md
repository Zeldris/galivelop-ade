# Pending

What is still open; the log only points here. Add and remove items in this file.

## Pending

- T1 Windows figures: the person runs the `measure` script of `spike/t1-footprint` on another machine with Windows (Q-48); not blocking T2, the MVP is Linux.
- T16: pin the release runner to `ubuntu-24.04` (not `ubuntu-latest`) so host binaries keep glibc at or below SteamOS's 2.43 (ADR 0006).
- T16: `#![windows_subsystem = "windows"]` in `crates/gvade/src/main.rs` for release builds, else Windows opens a console behind the app.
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
- T4 chunk B review, minor (`crates/gvade-core/src/state.rs:182`, `presence_of`): with `repo/.git` unreadable (`chmod 000`) git says "not a git repository" or answers for a parent, so the repo is Missing and removal is offered; before Missing, return Unverified when `path/.git` exists but cannot be read, with a real-git test.
- T4 chunk B review, minor (`crates/gvade-core/src/state.rs:352`, `set_aside`): checks the name is free, then `rename` overwrites on a possibly stale `find()`; two instances can lose the original. Claim the name without clobbering (hard link + remove, or a `create_new` placeholder) or lock; a vanished source is Nothing.
- T4 chunk B review, minor (`crates/gvade-core/src/state.rs:383`, save): a `.tmp` left by a crash is named `pid.0`; a later run with the same pid fails its first save on `create_new` with AlreadyExists. Retry with the next counter on AlreadyExists.
- T4 chunk B review, minor (`crates/gvade-core/src/state.rs:519`, `decode`): does not truncate `recent` to `RECENT_LIMIT` nor dedup `recent`/`open_workspaces` (a hand-edited file keeps 30 entries; a duplicate open path survives one close). Dedup and truncate in `decode`, with a test.
- T4 chunk B review, minor (`crates/gvade-core/tests/state.rs:237` and `:284` first half, `crates/gvade-core/tests/repos.rs:158`): the failure tests check only the variant (a report exists, Write, Folder), not the reason; assert the reason or the `io::ErrorKind` (AGENTS.md "Checking").
- T4 chunk C review, minor (`crates/gvade-core/src/content.rs:108`, `read`): the path is resolved three times, so a concurrent writer can swap the file for an outside symlink or a FIFO (hang). Open once with `O_NONBLOCK|O_NOFOLLOW`, check `is_file()` and containment on the handle; on Windows check the final path or record the race.
- T4 chunk C review, minor (`crates/gvade-core/src/tree.rs:43`, `entries`): any stat error keeps the path as a file, also `InvalidFilename`; one deeply nested index entry (`a/` x 5000, 50 MB) grows memory with depth squared. Leave those out and cap the component count, with a test.
- T4 chunk C review, minor (`crates/gvade-core/src/tree.rs:33`, `entries`): a tracked folder replaced by an outside symlink shows as a folder with the indexed names found there. Drop paths with a symlink ancestor (cached per folder), with a real-git Unix test.
- T4 chunk C review, observation (not run on Windows): a repo symlink to a UNC path would be followed by `canonicalize` (`content.rs:96`) or `entries()` before refusal, contacting the host; reject non-normal components and check `read_link` targets first.
- T4 chunk D review, minor (`crates/gvade-core/src/state.rs:247`, `restore`): a stored root later replaced by a symlink (repo moved, link left) restores with `Workspace.root` = target while the state keeps the link path, so reopening adds a second entry and a listing of the target repeats it under Recent. Re-key the state to the resolved root, with a Unix test.
- T4 chunk D review, observation (`crates/gvade-core/src/welcome.rs:51`): a symlink beside its target in one repos folder gives two rows in one section, counted as one by `single_match`.
- T4 chunk E review, minor (`crates/gvade/src/model.rs`, `apply` of a tree scan): a re-read of the open file after the scan was queued does not change the ticket, so an older scan can put back content from before an outside edit. Add a read counter to the open file and drop the scan's file after a newer read; same shape for a repos folder removed and re-added in one welcome round (per-folder sequence).
- T4 chunk E review, minor (`crates/gvade/src/model.rs`, `save`): the whole state is written without looking at the disk, so two running instances overwrite each other's recent list with no notice. Merge or notify when the file holds a valid state that differs from the last saved one, or enforce a single instance.
