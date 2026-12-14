# Patch over freya-terminal 0.5.4

The crate as published on crates.io (Freya commit `013042149f618c1656c1a0f2bf7484a49890e024`, `crates/freya-terminal`),
plus `LICENSE` (Freya's `LICENSE.md` at that commit; the published crate ships none) and this file.

## What changes

- `src/colors.rs`: new `Palette { ansi, cursor, cursor_text }` and `map_ansi_color_with(.., Option<&Palette>)`;
  `map_ansi_color` calls it with `None`. `AnsiColor` and `NamedColor` of `rio-vt` are re-exported.
- `src/element.rs`: `Terminal::palette(Palette)`.
- `src/lib.rs`: the prelude (all that `freya::terminal` re-exports) has `Palette`, `map_ansi_color_with`, `AnsiColor`
  and `NamedColor`.
- `src/rendering.rs`: cells, cursor and cursor text use the palette when set.

Without the setter the crate behaves as published. 256-colour indices 0-15 use the same palette. Upstream formatting
is kept: do not reformat.

The palette has no bold or dim colour variants: the published crate applies neither (`src/cell.rs` reads only the
inverse style flag).

## Why

0.5.4 hardcodes the 16 ANSI colours and draws the cursor in the foreground colour, and the ADE needs the brand
terminal palette (T10, Q-292).

## Upstream

Issue: not filed yet.

## When to drop it

When a Freya release has the setter: delete this folder, the `[patch.crates-io]` entry and `exclude = ["vendor"]` in
the root `Cargo.toml`.

`Cargo.toml.orig` of the published package is left out (the pre-push hook rejects `*.orig` files).
