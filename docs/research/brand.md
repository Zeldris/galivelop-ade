# Galivelop brand: shared rules and a base for galivelop-ade

Research note (read-only sources). Spanish quotes are kept where exact wording matters. Paths are relative to the
`Desarrollos/` folder that holds the sibling repos.

Sources read:

- **Portal** `../Portal-Galivelop/docs/marca.md` ("Marca Galivelop: hoja de estilos"), 544 lines, read whole in two passes.
- **Terminal** `../galivelop-terminal/docs/marca.md` ("Marca de Galivelop Terminal"), 132 lines.
- **IG interface** `../galivelop-image-generator/docs/interfaz/marca.md`, 561 lines.
- Checked against `../Portal-Galivelop/front/tokens.json`, `../Portal-Galivelop/public/marca/gv-logo.svg`,
  `../galivelop-image-generator/docs/marcas/README.md`, and the IG sheet `../galivelop-image-generator/docs/marcas/galivelop-image-generator/hoja.md`.

## 0. Important finding: the third file is not a brand sheet

`../galivelop-image-generator/docs/interfaz/marca.md` is titled "Interfaz de Galivelop IG para el proceso de marca:
diseno (borrador, sin decidir)". It designs a **UI for running the brand process** inside the image generator (brand
piece mode, batches, scores, discards, tray, crop). It states no palette, no logo and no voice of its own. Its only brand
content is: status text besides colour, 3 px focus (`--focus-w`), 44 px touch target (`--tap`), `aria-live="polite"`,
chips ok/warning/fail, dark/light tokens named in English (`--bg`, `--surface`, `--text`, `--accent`, `--focus`), a
1280x800 layout check, and gamepad (Steam Deck) operation (section 2 "Convenciones comunes", section 6 "Riesgos").

The actual IG brand sheet is `docs/marcas/galivelop-image-generator/hoja.md` (sections "Acento: los dos tonos,
calculados", "Interfaz: tokens y reglas", "Herencia del Portal: las seis comprobaciones"). It is the one used below as
the third data point for the product-sheet pattern. Each product also has a `hoja.md` and `biblia.md` under
`../galivelop-image-generator/docs/marcas/<product>/` (portal, workflow, developer, evaluator, voice-generator, tarkor,
toveriai), template in `.../docs/marcas/plantilla-hoja-de-estilo.md`.

Other brand/token files found: `../galivelop-evaluator/front/tokens.json` (uses `light-dark()`, "v1 = GVIG = Portal"),
`../Portal-Galivelop/tools/marca/`, `../Portal-Galivelop/tools/generar-marca.mjs`. Nothing relevant in the other repos
(the `gw-opt-tokens` hits are a workflow skill, not brand).

## 1. Shared rules

Terminal says it plainly: "La marca canonica de la familia es `Portal-Galivelop/docs/marca.md` ... Lo que no este aqui se
toma del Portal" (Terminal, intro). The IG sheet does the same with a "Portal -> aqui" token mapping.

### 1.1 Name usage

- Family name **Galivelop**; product = "Galivelop <Thing>" with a short name (**GVTerm**, command `/gvterm`, package name;
  Terminal "Nombre y monograma"). IG is "Galivelop IG" / **GVIG** (Portal "Recursos de imagen para el generador (Galivelop IG)"; IG interface sections).
- Repos are named `galivelop-<thing>`; Portal pages call them "los `galivelop-*`" (Portal "Alcance").
- Monogram = **GV** for the family, **GVT** for Terminal: same stroke weight (12/128). Terminal currently has no GVT
  mark: "cuadrado indigo vivo con la esquina cortada del Portal, sin texto, hasta que llegue el GVT (Q-66)".

### 1.2 Logo

- Logo = flat colour square, one corner cut at 45 degrees (top right), single-ink glyph, no gradient, no shadow, no rounding
  (IG hoja section 4 "Logo": "cuadrado de color plano en el acento hondo, chaflan de 28/128 arriba a la derecha que pone
  el SVG y no el modelo, dibujo de trazo 12/128 en una sola tinta").
- Images and logos are produced by `galivelop-image-generator`, not by product repos (Terminal "Nombre y monograma").
- Asset: `../Portal-Galivelop/public/marca/gv-logo.svg` (viewBox 128). **Discrepancy:** the file still has a
  `linearGradient` (`#2BB3EA` to `#0083C1`) and `rx="30"` rounded corners, which contradicts the rules above. Portal's
  "Recursos" table lists the "vectorizar" step (resource 1) as the way the new logo lands. Treat the SVG as the old logo until replaced.

### 1.3 Colour (exact values)

Portal "Tokens" table (confirmed by `front/tokens.json`), light / dark:

| Token | Light | Dark | Use |
|---|---|---|---|
| `--papel` (`--fondo`) | `#fbfcfd` | `#0d171e` | page background |
| `--fondo-alterno` | `#f1f6f9` | `#111f29` | alternate bands |
| `--superficie` | `#ffffff` | `#111f29` | cards, panels |
| `--superficie-2` | `#f1f6f9` | `#16242e` | nested surface |
| `--filete` (`--borde`) | `#b9cbd6` | `#2b3d49` | borders, lines; never text |
| `--borde-campo` | `#6f8696` | `#6b8798` | form control border, 3.7:1 / 4.8:1 (WCAG 1.4.11) |
| `--reticula` | `#eef3f6` | `#121e27` | 24 px grid |
| `--tinta` (`--texto`) | `#13212b` | `#e6eef3` | text ("gris granito con sesgo azul") |
| `--tinta-2` | `#4a5c69` | `#9fb2bf` | secondary text |
| `--texto-3` | `#5a6d7a` | `#7d919e` | tertiary text, 5.24:1 / 5.54:1 |
| `--celeste` | `#1aa6df` | `#1aa6df` | brand, focus, "published"; never text on light paper, never white on it |
| `--celeste-hondo` | `#0072a8` | `#0b5e88` | large colour blocks; white text on it |
| `--enlace` | `--celeste-hondo` | `#5cc8f2` | links |
| `--alga` | `#5d7a6a` | `#8fb09e` | secondary accent ("en desarrollo", soft notices) |
| `--ok-texto` | `#3f5a4b` | `#8fb09e` | done text and check mark |
| `--peligro` / `--sobre-peligro` | `#a3135f` / `#ffffff` | `#f27ab0` / `#0d171e` | failure; always with the cross mark and text |
| `--noche` | `#03090f` | same | image stage background |
| `--blanco` | `#ffffff` | same | text on colour blocks |

Cross-check: Terminal's base table reuses fondo/tinta/alga/filete with the identical hexes; IG's "Interfaz: tokens y
reglas" reuses all neutrals, `--ok`, `--bad` (marked "heredado"). The IG grid differs (see section 2).

Per-project accent: "Del proyecto, en el marco, solo entra su acento, donde el Portal usa el alga: nunca su paleta
entera" (Portal "Acento de cada proyecto"). Rule: vivo (given hex), hondo for text on light, dark variant for text on dark,
computed in OKLCH by lowering/raising lightness in 0.005 steps until 4.5:1 on paper (`src/data/tonos.ts` in the Portal).
Terminal follows it (indigo vivo/claro/hondo), IG follows it (violet).

### 1.4 Typography

Portal "Tipografia" (option B, chosen 2026-11-08): **Big Shoulders Display 700/800** (titles, uppercase, tight tracking),
**Literata 400/600** (running text, serif), **JetBrains Mono 400/500** (data). All OFL, `@fontsource` packages. Scale: body
17 px / 1.6; data 12 px mono, tracking `.06em`, small caps/uppercase; h1 `clamp(44px, 9vw, 96px)` line-height 1.02; h2 36 px; h3 32 px.
Terminal: JetBrains Mono inside the terminal ("la recomienda y no la impone"); Big Shoulders and Literata only outside (installer, README, web).
Rule 5: data (project number, state, dates, type) in mono small caps; running text in the serif.

### 1.5 Spacing and grid

Portal "Tokens": `--espacio-N` where N is px, 2 to 20 in steps of 2, then 24, 28, 32, 40, 48, 56, 72 (and 1 px); fluid
`clamp()` variants for sections; letter scale `--letra-60` to `--letra-225` (14 steps, in hundredths of rem); Stylelint rejects loose
`margin/padding/gap/font-size`. Grid: 24 px (`--reticula-paso`), visible faint squared paper; "los margenes y los tamanos se alinean a ella" (rule 7). Content max width `--ancho` 1180 px.

### 1.6 Radii and corners

Rule 3: "Esquinas rectas o con chaflan (una esquina cortada a 45 grados), nunca redondeadas." Chaflan 14 px (cards),
10 px (buttons, `--chaflan-pequeno`), 28 px (large blocks, `--chaflan-grande`). CSS:
`clip-path: polygon(0 0, calc(100% - var(--chaflan)) 0, 100% var(--chaflan), 100% 100%, 0 100%)`. Terminal repeats it
(chaflan only top right, closed with a 45 degree rotated `::before`).

### 1.7 Lines, depth and effects

Rules 2 and 4: no glows, blur, background gradients, `backdrop-filter`, diffuse shadows. Borders 1 px (`--filete`), 2 px
rule under headers, dashed rule for metadata. One allowed shadow: the dropdown panel (`--sombra`: `0 12px 32px -18px` ink 35 % / black 70 %).
Only gradient exception in Terminal: the 24 px grid, in a named rule the brand test accepts verbatim. Enforced by
`src/estilos/marca.test.ts` in the Portal (no blur, gradients, diffuse shadows, rounded corners; colours only from tokens).

### 1.8 Iconography

Portal: icons are SVG with `currentColor`, cleaned by `tools/marca/limpiar-iconos.cjs` to match lucide stroke weight at
24 px (Recursos table, rows 7-9). Status icons in Terminal are plain glyphs: check, filled circle, dotted circle, cross.
Failure always pairs colour with the cross and text (Portal `--peligro`; IG hoja `--bad`). No shared icon set is fixed beyond that.

### 1.9 Tone of voice

Portal's message lives in `docs/desarrollo.md#mensaje` (not in marca.md): "aqui va como se ve". Character: "tecnico,
sereno, atlantico, artesano, abierto" (Portal "Caracter"). Terminal "Voz": informal "tu" (Spanish tuteo), short sentences,
plain, no promises of what does not exist; glossary terms; numbers always with unit ("12 k tokens", "3 min", "45 %");
no exclamation marks, no emoji. Example: "2 subagentes en marcha" yes, "Todo listo! (party emoji)" no.

### 1.10 Languages

Portal is multilingual (`galivelop-portal-en.jpg`, `-gl.jpg`; alt text in three languages, Portal "Recursos" row 31-32).
Terminal installer: ES/EN switch in the header (squares with a rule, active one filled with ink). IG: texts through `i18n.t`, prompt text always English in `<code lang="en">`.

### 1.11 Accessibility and contrast

- AA minimum; text 4.5:1; UI components and control borders 3:1 (WCAG 1.4.11) (Portal `--borde-campo`).
- Rule 10: on `--celeste-hondo` text is white; on `--celeste` only ink (5.91:1; white gives 2.78:1).
- Bright accent used for bars/dots, a deeper tone for text (Terminal "Acento"; Portal acento rules).
- Status never by colour alone: icon and text. Visible focus ring: `--foco` = celeste-hondo (light) / celeste (dark), `outline-offset` tokens
  (`--foco-fuera` 2 px, `--foco-chaflan` -6 px because `clip-path` clips outside); IG sets 3 px width and 44 px targets.
- `prefers-reduced-motion` respected (Portal rule 9).

### 1.12 Light and dark

Portal rule 1: "Tema claro por defecto. El oscuro existe y se cuida." Terminal: terminal theme is dark by default and ships
the light one; its installer follows the Portal (light default). Both modes share the same token names.

### 1.13 Motion

Portal rule 9: minimal; keep the current curve and 200 ms, 2-3 px shift on hover and colour changes only; nothing moves by itself
except the flow animation (with a reduced-motion rest). Terminal is stricter (section 2).

## 2. Differences and conflicts

| Topic | Portal | Terminal | IG (hoja + interface doc) |
|---|---|---|---|
| Authority | canonical ("marca canonica de la familia", per Terminal) | inherits; "lo que no este aqui se toma del Portal" | inherits via `extends`/"Portal -> aqui"; own parts marked "propio" |
| Accent | celeste `#1aa6df` / hondo `#0072a8` | indigo `#6C5CE7` (light `#8f82ee` text on dark, hondo `#5341c9` text on light) | violet `#7C5CD6`, text on dark `#896ae5`; Portal celeste only as `--family`, at most 2 % |
| Accent meaning | brand, focus | "no significa nada" (title and model marker) | accent plus Portal link colour |
| Warning colour | none ("alga" is the soft notice) | amber `#e0a526` dark / `#8a5a00` light, "excepcion de terminal" | `--warn` `#8a5a00` / `#f2c14e`, "propio" |
| Success colour | `--ok-texto` `#3f5a4b` / `#8fb09e` | green `#3fb27f` / `#2e7d57` | `--ok` inherited from Portal |
| Danger colour | magenta-ish `#a3135f` / `#f27ab0` | magenta `#a3135f` light (same), dark `#e0559a` (own tone) | inherited |
| Red | not stated | forbidden, danger is magenta | inherited |
| Grid colour | `#eef3f6` / `#121e27` | same | `#e3edf3` / `#16242e` (own) |
| Control border | `#6f8696` / `#6b8798` | n/a | `#6f8493` both modes |
| Motion | minimal, 200 ms | none at all (no spinner, no blink) | spinner class `.spin` used while loading |
| Default theme | light | dark in terminal, light in installer | light |
| Token names | Spanish (`--papel`, `--tinta`) | Spanish table names | English (`--bg`, `--text`, `--accent`) mapped from Portal |

Notes on conflicts:

- Terminal "Estado" blue `#1aa6df` (running) equals Portal celeste, reused as status colour, while its accent is indigo. So Terminal
  already splits "accent" from "status".
- Terminal says amber differs from Galivelop Runtime accent `#E3A008` "a proposito" (Portal "Acentos de los proyectos nuevos").
- Portal lists Terminal-like accents as product-specific (workflow `#3D6FD9`, voice `#D9467A`, developer `#0E9A93`,
  evaluator `#B4C424`, forge `#DC4A2C`, runtime `#E3A008`, worlds `#5aa832`, watch `#e8801a`, model atlas `#B455C8`, artifacts `#B0683A`).
  IG README still shows older values (voice `#D9467A`, developer `#2BB3A3`): the Portal's later entries win ("Lo que haya en `src/data/proximamente.json` ... manda").
  Terminal indigo `#6C5CE7` and IG violet `#7C5CD6` are **not listed** in the Portal's accent register, and the two are close in hue: a collision to watch for ADE.
- Logo SVG in the Portal repo contradicts its own rules (section 1.2).
- Source of truth: **Portal `docs/marca.md`** for rules and neutrals; each product sheet for its accent, product-only colours and composition;
  `src/data/productos/*.json` and `proximamente.json` beat prose for accent hexes.

## 3. What each product file adds (pattern)

Terminal `marca.md` structure (the closest model for a desktop tool):

1. Opening line: canonical source and decision refs (Q-numbers in `questions.md`).
2. **Nombre y monograma**: product name, short name (GVTerm), command, package, monogram (GVT).
3. **Acento** (vivo / claro / hondo table with contrast).
4. **Paleta de <surface>**: base tokens table (dark/light), then **Estado y Nivel** (colour plus icon), then the 16 ANSI colours
   mapped to family colours, neutrals, cursor, selection.
5. **Oscuro y claro** (which default).
6. **Composicion** of the installer (signature features: grid, chaflan, kicker, band, sizes 960x720).
7. **Tipografia**, **Voz**, **Lo prohibido** (extends Portal's list with product bans: motion, colours outside the sheet, red, emoji), **Donde se aplica** (tasks T5/T7/T9).

IG `hoja.md` adds: "Acento: los dos tonos, calculados" (OKLCH procedure and where it fails), "Interfaz: tokens y reglas" (role table
with Portal token to local token mapping, contrast per mode, origin heredado/propio), "Herencia del Portal: las seis comprobaciones",
then the numbered template (0 Ficha ... 15 Huecos), "Contradicciones" log and generated data. The interface doc adds screen maps,
states per screen (empty, loading, blocked, error), gamepad/keyboard rules, 1280x800 sketches.

Shared pattern: inherit by pointer, tabulate only what changes, mark each row heredado or propio, give contrast ratios, list
what is forbidden, state the default theme, link decisions to question ids.

## 4. Proposed outline for galivelop-ade `marca.md`

Headings and open questions only. Doc language per project: English primary, Spanish secondary.

### 4.1 Intro and inheritance
- Pointer to `../Portal-Galivelop/docs/marca.md` as canonical; "what is not here is taken from the Portal".
- Inherited as is: neutrals, typography roles, grid 24 px, chaflan, no glows/gradients/blur, light-default theme, status icon plus colour, voice, a11y floor.
- Open: do ADE docs cite the Portal by path or copy token hexes (risk of drift)? Consider reading `front/tokens.json`.

### 4.2 Name and monogram
- Product name, short name, acronym, command, package, monogram.
- Open: name choice ("Galivelop ADE"? acronym **GVADE**? **GVA**?), repo is `galivelop-ade`. Does the acronym clash with GVIG/GVTerm style (GV + 2-4 letters)? Who generates the monogram (IG, per Terminal rule) and when; interim mark like Terminal's plain square.

### 4.3 Accent
- Vivo / claro / hondo table with contrast, computed by the OKLCH rule.
- Open: which hue? Must stay apart from celeste (Portal), indigo `#6C5CE7` (Terminal), violet `#7C5CD6` (IG) and every hex in section 2. Does the ADE accent carry meaning or only mark titles/model (Terminal) or link/focus (IG)? ADE embeds a terminal, so accent vs ANSI blue must not collide.

### 4.4 Palette for the application
- Base tokens (dark default or light default?), surface levels for dense UI (3-4 elevation steps without shadows: `--superficie`, `--superficie-2`, alternate band).
- Open: dark default (like terminal, IDE habit) or light default (family rule)? Needs a decision; family rule says light, Terminal precedent says dark for the tool surface.

### 4.5 Status and level colours
- Success / running / waiting / failure with icon and contrast in both modes (reuse Terminal's four, or IG's `--ok`, `--warn`, `--bad`).
- Open: agent states (idle, thinking, running tool, awaiting approval, failed, done, cancelled); queue/session states; does "awaiting the person" reuse amber? Terminal rule: no colour state without its icon.
- Open: motion for "running" (Terminal: fixed filled circle, no spinner; Portal allows 200 ms; IG uses `.spin`). Decide one rule for an app that is permanently streaming output.

### 4.6 Terminal pane and ANSI palette
- 16 ANSI mapping, cursor, selection, dim text, bold-as-bright policy.
- Open: reuse Terminal's mapping (red as magenta, no red) or adopt a conventional red for compiler/test output? Terminal bans red; programs that print red then show magenta. Is that acceptable inside an ADE, and is the theme shared with GVTerm exactly (one source)?
- Open: 256-colour and truecolor handling; minimum contrast enforcement for program-chosen colours.

### 4.7 Code, diff and editor colours
- Syntax token palette, diff added/removed/changed, inline diff highlight, merge conflict markers, selection and find match, git decorations, line numbers, gutter.
- Open: none of the three sources define these. Constraints: no red (Terminal), danger = magenta; added = green, removed = magenta works, but colour-blind safety needs a non-colour cue (+/- glyph, underline). Syntax palette from family colours only?

### 4.8 Focus, selection, hover and interaction states
- Focus ring (`--foco`, offsets, chaflan exception `-6px`), 3 px width (IG), hover shift 2-3 px or colour only, disabled, pressed, drag.
- Open: keyboard-first ADE needs a focus ring visible on dense rows and inside terminal/editor panes; does the chaflan clip-path make rings awkward on small controls (use square corners for tiny elements)?

### 4.9 Typography
- Mono as the main UI font (code, terminal, data), Big Shoulders for headings, Literata for prose in docs and chat?
- Open: is Literata acceptable for agent chat text on screen, or mono/sans only (Terminal: Big Shoulders and Literata outside the terminal)? Font sizes for dense UI (Portal data size 12 px; body 17 px is too large for panels); define a compact scale on the existing `--letra-*` steps; ligatures on/off; user-adjustable code font size.

### 4.10 Layout, density, spacing
- Spacing steps used (4, 6, 8, 12 px?), row heights, panel sizes, resize handles, 24 px grid applied as alignment rather than visible texture inside app panes.
- Open: minimum window 1280x800 (IG interface doc checks "a 1280x800 con dos columnas"; Steam Deck screen is 1280x800): what collapses first? Does the visible grid background appear in the app or only on splash/about/installer?
- Open: touch/gamepad targets 44 px (IG `--tap`) versus desktop density.

### 4.11 Corners, borders, shadows
- Chaflan on cards and buttons only (14/10 px), square corners on dense lists, panes and inputs; 1 px filete; one shadow for floating menus and command palette.
- Open: tabs, tooltips, popovers, modals, toasts: which get chaflan? Rule "una sola sombra: el panel desplegado" must cover command palette, modals, context menus.

### 4.12 Iconography
- Source set, stroke weight at 16/20/24 px, cleaning script, status glyphs.
- Open: lucide-like set via `limpiar-iconos.cjs` or glyphs only? File/folder, git, agent, model/provider, tool icons are not in any source. Agent CLI / API / local model brand marks (third-party logos) and how they sit next to the family palette (Portal has an exception only for Discord's colour, `--discord`).

### 4.13 Light and dark
- Both maintained; theme switch; OS following; token names shared; terminal pane theme follows or is independent.

### 4.14 Voice and microcopy
- Tuteo or neutral tone, short, units on numbers, no emoji or exclamations, glossary terms; error message format.
- Open: UI languages (ES, EN, GL as the Portal?). Reuse Terminal's glossary terms (Tema, Estado, Nivel) or define ADE's own (session, agent, run, workspace).

### 4.15 Accessibility
- 4.5:1 text, 3:1 UI, status not by colour alone, focus order, reduced motion, screen reader live regions (`aria-live="polite"` for streaming), keyboard map.
- Open: measured contrast for each ANSI colour against `--fondo`/`--superficie` in both modes (Terminal gives per-colour ratios; copy that format).

### 4.16 What is forbidden
- Portal list plus: colours outside this sheet, state colour without icon, meaning given to the accent, red (if Terminal rule is kept), emoji and exclamations, spinner/blink (if kept).

### 4.17 Where it applies and checks
- Surfaces (app shell, terminal, editor, installer/about, README, site), tasks, and an automated check like the Portal's `marca.test.ts` (colours only from tokens, no blur/gradient/rounded corners).
- Open: stack is undecided (F0), so token delivery (CSS variables, JSON from the Portal, native toolkit) is pending; keep tokens in a format-neutral JSON like `front/tokens.json`.

### 4.18 Decisions log
- Q-number list, to be filled as in Terminal's header.
