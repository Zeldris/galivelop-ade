//! Brand check (docs/marca.md): code under `crates/` draws only with the tokens.
//!
//! `scan` is a pure function from source text to the rules it breaks; `crates_obey_the_brand` runs it over the real
//! tree, except `tokens.rs` (the generated file, where the values live) and this file (whose snippets name the
//! forbidden things on purpose). Comment-only lines are not scanned; a trailing comment is. A violation is exempt
//! when the line above is `// brand: allowed, <reason>` with a non-empty reason.

use std::fs;
use std::path::{Path, PathBuf};

const HEX_COLOUR: &str = "hex-colour";
const COLOUR_LITERAL: &str = "colour-literal";
const COLOUR_CONSTANT: &str = "colour-constant";
const CSS_COLOUR: &str = "css-colour-function";
const BLUR: &str = "blur";
const BACKDROP_BLUR: &str = "backdrop-blur";
const GRADIENT: &str = "gradient";
const CORNER_RADIUS: &str = "corner-radius";
const SHADOW: &str = "shadow-not-from-sombra";

/// Freya constructors that build a colour from numbers (freya-core 0.5.4, `style/color.rs`).
const COLOUR_CONSTRUCTORS: &[&str] = &[
    "from_rgb(",
    "from_argb(",
    "from_af32rgb(",
    "from_hsv(",
    "from_hex(",
    "Color::new(",
    "Color::from(",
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

/// From `start` to the end of the statement or of the enclosing call, whichever comes first.
fn statement(text: &str, start: usize) -> &str {
    let mut depth = 0i32;
    for (i, c) in text[start..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth < 0 {
                    return &text[start..start + i];
                }
            }
            ';' if depth == 0 => return &text[start..start + i],
            _ => {}
        }
    }
    &text[start..]
}

/// Whether the arguments hold a number literal (a digit that is not part of a name or a tuple field like `c.0`).
fn has_number_literal(args: &str) -> bool {
    let chars: Vec<char> = args.chars().collect();
    chars.iter().enumerate().any(|(i, c)| {
        c.is_ascii_digit() && !(i > 0 && (is_ident(chars[i - 1]) || chars[i - 1] == '.'))
    })
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` (also as an integer literal, `0xrrggbb` or `0xrrggbbaa`), not followed
/// by another identifier character.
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
        let digits = line[at + 2..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        let next = line[at + 2 + digits..].chars().next();
        !glued && matches!(digits, 6 | 8) && !next.is_some_and(is_ident)
    });
    css || integer
}

/// A number literal with an optional suffix: `255`, `0x1f`, `0.5`, `255u8`, `1.`, `1_000`.
fn is_number_literal(item: &str) -> bool {
    item.chars().next().is_some_and(|c| c.is_ascii_digit())
        && item.chars().all(|c| is_ident(c) || c == '.')
}

/// Whether the parenthesis at `open` starts a tuple (not glued to a name: that is a call) of 3 or 4 number literals.
fn is_literal_tuple(text: &str, open: usize) -> bool {
    if text[..open].chars().next_back().is_some_and(is_ident) {
        return false;
    }
    let args = paren_args(text, open);
    if args.contains(['(', '[', '{']) {
        return false;
    }
    let mut items: Vec<&str> = args.split(',').map(str::trim).collect();
    if items.last() == Some(&"") {
        items.pop();
    }
    matches!(items.len(), 3 | 4) && items.iter().all(|i| is_number_literal(i))
}

/// A shadow or blur argument is from the token only when it names `sombra` and holds no number literal.
fn from_sombra(text: &str) -> bool {
    text.contains("sombra") && !has_number_literal(text)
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

    for (i, line) in lines.iter().enumerate() {
        if has_hex_colour(line) {
            add(starts[i], HEX_COLOUR);
        }
    }
    for at in find_all(source, "(", false) {
        if is_literal_tuple(source, at) {
            add(at, COLOUR_LITERAL);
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
    for needle in CSS_FUNCTIONS {
        for at in find_all(source, needle, true) {
            if inside_string(source, at) {
                add(at, CSS_COLOUR);
            }
        }
    }
    for at in find_all(source, ".blur(", false) {
        if !from_sombra(paren_args(source, at + 5)) {
            add(at, BLUR);
        }
    }
    for at in find_all(source, "backdrop_blur", false) {
        add(at, BACKDROP_BLUR);
    }
    for needle in GRADIENTS {
        for at in find_all(source, needle, true) {
            add(at, GRADIENT);
        }
    }
    for needle in ["corner_radius", "CornerRadius"] {
        for at in find_all(source, needle, true) {
            add(at, CORNER_RADIUS);
        }
    }
    for at in find_all(source, ".shadow(", false) {
        if !from_sombra(paren_args(source, at + 7)) {
            add(at, SHADOW);
        }
    }
    for needle in ["Shadow::", "text_shadow("] {
        for at in find_all(source, needle, true) {
            if !from_sombra(statement(source, at)) {
                add(at, SHADOW);
            }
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
        assert!(rules("let mask = 0xdeadbeefu32;").is_empty());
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
        assert!(
            rules("let s = Shadow::new()\n    .y(t.sombra.y)\n    .blur(t.sombra.blur);")
                .is_empty()
        );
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
