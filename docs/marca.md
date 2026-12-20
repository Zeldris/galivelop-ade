# Galivelop ADE brand

The family's canonical brand is `../Portal-Galivelop/docs/marca.md`: **what is not here is taken from the Portal**.
This sheet adds only what the ADE changes or the Portal leaves open. Decisions: Q-38 to Q-45 in `docs/questions.md`;
research and sources: `docs/research/brand.md`. Each row says whether it is inherited from the Portal or the ADE's
own.

## Name and monogram

| Item | Value |
|---|---|
| Product name | Galivelop ADE |
| Short name | GVADE |
| Command and package | `gvade`; own skills and commands use the `gvade-` prefix |
| Repository | `galivelop-ade` |
| Monogram | **GVA**, same stroke weight as the family (12/128). Drawn by `galivelop-image-generator`; until then, a plain square in the accent with the Portal's 45° chamfer at the top right, no text |

## Accent

Petrol, OKLCH hue 211: the widest free gap in the family, between galivelop-developer's teal (hue 189) and the
Portal's celeste (hue 233). Tones computed with the Portal's OKLCH rule (lightness in 0.005 steps until 4.5:1).

| Tone | Hex | Use | Contrast |
|---|---|---|---|
| Vivo | `#0097ac` | bars, dots, the active marker, selection outline | ink `#13212b` on it 4.70:1 |
| Claro (text on dark) | `#0097ac` | accent text in the dark theme | 5.20:1 on `--fondo`, 4.81:1 on `--superficie`, 4.54:1 on `--superficie-2` |
| Hondo (text on light) | `#008094` | accent text in the light theme; large blocks with white text | 4.53:1 on `--fondo`, 4.65:1 on `--superficie`; white on it 4.65:1 |

- The accent marks titles, the active item and the selection. **It carries no meaning** (as in Terminal): states
  have their own colours.
- In the light theme, accent text never sits on `--superficie-2` (4.27:1); use the ink there.
- To check on screen in the 0.0 spike, next to galivelop-developer's teal and the Portal's celeste.

## Themes

**Dark by default, light kept and cared for** (Q-38). This departs on purpose from the Portal's rule 1 (light by
default), as Terminal does for its terminal surface: the ADE is a tool used for hours next to terminals and editors.
The ADE follows the system theme when it says one; otherwise dark. Both themes use the Portal's token names and
neutrals as they are (`--fondo`, `--superficie`, `--superficie-2`, `--filete`, `--borde-campo`, `--tinta`,
`--tinta-2`, `--texto-3`): inherited.

## States

Always icon plus text, never colour alone (Portal rule; Q-44). The icon is drawn in the state's colour; contrasts are
for the icon and its label on `--fondo` / `--superficie` / `--superficie-2`.

| State | Icon | Light | Dark | Origin |
|---|---|---|---|---|
| Idle | dotted circle | `--texto-3` `#5a6d7a` (5.24 / 5.38 / 4.94) | `#7d919e` (5.54 / 5.13 / 4.84) | inherited |
| Working | filled circle | `--celeste-hondo` `#0072a8` (5.15 / 5.29 / 4.86) | `--celeste` `#1aa6df` (6.53 / 6.04 / 5.70) | inherited colour, Terminal's use |
| Awaiting approval | triangle | amber `#8a5a00` (5.77 / 5.93 / 5.44) | amber `#e0a526` (8.27 / 7.65 / 7.22) | Terminal's exception |
| Failed | cross | `--peligro` `#a3135f` (7.26 / 7.46 / 6.85) | `#f27ab0` (7.07 / 6.54 / 6.17) | inherited |
| Done | check | `--ok-texto` `#3f5a4b` (7.37 / 7.57 / 6.95) | `#8fb09e` (7.66 / 7.09 / 6.69) | inherited |
| Cancelled | dash | `--texto-3` | `--texto-3` | inherited |

The same set serves sessions, checks, CI runs and services.

## No red (Q-40)

There is no red in the ADE. Danger, failure, removed lines and ANSI red show as the family's magenta (`--peligro`),
always with a glyph: `-` and `+` on diff lines, the cross on failures. Added lines use the done green.

The terminal pane's 16 ANSI colours, cursor and selection are the GVTerm ones (`../galivelop-terminal/docs/marca.md`,
"Paleta"), so a program looks the same in GVTerm and in the ADE. Both should read them from one shared data file;
until it exists, the ADE copies the table and a check compares it with GVTerm's.

Syntax colours for code are built from the family's colours only (accent, celeste, alga, amber, magenta and the
neutrals); none of them alone carries meaning.

## Motion (Q-41)

No spinners and no blinking, cursor included. A running state is the fixed filled circle plus the elapsed time as text
("1 min 20 s"). Streamed text appears as it arrives, without animation. The Portal's 200 ms colour change on hover
stays; with reduced motion, nothing moves.

## Typography (Q-42)

| Role | Font | Origin |
|---|---|---|
| Code, terminal, data, labels, panel UI | JetBrains Mono 400/500 | inherited (data role) |
| Agent prose and Markdown previews | Literata 400/600 | inherited (running text role) |
| Large headings only (welcome, about, empty states) | Big Shoulders Display 700/800 | inherited |

The panel UI uses a compact scale on the Portal's `--letra-*` steps instead of the web's 17 px body. The code and
terminal size can be changed by the person. Ligatures off by default.

## Layout and shapes (Q-43)

- **Grid:** the visible 24 px grid appears only in empty states, the welcome screen and "about". Inside working panes
  the grid is for alignment, not drawn.
- **Corners:** chamfer (Portal: 10 px small, 14 px cards) on buttons and cards only. Panes, lists, tabs, inputs,
  tooltips and the terminal have square corners.
- **Shadow:** the Portal's single shadow (`--sombra`) covers every floating layer: menus, the command palette and
  dialogs. Nothing else has depth.
- **Window:** each view is designed at 1280x800 (the Steam Deck screen) and works down to a 960x600 window (1366x768
  laptops, a window snapped to half of a 1920 screen) and up to 4K, in logical pixels with the system scale (Q-100);
  keyboard, mouse and touch; touch targets 44 px where the pointer is coarse.

## Voice

Inherited from the Portal and Terminal: informal "tú" in Spanish, short plain sentences, glossary terms, numbers always
with their unit ("12 k tokens", "3 min", "45 %"), no exclamation marks, no emoji, nothing promised that does not
exist. Interface in Spanish and English from the first version, following the system language (Q-27).

## What is forbidden

The Portal's list (glows, blur, background gradients, diffuse shadows, rounded corners, colours outside the tokens),
plus:

- red, and any colour outside this sheet;
- a state shown by colour without its icon and text;
- giving the accent a meaning;
- spinners, blinking, a blinking cursor;
- emoji and exclamation marks in the interface;
- third-party marks (agent or provider logos) larger than the text they label.

## Where it applies

The app shell, the terminal pane, code and diff views, the installer, the "about" screen, the README and any web page
of the ADE. The tokens live in the format-neutral [`design/tokens.json`](../design/tokens.json) (the Portal's
`front/tokens.json` shape, an origin on every token); `python3 tools/tokens.py generate` writes
`crates/gvade-core/src/tokens.rs` from it (`generated-check.py` fails when it is stale) and `python3 tools/tokens.py
compare` checks the inherited values against the Portal and GVTerm. `crates/gvade/tests/brand.rs` rejects colours
outside the tokens, blur, gradients, rounded corners and shadows not built from `sombra`, and
`crates/gvade-core/src/contrast.rs` checks the contrast pairs of this sheet.
