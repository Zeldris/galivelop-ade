//! Brand check (docs/marca.md): code under `crates/` draws only with the tokens.
//!
//! `scan` is a pure function from source text to the rules it breaks; `crates_obey_the_brand` runs it over the real
//! tree, except `tokens.rs` (the generated file, where the values live) and this file (whose snippets name the
//! forbidden things on purpose). Comment-only lines are not scanned; a trailing comment is. A violation is exempt
//! when the line above is `// brand: allowed, <reason>` with a non-empty reason.
//!
//! A text scan cannot list every way to draw, so the rule is narrower: every brand value enters through
//! `crates/gvade/src/theme.rs` (whose exempt lines carry the marker), and anything elsewhere that builds a colour,
//! shadow, radius, gradient or raw drawing is flagged. Ordinary layout (`padding`, `margin`, sizes, float tuples)
//! is left alone.

use std::fs;
use std::path::{Path, PathBuf};

const HEX_COLOUR: &str = "hex-colour";
const COLOUR_LITERAL: &str = "colour-literal";
const COLOUR_CONSTANT: &str = "colour-constant";
const COLOUR_DERIVED: &str = "colour-derived";
const CSS_COLOUR: &str = "css-colour-function";
const BLUR: &str = "blur";
const BACKDROP_BLUR: &str = "backdrop-blur";
const GRADIENT: &str = "gradient";
const CORNER_RADIUS: &str = "corner-radius";
const SHADOW: &str = "shadow-outside-theme";
const RAW_DRAWING: &str = "raw-drawing";
const FREYA_COMPONENT: &str = "freya-component";

/// Freya constructors that build a colour from numbers (freya-core 0.5.4, `style/color.rs`): flagged when a number
/// literal is among their arguments.
const COLOUR_CONSTRUCTORS: &[&str] = &[
    "from_rgb(",
    "from_argb(",
    "from_af32rgb(",
    "from_hsv(",
    "Color::new(",
    "Color::from(",
];
/// Constructors flagged whatever their arguments: `from_hex` takes a string with or without `#`, and the brand's own
/// `Rgba` is only built in the generated `tokens.rs`.
const COLOUR_ALWAYS: &[&str] = &["from_hex(", "Rgba::new("];
/// Freya methods that derive a new colour from one (freya-core 0.5.4, `style/color.rs` and `style/fill.rs`).
const COLOUR_DERIVERS: &[&str] = &[
    ".with_a(",
    ".with_af32(",
    ".with_h(",
    ".with_s(",
    ".with_v(",
    ".mul_if(",
    ".set_a(",
    "Color::lerp(",
];
const GRADIENTS: &[&str] = &[
    "LinearGradient",
    "RadialGradient",
    "ConicGradient",
    "GradientStop",
];
const CSS_FUNCTIONS: &[&str] = &[
    "rgb(",
    "rgba(",
    "hsl(",
    "hsla(",
    "hwb(",
    "lab(",
    "lch(",
    "oklab(",
    "oklch(",
    "color-mix(",
];
/// Raw drawing that bypasses the element styles: freya-core 0.5.4 (`style/shader.rs`, `style/render_callback.rs`,
/// re-exported as `FillRenderContext`) and the Skia names `freya::engine` re-exports (`freya-engine` `src/skia.rs`).
const RAW_DRAWING_WORDS: &[&str] = &[
    "ShaderFill",
    "RuntimeEffect",
    "RenderCallback",
    "FillRenderContext",
    "Shader",
    "gradient_shader",
    "image_filters",
    "ImageFilter",
    "MaskFilter",
    "PathEffect",
    "color_filters",
    "RRect",
];
/// Freya 0.5.4 components whose default theme or code sets a corner radius or a shadow (freya-components 0.5.4:
/// `theming/themes.rs` for the themed radii and shadows, and the hard-coded ones in `popup.rs`, `tooltip.rs`,
/// `select.rs`, `slider.rs`, `switch.rs`, `radio_item.rs`, `checkbox.rs`, `progressbar.rs`, `accordion.rs`,
/// `color_picker.rs`, `menu.rs`, `scrollviews/scrollbar.rs` and `scrollthumb.rs`). Matched as `<Name>::`; `radio(`
/// is matched apart. `Link` shows a `Tooltip` by default and `ContextMenu` opens a `Menu`. T4 lifts an entry once
/// the ADE themes that component from the tokens (square corners, the `sombra` shadow) or replaces it with its own,
/// which then needs a name of its own so the scan can tell them apart.
const FREYA_COMPONENTS: &[&str] = &[
    "Accordion",
    "Button",
    "ButtonSegment",
    "Card",
    "Checkbox",
    "Chip",
    "ColorPicker",
    "ContextMenu",
    "FloatingTab",
    "Input",
    "Link",
    "Menu",
    "MenuButton",
    "MenuContainer",
    "MenuItem",
    "Popup",
    "ProgressBar",
    "RadioItem",
    "ResizableContainer",
    "ResizableHandle",
    "ScrollView",
    "SegmentedButton",
    "Select",
    "SideBarItem",
    "Skeleton",
    "Slider",
    "SubMenu",
    "Switch",
    "Table",
    "Tooltip",
    "TooltipContainer",
    "VirtualScrollView",
];
/// Fields only a shadow has (Freya's `Shadow` and `TextShadow`, the `Sombra` token): a write to them is flagged on any
/// receiver.
const SHADOW_FIELDS: &[&str] = &["blur", "spread", "blur_sigma"];
/// Fields a shadow shares with ordinary structs: a write is flagged only when the receiver's name says shadow
/// (`shadow`, `sombra`), so `point.x = 4.` stays allowed.
const SHARED_FIELDS: &[&str] = &["x", "y", "color", "offset", "position"];
const INT_SUFFIXES: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
];

#[derive(Debug, PartialEq, Eq)]
struct Violation {
    line: usize,
    rule: &'static str,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte offsets where `needle` starts, optionally only when not glued to a preceding identifier.
fn find_all(text: &str, needle: &str, word_start: bool) -> Vec<usize> {
    text.match_indices(needle)
        .map(|(at, _)| at)
        .filter(|&at| !word_start || !text[..at].chars().next_back().is_some_and(is_ident))
        .collect()
}

/// Byte offsets where `word` stands as a whole identifier.
fn find_word(text: &str, word: &str) -> Vec<usize> {
    find_all(text, word, true)
        .into_iter()
        .filter(|&at| !text[at + word.len()..].chars().next().is_some_and(is_ident))
        .collect()
}

/// The text between the parenthesis that opens at `open` and its match (to the end if never closed).
fn paren_args(text: &str, open: usize) -> &str {
    let mut depth = 0usize;
    for (i, c) in text[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &text[open + 1..open + i];
                }
            }
            _ => {}
        }
    }
    &text[open + 1..]
}

/// The items of a parenthesised list, split at its top-level commas, trimmed, without a trailing empty one.
fn split_top(args: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let (mut depth, mut from) = (0i32, 0);
    for (i, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                items.push(args[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    items.push(args[from..].trim());
    if items.last() == Some(&"") {
        items.pop();
    }
    items
}

/// Whether the arguments hold a number literal (a digit that is not part of a name or a tuple field like `c.0`).
fn has_number_literal(args: &str) -> bool {
    let chars: Vec<char> = args.chars().collect();
    chars.iter().enumerate().any(|(i, c)| {
        c.is_ascii_digit() && !(i > 0 && (is_ident(chars[i - 1]) || chars[i - 1] == '.'))
    })
}

/// The length of the integer type suffix `text` starts with, when one stands there as a whole (`u32`, `usize`).
fn int_suffix(text: &str) -> usize {
    INT_SUFFIXES
        .iter()
        .find(|s| text.starts_with(**s) && !text[s.len()..].chars().next().is_some_and(is_ident))
        .map_or(0, |s| s.len())
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` (also as an integer literal, `0xrrggbb` or `0xrrggbbaa`, with `_`
/// separators and an integer suffix allowed), not followed by another identifier character.
fn has_hex_colour(line: &str) -> bool {
    let css = line.match_indices('#').any(|(at, _)| {
        let digits = line[at + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        let next = line[at + 1 + digits..].chars().next();
        matches!(digits, 3 | 4 | 6 | 8) && !next.is_some_and(is_ident)
    });
    let integer = line.match_indices("0x").any(|(at, _)| {
        let glued = line[..at].chars().next_back().is_some_and(is_ident);
        let rest = &line[at + 2..];
        let run = rest
            .chars()
            .take_while(|&c| c.is_ascii_hexdigit() || c == '_')
            .count();
        let digits = rest[..run].chars().filter(|&c| c != '_').count();
        let after = &rest[run..];
        let next = after[int_suffix(after)..].chars().next();
        !glued && matches!(digits, 6 | 8) && !next.is_some_and(is_ident)
    });
    css || integer
}

/// The value of an integer literal (`255`, `255u8`, `0xff`, `1_000`), `None` for anything else.
fn int_value(item: &str) -> Option<u64> {
    let body = INT_SUFFIXES
        .iter()
        .find_map(|s| item.strip_suffix(s))
        .unwrap_or(item)
        .replace('_', "");
    if let Some(hex) = body.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).ok();
    }
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    body.parse().ok()
}

/// The value of a float literal (`0.5`, `1.`, `1f32`), `None` for anything else.
fn float_value(item: &str) -> Option<f64> {
    let (body, suffixed) = match item
        .strip_suffix("f32")
        .or_else(|| item.strip_suffix("f64"))
    {
        Some(body) => (body, true),
        None => (item, false),
    };
    let body = body.replace('_', "");
    let literal = body.starts_with(|c: char| c.is_ascii_digit())
        && body.chars().all(|c| c.is_ascii_digit() || c == '.')
        && (suffixed || body.contains('.'));
    if literal { body.parse().ok() } else { None }
}

/// A number literal, signed or not, integer or float.
fn is_number(item: &str) -> bool {
    let item = item.strip_prefix('-').unwrap_or(item).trim();
    int_value(item).is_some() || float_value(item).is_some()
}

/// Whether the parenthesis at `open` starts a tuple (not glued to a name: that is a call).
fn tuple_items(text: &str, open: usize) -> Option<Vec<&str>> {
    if text[..open].chars().next_back().is_some_and(is_ident) {
        return None;
    }
    Some(split_top(paren_args(text, open)))
}

/// A tuple Freya turns into a colour (`From<(u8, u8, u8)>`, `From<(u8, u8, u8, u8)>`, `From<(u8, u8, u8, f32)>`):
/// three integer literals up to 255, then an optional integer up to 255 or a float in 0..=1.
fn is_colour_tuple(items: &[&str]) -> bool {
    let byte = |i: &str| int_value(i).is_some_and(|v| v <= 255);
    let alpha = |i: &str| byte(i) || float_value(i).is_some_and(|v| (0.0..=1.0).contains(&v));
    matches!(items.len(), 3 | 4)
        && items[..3].iter().all(|i| byte(i))
        && items.get(3).is_none_or(|i| alpha(i))
}

/// A tuple Freya turns into a shadow (`From<(f32, f32, f32, f32, C)>`): five items, the first four number literals.
fn is_shadow_tuple(items: &[&str]) -> bool {
    items.len() == 5 && items[..4].iter().all(|i| is_number(i))
}

/// Whether `text[at..]` sits inside a string literal of its line (an unescaped quote opened before it).
fn inside_string(text: &str, at: usize) -> bool {
    let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let mut open = false;
    let mut escaped = false;
    for c in text[line_start..at].chars() {
        match c {
            '\\' if open => escaped = !escaped,
            '"' if !escaped => open = !open,
            _ => escaped = false,
        }
    }
    open
}

/// `name` at `at` opens a struct literal (`Name {`), not a type before a block (`-> Name {`, `impl … for Name {`).
fn struct_literal(text: &str, at: usize, name: &str) -> bool {
    if !text[at + name.len()..].trim_start().starts_with('{') {
        return false;
    }
    let before = text[..at].trim_end();
    let last_word: String = before
        .chars()
        .rev()
        .take_while(|&c| is_ident(c))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    !before.ends_with("->")
        && !matches!(
            last_word.as_str(),
            "for" | "impl" | "struct" | "enum" | "trait" | "union" | "mod" | "dyn"
        )
}

/// `text[at..]` (after a field name) is an assignment: `=`, `+=`, `-=`, `*=` or `/=`, not `==`.
fn assigns(text: &str) -> bool {
    let rest = text.trim_start();
    let rest = rest.strip_prefix(['+', '-', '*', '/']).unwrap_or(rest);
    rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>")
}

/// The identifier right before the `.` at `dot` (the receiver of a field), lower-cased.
fn receiver(text: &str, dot: usize) -> String {
    let name: Vec<char> = text[..dot]
        .chars()
        .rev()
        .take_while(|&c| is_ident(c))
        .collect();
    name.into_iter().rev().collect::<String>().to_lowercase()
}

/// The rules each line of `source` breaks, exemptions already applied.
fn scan(source: &str) -> Vec<Violation> {
    let lines: Vec<&str> = source.lines().collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        starts.push(offset);
        offset += line.len();
    }
    let line_of = |at: usize| starts.partition_point(|&s| s <= at); // 1-based
    let is_comment = |n: usize| {
        lines
            .get(n - 1)
            .is_some_and(|l| l.trim_start().starts_with("//"))
    };

    let mut found: Vec<Violation> = Vec::new();
    let mut add = |at: usize, rule: &'static str| {
        let line = line_of(at);
        if !is_comment(line) {
            found.push(Violation { line, rule });
        }
    };

    // Colours.
    for (i, line) in lines.iter().enumerate() {
        if has_hex_colour(line) {
            add(starts[i], HEX_COLOUR);
        }
    }
    for at in find_all(source, "(", false) {
        if let Some(items) = tuple_items(source, at) {
            if is_colour_tuple(&items) {
                add(at, COLOUR_LITERAL);
            }
            if is_shadow_tuple(&items) {
                add(at, SHADOW);
            }
        }
    }
    for needle in COLOUR_CONSTRUCTORS {
        for at in find_all(source, needle, false) {
            let open = at + needle.len() - 1;
            if has_number_literal(paren_args(source, open)) {
                add(at, COLOUR_LITERAL);
            }
        }
    }
    for needle in COLOUR_ALWAYS {
        for at in find_all(source, needle, false) {
            add(at, COLOUR_LITERAL);
        }
    }
    for at in find_word(source, "Rgba") {
        if struct_literal(source, at, "Rgba") {
            add(at, COLOUR_LITERAL);
        }
    }
    for at in find_all(source, "Color::", false) {
        let name: String = source[at + 7..]
            .chars()
            .take_while(|&c| is_ident(c))
            .collect();
        if name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            add(at, COLOUR_CONSTANT);
        }
    }
    for needle in COLOUR_DERIVERS {
        for at in find_all(source, needle, false) {
            add(at, COLOUR_DERIVED);
        }
    }
    for needle in CSS_FUNCTIONS {
        for at in find_all(source, needle, true) {
            if inside_string(source, at) {
                add(at, CSS_COLOUR);
            }
        }
    }

    // Blur and gradients.
    for at in find_all(source, ".blur(", false) {
        add(at, BLUR);
    }
    for at in find_all(source, "backdrop_blur", false) {
        add(at, BACKDROP_BLUR);
    }
    for needle in GRADIENTS {
        for at in find_all(source, needle, true) {
            add(at, GRADIENT);
        }
    }

    // Corners.
    for needle in ["corner_radius", "CornerRadius"] {
        for at in find_all(source, needle, false) {
            add(at, CORNER_RADIUS);
        }
    }
    for at in find_all(source, ".rounded", false) {
        let tail = &source[at + ".rounded".len()..];
        let name = tail.chars().take_while(|&c| is_ident(c)).count();
        if (name == 0 || tail.starts_with('_')) && tail[name..].starts_with('(') {
            add(at, CORNER_RADIUS);
        }
    }

    // Shadows: built only in theme.rs, from the `sombra` token.
    for (needle, word_start) in [
        ("Shadow::", true),
        ("ShadowPosition", true),
        (".spread(", false),
        (".inset()", false),
    ] {
        for at in find_all(source, needle, word_start) {
            add(at, SHADOW);
        }
    }
    for needle in ["TextShadow", "text_shadow"] {
        for at in find_all(source, needle, false) {
            add(at, SHADOW);
        }
    }
    for name in ["Shadow", "Sombra"] {
        for at in find_word(source, name) {
            if struct_literal(source, at, name) {
                add(at, SHADOW);
            }
        }
    }
    for at in find_all(source, ".shadow(", false) {
        if paren_args(source, at + 7).trim_start().starts_with('(') {
            add(at, SHADOW);
        }
    }
    for at in find_word(source, "shadow") {
        let open = at + "shadow".len();
        let call = source[open..].starts_with('(') && !source[..at].ends_with('.');
        if call {
            let close = open + 1 + paren_args(source, open).len();
            let after = source.get(close + 1..).unwrap_or("").trim_start();
            if source[close..].starts_with(')')
                && after.starts_with('.')
                && !after.starts_with("..")
            {
                add(at, SHADOW);
            }
        }
    }
    for (fields, any_receiver) in [(SHADOW_FIELDS, true), (SHARED_FIELDS, false)] {
        for field in fields {
            let needle = format!(".{field}");
            for at in find_all(source, &needle, false) {
                let end = at + needle.len();
                if source[end..].chars().next().is_some_and(is_ident) || !assigns(&source[end..]) {
                    continue;
                }
                let name = receiver(source, at);
                if any_receiver || name.contains("shadow") || name.contains("sombra") {
                    add(at, SHADOW);
                }
            }
        }
    }

    // Raw drawing and Freya components with their own corners or shadows.
    for word in RAW_DRAWING_WORDS {
        for at in find_word(source, word) {
            add(at, RAW_DRAWING);
        }
    }
    for name in FREYA_COMPONENTS {
        for at in find_all(source, &format!("{name}::"), true) {
            add(at, FREYA_COMPONENT);
        }
    }
    for at in find_all(source, "radio(", true) {
        if !source[..at].ends_with('.') {
            add(at, FREYA_COMPONENT);
        }
    }

    found.retain(|v| !exempt(&lines, v.line));
    found.sort_by_key(|v| (v.line, v.rule));
    found.dedup();
    found
}

/// The line above is `// brand: allowed, <reason>` with a reason.
fn exempt(lines: &[&str], line: usize) -> bool {
    line >= 2
        && lines[line - 2]
            .trim()
            .strip_prefix("// brand: allowed,")
            .is_some_and(|reason| !reason.trim().is_empty())
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
    {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn crates_obey_the_brand() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.parent().expect("crates directory");
    let this = manifest.join("tests").join("brand.rs");
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(
        files.len() >= 3,
        "the scan found too few files under {}",
        crates.display()
    );
    let mut report = Vec::new();
    for path in files {
        if path == this || path.file_name().is_some_and(|n| n == "tokens.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("readable source");
        for v in scan(&source) {
            let shown = path.strip_prefix(crates).unwrap_or(&path).display();
            report.push(format!("crates/{shown}:{}: {}", v.line, v.rule));
        }
    }
    assert!(
        report.is_empty(),
        "brand violations (use the tokens, or `// brand: allowed, <reason>` on the line above):\n{}",
        report.join("\n")
    );
}

#[cfg(test)]
mod scanner {
    use super::*;

    fn rules(source: &str) -> Vec<(usize, &'static str)> {
        scan(source).into_iter().map(|v| (v.line, v.rule)).collect()
    }

    #[test]
    fn hex_colour_in_a_string() {
        assert_eq!(rules("let c = \"#0d171e\";"), [(1, HEX_COLOUR)]);
        assert_eq!(rules("let c = \"#fff\";"), [(1, HEX_COLOUR)]);
        assert!(rules("#[derive(Debug)]\nlet s = r#\"text\"#;").is_empty());
    }

    #[test]
    fn colour_constructor_with_a_literal() {
        assert_eq!(rules("Color::from_rgb(1, 2, 3)"), [(1, COLOUR_LITERAL)]);
        assert_eq!(
            rules("Color::from_argb(c.a, 0, c.g, c.b)"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("Color::new(0xff00ff00)"),
            [(1, COLOUR_LITERAL), (1, HEX_COLOUR)]
        );
        assert_eq!(
            rules("Color::from_hsv(\n    210.0,\n    c.s,\n    c.v,\n)"),
            [(1, COLOUR_LITERAL)]
        );
    }

    #[test]
    fn colour_constructor_from_token_fields_passes() {
        assert!(rules("Color::from_argb(c.a, c.r, c.g, c.b)").is_empty());
        assert!(rules("Color::from_rgb(t.0, t.1, t.2)").is_empty());
    }

    #[test]
    fn colours_built_by_conversion() {
        assert_eq!(
            rules("let c = Color::from((1, 2, 3));"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("let c: Color = (1, 2, 3).into();"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("rect().background((255, 0, 0))"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("rect().background((255u8, 0, 0, 0.5))"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("let c = Color::from(0xff0000);"),
            [(1, COLOUR_LITERAL), (1, HEX_COLOUR)]
        );
        assert_eq!(rules("rect().color(0xff0000ff)"), [(1, HEX_COLOUR)]);
        assert_eq!(rules("let c = 0xFF00FF;"), [(1, HEX_COLOUR)]);
    }

    #[test]
    fn conversions_and_tuples_that_are_not_colours_pass() {
        assert!(rules("let c = Color::from(token);").is_empty());
        assert!(rules("let p = (1, 2);").is_empty());
        assert!(rules("let p = point(1, 2, 3);").is_empty());
        assert!(rules("let b = [0x0d, 0x17];").is_empty());
        assert!(rules("let mask = 0xdead_beef_cafe_u64;").is_empty());
    }

    #[test]
    fn named_colour_constant() {
        assert_eq!(rules("let c = Color::RED;"), [(1, COLOUR_CONSTANT)]);
        assert_eq!(rules("let c = Color::LIGHT_GRAY;"), [(1, COLOUR_CONSTANT)]);
        assert!(rules("let c = Color::from_argb(c.a, c.r, c.g, c.b);").is_empty());
    }

    #[test]
    fn css_colour_function_in_a_string() {
        assert_eq!(rules("let s = \"rgb(1 2 3)\";"), [(1, CSS_COLOUR)]);
        assert_eq!(rules("let s = \"x hsl(10 20% 30%)\";"), [(1, CSS_COLOUR)]);
        assert!(rules("let c = rgb(1);").is_empty());
    }

    #[test]
    fn blur_and_backdrop_blur() {
        assert_eq!(rules("rect().blur(4.)"), [(1, BLUR)]);
        assert_eq!(rules("rect().backdrop_blur(4.)"), [(1, BACKDROP_BLUR)]);
    }

    #[test]
    fn gradients() {
        assert_eq!(rules("let g = LinearGradient::new();"), [(1, GRADIENT)]);
        assert_eq!(rules("let g = RadialGradient::new();"), [(1, GRADIENT)]);
        assert_eq!(rules("let g = ConicGradient::new();"), [(1, GRADIENT)]);
    }

    #[test]
    fn corner_radius() {
        assert_eq!(rules("rect().corner_radius(8.)"), [(1, CORNER_RADIUS)]);
        assert_eq!(
            rules("let r = CornerRadius::new_all(8.);"),
            [(1, CORNER_RADIUS)]
        );
    }

    #[test]
    fn shadow_not_built_from_sombra() {
        assert_eq!(rules("rect().shadow((0., 4., 8., 0., c))"), [(1, SHADOW)]);
        assert_eq!(
            rules("let s = Shadow::new().blur(4.);"),
            [(1, BLUR), (1, SHADOW)]
        );
    }

    #[test]
    fn shadow_built_from_sombra_passes() {
        assert!(rules("rect().shadow(shadow(OSCURO.sombra))").is_empty());
        assert!(rules("let s = theme::shadow(OSCURO.sombra);\nrect().shadow(s)").is_empty());
    }

    #[test]
    fn sombra_name_alone_does_not_unlock_a_shadow() {
        let sneaky =
            "rect().shadow(Shadow::new().blur(50.).color(theme::color(OSCURO.sombra.color)))";
        let found = rules(sneaky);
        assert!(found.contains(&(1, SHADOW)), "{found:?}");
        assert!(rules("let s = Shadow::new().y(4.).blur(sombra.blur);").contains(&(1, SHADOW)));
        assert!(rules("rect().shadow(theme::shadow(OSCURO.sombra))").is_empty());
    }

    #[test]
    fn exemption_needs_the_marker_line_above_and_a_reason() {
        let exempt = "// brand: allowed, the platform picker needs it\nlet c = Color::RED;";
        assert!(rules(exempt).is_empty());
        let no_reason = "// brand: allowed,\nlet c = Color::RED;";
        assert_eq!(rules(no_reason), [(2, COLOUR_CONSTANT)]);
        let spaces_only = "// brand: allowed,   \nlet c = Color::RED;";
        assert_eq!(rules(spaces_only), [(2, COLOUR_CONSTANT)]);
        let far = "// brand: allowed, reason\n\nlet c = Color::RED;";
        assert_eq!(rules(far), [(3, COLOUR_CONSTANT)]);
        let other_line = "// brand: allowed, reason\nlet a = 1;\nlet c = Color::RED;";
        assert_eq!(rules(other_line), [(3, COLOUR_CONSTANT)]);
    }

    #[test]
    fn comment_only_lines_are_not_scanned() {
        assert!(rules("// the old colour was #0d171e, not Color::RED\nlet a = 1;").is_empty());
        assert_eq!(rules("let a = 1; // Color::RED"), [(1, COLOUR_CONSTANT)]);
    }

    #[test]
    fn violation_lines_are_one_based_and_precise() {
        assert_eq!(
            rules("let a = 1;\nlet b = 2;\nlet c = Color::BLUE;"),
            [(3, COLOUR_CONSTANT)]
        );
    }
}

/// The block review's findings on the first scanner: each case slipped through it or was a false positive.
#[cfg(test)]
mod review_findings {
    use super::*;

    fn rules(source: &str) -> Vec<(usize, &'static str)> {
        scan(source).into_iter().map(|v| (v.line, v.rule)).collect()
    }

    fn fires(source: &str, rule: &str) -> bool {
        scan(source).iter().any(|v| v.rule == rule)
    }

    #[test]
    fn corner_radius_shorthands() {
        assert_eq!(rules("rect().rounded_lg()"), [(1, CORNER_RADIUS)]);
        assert_eq!(rules("rect().rounded_full()"), [(1, CORNER_RADIUS)]);
        assert_eq!(rules("rect().rounded()"), [(1, CORNER_RADIUS)]);
        assert_eq!(rules("rect().with_corner_radius(8.)"), [(1, CORNER_RADIUS)]);
        assert!(rules("let r = value.rounded_value;").is_empty());
    }

    #[test]
    fn layout_tuples_and_dates_are_not_colours() {
        assert!(rules("rect().padding((8., 12., 8., 12.))").is_empty());
        assert!(rules("rect().margin((4., 8., 4.))").is_empty());
        assert!(rules("let deadline = (2026, 12, 4);").is_empty());
        assert_eq!(rules("let c = (255, 0, 0);"), [(1, COLOUR_LITERAL)]);
        assert_eq!(rules("let c = (255u8, 0, 0, 0.5);"), [(1, COLOUR_LITERAL)]);
        assert!(rules("let c = (255, 0, 0, 1.5);").is_empty());
    }

    #[test]
    fn text_shadows() {
        assert!(fires(
            "label().text_shadows(vec![TextShadow::new(c, (2., 2.), 8.)])",
            SHADOW
        ));
        assert_eq!(rules("let s = TextShadow::new(c, o, b);"), [(1, SHADOW)]);
        assert_eq!(rules("label().text_shadow(s)"), [(1, SHADOW)]);
    }

    #[test]
    fn shadow_built_outside_theme() {
        let renamed = "let mut sombra = theme::shadow(OSCURO.sombra);\nsombra.blur = 80.;\nrect().shadow(sombra)";
        assert_eq!(rules(renamed), [(2, SHADOW)]);
        assert_eq!(
            rules("let s = Shadow { blur: 80., ..theme::shadow(OSCURO.sombra) };"),
            [(1, SHADOW)]
        );
        assert_eq!(rules("let s = Shadow::default();"), [(1, SHADOW)]);
        assert_eq!(rules("let s = Shadow::from(t);"), [(1, SHADOW)]);
        assert_eq!(
            rules("let s: Shadow = (0., 4., 8., 0., c).into();"),
            [(1, SHADOW)]
        );
        assert_eq!(rules("rect().shadow((x, y, b, s, c))"), [(1, SHADOW)]);
        assert_eq!(
            rules("let t = Sombra { blur: 80., ..OSCURO.sombra };"),
            [(1, SHADOW)]
        );
        assert_eq!(rules("my_shadow.y += 4.;"), [(1, SHADOW)]);
        assert_eq!(rules("sombra.spread *= 2.;"), [(1, SHADOW)]);
        assert_eq!(
            rules("rect().shadow(theme::shadow(OSCURO.sombra).spread(40.))"),
            [(1, SHADOW)]
        );
        assert_eq!(
            rules("let s = theme::shadow(OSCURO.sombra).inset();"),
            [(1, SHADOW)]
        );
        assert!(fires(
            "rect().shadow(Shadow::new().y(OSCURO.sombra.y).blur(OSCURO.sombra.blur * ESPACIO_4).spread(ESPACIO_72))",
            SHADOW
        ));
    }

    #[test]
    fn shadow_from_theme_and_ordinary_fields_pass() {
        assert!(rules("let s = theme::shadow(OSCURO.sombra);\nrect().shadow(s)").is_empty());
        assert!(rules("point.x = 4.;\nlabel.color = c;\nif s.blur == 4. {}").is_empty());
        assert!(rules("fn shadow(sombra: Sombra) -> Shadow {\n}").is_empty());
    }

    #[test]
    fn element_blur_is_always_flagged() {
        assert_eq!(rules("image(src).blur(OSCURO.sombra.blur)"), [(1, BLUR)]);
    }

    #[test]
    fn colours_derived_from_a_token() {
        for derived in [
            "theme::color(OSCURO.tinta).with_a(128)",
            "theme::color(OSCURO.tinta).with_h(120.)",
            "c.with_af32(a)",
            "c.with_s(s)",
            "c.with_v(v)",
            "c.mul_if(hover, k)",
            "fill.set_a(a)",
            "Color::lerp(a, b, t)",
        ] {
            assert_eq!(rules(derived), [(1, COLOUR_DERIVED)], "{derived}");
        }
    }

    #[test]
    fn hex_with_suffix_or_underscores() {
        assert_eq!(
            rules("let c: Color = 0xffff0000u32.into();"),
            [(1, HEX_COLOUR)]
        );
        assert_eq!(
            rules("rect().background(0xff00_00ffu32)"),
            [(1, HEX_COLOUR)]
        );
        assert_eq!(rules("let c = 0xff_00_00;"), [(1, HEX_COLOUR)]);
    }

    #[test]
    fn raw_drawing() {
        for raw in [
            "let f = ShaderFill::new(src, effect, p);",
            "let e = RuntimeEffect::make_for_shader(src, None);",
            "rect().background(RenderCallback::new(draw))",
            "let s = gradient_shader::linear(p, c, None, m, None);",
            "let f = image_filters::blur((4., 4.), None, None, None);",
            "let m = MaskFilter::blur(style, 4., None);",
            "let r = RRect::new_rect_xy(rect, 8., 8.);",
        ] {
            assert!(fires(raw, RAW_DRAWING), "{raw}");
        }
        assert!(rules("let shader_name = shaders_dir;").is_empty());
    }

    #[test]
    fn freya_components_with_their_own_corners() {
        for component in [
            "Popup::new()",
            "Button::new().child(\"ok\")",
            "Tooltip::new_text(\"t\")",
            "Select::new()",
            "Slider::new(on_moved)",
            "Input::new(value)",
            "ScrollView::new()",
            "radio()",
        ] {
            assert_eq!(rules(component), [(1, FREYA_COMPONENT)], "{component}");
        }
        assert!(rules("let b = MouseButton::Left;\nlet t = cfg.radio();").is_empty());
    }

    #[test]
    fn brand_rgba_and_from_hex_are_built_only_in_tokens() {
        assert_eq!(
            rules(".background(theme::color(Rgba::new(255, 0, 0, 255)))"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("let c = Rgba { r: x, g: y, b: z, a: w };"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("let c = Color::from_hex(\"ff0000\");"),
            [(1, COLOUR_LITERAL)]
        );
        assert_eq!(
            rules("let c = Color::from_hex(name);"),
            [(1, COLOUR_LITERAL)]
        );
        assert!(rules("fn color(c: Rgba) -> Color {\n}").is_empty());
    }
}
