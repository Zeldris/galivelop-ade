# Pending

What is still open; the log only points here. Add and remove items in this file.

## Pending

- Public docs review, minor: `CHANGELOG.md` has a `0.0.0 (untagged)` heading with no link target; add one when `v0.0.0` or `v0.1.0` is tagged.
- Public docs review, minor: `CHANGELOG.md` lists T8 as added while `docs/roadmap.md` on `version/0.1.0` still shows it `pending`; fix the roadmap row there.
- Public docs review, minor: `CONTRIBUTING.md` branch flow does not mention the docs-only exception that goes straight to `main`; decide whether to name it.
- Public docs review, minor: the log's `Phase / task` row on `main` still describes the 0.0 release; refresh it at the next `main` log edit.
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
- T3 review, observation: `main.rs` repeats `ventana-minima` and `letra-150` as literals (`with_size(1280., 800.)`, `font_size(24.)`); the minimum window belongs in `with_min_size` from the tokens (T4).
- T34 · T3 review, minor (`tools/tokens.py`): no tests; nothing covers `validate`'s messages or the `compare` parsers (`css_color`, `css_shadow`, `css_blocks`). One test per error message checking its text, plus small CSS and Python samples.
- T3 review, minor (`crates/gvade-core/src/contrast.rs`): `peligro`, `ok-texto` and `alga` are not in `texts()`; they equal state colours today, but a change to them alone goes unchecked.
- T34 · T3 review, minor (`tools/tokens.py` `compare`): `css_blocks` keeps a variable's first definition (CSS uses the last), takes descendant selectors such as `:root[data-tema='oscuro'] [style*=…]` as theme blocks, and `norm` does not lowercase the shadow colour.
