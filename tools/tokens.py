#!/usr/bin/env python3
"""Design tokens of Galivelop ADE: validate and generate the Rust file, and compare with the sibling repos.

Subcommands (python3 standard library only):

  generate  Validate design/tokens.json (every theme has the same keys, every colour is #rrggbb or #rrggbbaa, every
            leaf has $extensions.gvade.origen of portal, gvterm or ade), then write
            crates/gvade-core/src/tokens.rs. The output is deterministic: the same JSON gives the same bytes.
            Exit 0 on success, 1 when the JSON is invalid (each problem listed).
  compare   Read ../Portal-Galivelop/src/estilos/base.css and ../galivelop-terminal/scripts/build_themes.py (the
            sources of the inherited tokens, found next to this repo or in the directories given with --portal and
            --gvterm) and list each inherited token whose value differs from design/tokens.json. Every token of
            origin portal or gvterm is compared or named under "not compared".
            Exit 0 when equal, 1 when values differ, 2 when a source is missing (it is named). Run by hand: it is
            not part of the project's check, because the sibling repos are not always there.
"""

import argparse
import ast
import json
import re
import sys
from decimal import Decimal
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOKENS = ROOT / "design" / "tokens.json"
OUT = ROOT / "crates" / "gvade-core" / "src" / "tokens.rs"
ORIGINS = ("portal", "gvterm", "ade")
THEMES = ("oscuro", "claro")
HEX = re.compile(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$")
ANSI = [f"{p}{n}" for p in ("", "bright-") for n in
        ("black", "red", "green", "yellow", "blue", "magenta", "cyan", "white")]
SHADOW_KEYS = ["offsetX", "offsetY", "blur", "spread", "color"]


def is_leaf(node):
    return isinstance(node, dict) and "$value" in node


def leaves(node, path=()):
    """Yield (path, leaf) for every leaf below node, in file order."""
    if is_leaf(node):
        yield path, node
        return
    for key, child in node.items():
        if not key.startswith("$"):
            yield from leaves(child, path + (key,))


def group_type(root, path):
    """The $type that applies to a leaf: its own or the nearest group's."""
    node, found = root, root.get("$type")
    for key in path:
        node = node[key]
        found = node.get("$type", found)
    return found


def shape(node):
    """The key structure of a group, to compare themes."""
    if is_leaf(node):
        return "leaf"
    return {k: shape(v) for k, v in node.items() if not k.startswith("$")}


def validate(doc):
    errors = []
    color = doc.get("color")
    if not isinstance(color, dict):
        return ["missing group: color"]
    for path, node in leaves(doc):
        name = ".".join(path)
        origin = node.get("$extensions", {}).get("gvade", {}).get("origen")
        if origin not in ORIGINS:
            errors.append(f"{name}: $extensions.gvade.origen must be one of {', '.join(ORIGINS)}")
        kind = group_type(doc, path)
        value = node["$value"]
        if kind is None:
            errors.append(f"{name}: no $type on the leaf or its groups")
        elif kind == "color":
            if not (isinstance(value, str) and HEX.match(value)):
                errors.append(f"{name}: colour must be #rrggbb or #rrggbbaa, found {value!r}")
        elif kind == "shadow":
            if not isinstance(value, dict) or list(value) != SHADOW_KEYS:
                errors.append(f"{name}: shadow must have exactly {', '.join(SHADOW_KEYS)}, in that order")
            elif not (isinstance(value["color"], str) and HEX.match(value["color"])):
                errors.append(f"{name}: shadow colour must be #rrggbb or #rrggbbaa")
        elif kind == "dimension":
            if not (isinstance(value, str) and re.fullmatch(r"-?\d+(\.\d+)?(px|rem)", value)):
                errors.append(f"{name}: dimension must be <number>px or <number>rem, found {value!r}")
        elif kind == "duration":
            if not (isinstance(value, str) and re.fullmatch(r"\d+ms", value)):
                errors.append(f"{name}: duration must be <integer>ms, found {value!r}")
        elif kind == "fontFamily":
            if not (isinstance(value, list) and value and all(isinstance(v, str) for v in value)):
                errors.append(f"{name}: fontFamily must be a non-empty list of strings")
        elif kind == "fontWeight":
            if not (isinstance(value, list) and value and all(isinstance(v, int) for v in value)):
                errors.append(f"{name}: fontWeight must be a non-empty list of integers")
        else:
            errors.append(f"{name}: unknown $type {kind!r}")
    for theme in THEMES:
        if not isinstance(color.get(theme), dict):
            errors.append(f"missing theme: color.{theme}")
    if all(isinstance(color.get(t), dict) for t in THEMES):
        if shape(color["oscuro"]) != shape(color["claro"]):
            errors.append("themes differ: color.oscuro and color.claro must have the same keys")
        for theme in THEMES:
            ansi = color[theme].get("terminal", {}).get("ansi", {})
            if list(ansi) != ANSI:
                errors.append(f"color.{theme}.terminal.ansi must hold the 16 slots in order: " + ", ".join(ANSI))
    return errors


def snake(key):
    return key.replace("-", "_")


def camel(key):
    return "".join(part.capitalize() for part in key.split("-"))


def rgba(value):
    h = value[1:]
    if len(h) == 6:
        h += "ff"
    r, g, b, a = (h[i:i + 2].lower() for i in (0, 2, 4, 6))
    return f"Rgba::new(0x{r}, 0x{g}, 0x{b}, 0x{a})"


def number(dec):
    text = format(dec.normalize(), "f")
    return text if "." in text else text + ".0"


def px(value):
    """A dimension as pixels (rem at 16 px)."""
    if value.endswith("rem"):
        return number(Decimal(value[:-3]) * 16)
    return number(Decimal(value[:-2]))


def px_dec(value):
    return Decimal(value[:-3]) * 16 if value.endswith("rem") else Decimal(value[:-2])


def shadow(value):
    return ("Sombra { x: %s, y: %s, blur: %s, spread: %s, color: %s }" % (
        px(value["offsetX"]), px(value["offsetY"]), px(value["blur"]), px(value["spread"]), rgba(value["color"])))


def structs(node, name, out):
    """Emit the struct for a theme group and, first, those of its subgroups."""
    fields = []
    for key, child in node.items():
        if key.startswith("$"):
            continue
        if is_leaf(child):
            kind = "Sombra" if isinstance(child["$value"], dict) else "Rgba"
            fields.append((key, kind))
        elif key == "ansi":
            fields.append((key, "[Rgba; 16]"))
        else:
            sub = camel(key)
            structs(child, sub, out)
            fields.append((key, sub))
    derive = "#[derive(Clone, Copy, Debug, PartialEq)]"
    what = "a colour theme" if name == "Theme" else f"the `{name.lower()}` group of a theme"
    body = [f"/// The tokens of {what}.", derive, f"pub struct {name} {{"]
    body += [f"    pub {snake(k)}: {t}," for k, t in fields]
    body.append("}")
    out.append("\n".join(body))


def value_of(node):
    if isinstance(node["$value"], dict):
        return shadow(node["$value"])
    return rgba(node["$value"])


def init(node, indent):
    pad = " " * indent
    lines = []
    for key, child in node.items():
        if key.startswith("$"):
            continue
        if is_leaf(child):
            lines.append(f"{pad}{snake(key)}: {value_of(child)},")
        elif key == "ansi":
            lines.append(f"{pad}ansi: [")
            lines += [f"{pad}    {rgba(child[slot]['$value'])}," for slot in ANSI]
            lines.append(f"{pad}],")
        else:
            lines.append(f"{pad}{snake(key)}: {camel(key)} {{")
            lines += init(child, indent + 4)
            lines.append(f"{pad}}},")
    return lines


def generate_text(doc):
    color = doc["color"]
    out = []
    out.append("""\
// Generated by tools/tokens.py from design/tokens.json; do not edit.
//! The brand tokens of Galivelop ADE: colours, sizes, fonts. No UI dependency.
//!
//! Rust names are the token names in snake case: the brand vocabulary shared with the Portal and GVTerm.""")
    out.append("""\
/// An sRGB colour with alpha, four bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// A drop shadow in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sombra {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
}""")
    structs(color["oscuro"], "Theme", out)  # subgroup structs first, Theme last
    for theme in THEMES:
        lines = [f"pub const {theme.upper()}: Theme = Theme {{"]
        lines += init(color[theme], 4)
        lines.append("};")
        out.append("/// The %s theme.\n" % theme + "\n".join(lines))
    top = []
    for key, child in color.items():
        if key.startswith("$") or key in THEMES:
            continue
        if is_leaf(child):
            top.append(f"pub const {snake(key).upper()}: Rgba = {rgba(child['$value'])};")
        else:
            for sub, leaf_ in child.items():
                if is_leaf(leaf_):
                    top.append(f"pub const {snake(key).upper()}_{snake(sub).upper()}: Rgba = {rgba(leaf_['$value'])};")
    out.append("\n".join(top))
    sizes = []
    for key, child in doc["space"].items():
        if is_leaf(child):
            sizes.append(f"pub const {snake(key).upper()}: f32 = {px(child['$value'])};")
    for group in ("espacio", "letra"):
        for key, child in doc[group].items():
            if is_leaf(child):
                sizes.append(f"pub const {group.upper()}_{snake(key).upper()}: f32 = {px(child['$value'])};")
    out.append("\n".join(sizes))
    out.append("pub const DURACION_TRANSICION_MS: u32 = %s;" % doc["duracion"]["transicion"]["$value"][:-2])
    fonts = []
    for key, child in doc["font"]["family"].items():
        if is_leaf(child):
            names = ", ".join(json.dumps(v) for v in child["$value"])
            fonts.append(f"pub const FUENTE_{snake(key).upper()}: &[&str] = &[{names}];")
    for key, child in doc["font"]["weight"].items():
        if is_leaf(child):
            fonts.append(f"pub const PESO_{snake(key).upper()}: &[u16] = &[{', '.join(map(str, child['$value']))}];")
    out.append("\n".join(fonts))
    return "\n\n".join(out) + "\n"


def load():
    return json.loads(TOKENS.read_text(encoding="utf-8"))


def cmd_generate(_args):
    doc = load()
    errors = validate(doc)
    if errors:
        print("design/tokens.json is invalid:", file=sys.stderr)
        for e in errors:
            print(f"  {e}", file=sys.stderr)
        return 1
    OUT.write_text(generate_text(doc), encoding="utf-8")
    print(f"wrote {OUT.relative_to(ROOT)}")
    return 0


# --- compare -----------------------------------------------------------------------------------------------------

def css_blocks(css):
    """Variables of :root (shared), the light block and the dark block of the Portal's base.css."""
    blocks = {}
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    for match in re.finditer(r"([^{}]+)\{([^{}]*)\}", css):
        selector, body = match.group(1).strip(), match.group(2)
        if re.fullmatch(r":root", selector) or "data-tema='claro'" in selector:
            key = "claro" if "claro" in selector else "root"
        elif "data-tema='oscuro'" in selector:
            key = "oscuro"
        else:
            continue
        variables = blocks.setdefault(key, {})
        for var in re.finditer(r"(--[\w-]+)\s*:\s*([^;]+);", body):
            variables.setdefault(var.group(1), var.group(2).strip())
    return blocks


def resolve(blocks, theme, name, depth=0):
    value = blocks[theme].get(name, blocks["root"].get(name))
    if value is None:
        return None
    value = re.sub(r"/\*.*?\*/", "", value).strip()
    ref = re.fullmatch(r"var\((--[\w-]+)\)", value)
    if ref and depth < 8:
        return resolve(blocks, theme, ref.group(1), depth + 1)
    return value


def css_color(value):
    if value is None:
        return None
    if HEX.match(value):
        return value.lower()
    m = re.fullmatch(r"rgb\(\s*(\d+)\s+(\d+)\s+(\d+)\s*(?:/\s*([\d.]+)\s*)?\)", value)
    if m:
        r, g, b = (int(m.group(i)) for i in (1, 2, 3))
        a = 255 if m.group(4) is None else int(Decimal(m.group(4)) * 255 + Decimal("0.5"))
        return f"#{r:02x}{g:02x}{b:02x}" + ("" if a == 255 else f"{a:02x}")
    return value


def css_shadow(value):
    m = re.fullmatch(r"(-?\d+)(?:px)? (-?\d+)(?:px)? (-?\d+)(?:px)? (-?\d+)(?:px)? (rgb\([^)]*\))", value or "")
    if not m:
        return value
    return (*(Decimal(m.group(i)) for i in (1, 2, 3, 4)), css_color(m.group(5)))


def css_px(value):
    """A CSS length in px or rem (at 16 px) as Decimal pixels; the text itself when it is neither."""
    m = re.fullmatch(r"(-?[\d.]+)(px|rem)", value or "")
    if not m:
        return value
    return Decimal(m.group(1)) * (16 if m.group(2) == "rem" else 1)


def css_font_list(value):
    """A CSS font-family list as a list of names, quotes dropped."""
    if value is None:
        return None
    return [part.strip().strip("'\"") for part in value.split(",")]


def norm(value):
    return value.lower() if isinstance(value, str) else value


def python_assignments(path, names):
    tree = ast.parse(path.read_text(encoding="utf-8"))
    found = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            if node.targets[0].id in names:
                found[node.targets[0].id] = ast.literal_eval(node.value)
    return found


def gvterm_theme(consts, mode):
    """The same arithmetic as build_themes.theme(): the 16 slots and the special colours."""
    tones, neutrals = consts["TONES"][mode], consts["NEUTRALS"][mode]
    black, bright_black, white, bright_white = (tones[k] for k in neutrals)
    hues = [tones[k] for k in ("magenta", "verde", "ambar", "indigo", "magenta", "celeste")]
    return {
        "ansi": [black, *hues, white, bright_black, *hues, bright_white],
        "background": tones["fondo"], "foreground": tones["tinta"], "cursor": consts["CURSOR"],
        "cursor-text": tones["fondo"], "selection-background": tones["filete"], "selection-text": tones["tinta"],
        "esperando": tones["ambar"],
    }


def cmd_compare(args):
    portal_css = Path(args.portal) / "src" / "estilos" / "base.css"
    gv_script = Path(args.gvterm) / "scripts" / "build_themes.py"
    missing = [str(p) for p in (portal_css, gv_script) if not p.is_file()]
    if missing:
        for p in missing:
            print(f"source missing: {p}", file=sys.stderr)
        return 2
    doc = load()
    blocks = css_blocks(portal_css.read_text(encoding="utf-8"))
    consts = python_assignments(gv_script, {"TONES", "NEUTRALS", "CURSOR"})
    diffs, checked = [], set()

    def check(label, mine, theirs, source):
        checked.add(label)
        if norm(mine) != norm(theirs):
            diffs.append(f"{label}: ade {mine} vs {source} {theirs}")

    pairs = {  # token -> Portal CSS variable
        "fondo": "--fondo", "superficie": "--superficie", "superficie-2": "--superficie-2", "filete": "--filete",
        "borde-campo": "--borde-campo", "tinta": "--tinta", "tinta-2": "--tinta-2", "texto-3": "--texto-3",
        "alga": "--alga", "peligro": "--peligro", "ok-texto": "--ok-texto",
    }
    estado = {"inactivo": "--texto-3", "fallido": "--peligro", "hecho": "--ok-texto", "cancelado": "--texto-3"}
    for theme in THEMES:
        group = doc["color"][theme]
        for key, var in pairs.items():
            check(f"color.{theme}.{key}", group[key]["$value"], css_color(resolve(blocks, theme, var)), "portal")
        for key, var in estado.items():
            check(f"color.{theme}.estado.{key}", group["estado"][key]["$value"],
                  css_color(resolve(blocks, theme, var)), "portal")
        working = "--celeste" if theme == "oscuro" else "--celeste-hondo"
        check(f"color.{theme}.estado.trabajando", group["estado"]["trabajando"]["$value"],
              css_color(resolve(blocks, theme, working)), "portal")
        s = group["sombra"]["$value"]
        mine = (px_dec(s["offsetX"]), px_dec(s["offsetY"]), px_dec(s["blur"]), px_dec(s["spread"]), s["color"])
        theirs = css_shadow(resolve(blocks, theme, "--sombra"))
        check(f"color.{theme}.sombra", mine, theirs, "portal")
        mode = "dark" if theme == "oscuro" else "light"
        gv = gvterm_theme(consts, mode)
        terminal = group["terminal"]
        for i, slot in enumerate(ANSI):
            check(f"color.{theme}.terminal.ansi.{slot}", terminal["ansi"][slot]["$value"], gv["ansi"][i], "gvterm")
        for key in ("background", "foreground", "cursor", "cursor-text", "selection-background", "selection-text"):
            check(f"color.{theme}.terminal.{key}", terminal[key]["$value"], gv[key], "gvterm")
        check(f"color.{theme}.estado.esperando", group["estado"]["esperando"]["$value"], gv["esperando"], "gvterm")
    check("color.blanco", doc["color"]["blanco"]["$value"], css_color(resolve(blocks, "claro", "--blanco")), "portal")
    space = {"chaflan": "--chaflan", "chaflan-pequeno": "--chaflan-pequeno", "reticula": "--reticula-paso"}
    for key, var in space.items():
        check(f"space.{key}", px_dec(doc["space"][key]["$value"]), css_px(resolve(blocks, "claro", var)), "portal")
    for group in ("espacio", "letra"):
        for key, node in doc[group].items():
            if is_leaf(node):
                check(f"{group}.{key}", px_dec(node["$value"]), css_px(resolve(blocks, "claro", f"--{group}-{key}")),
                      "portal")
    for key, node in doc["font"]["family"].items():
        if is_leaf(node):
            check(f"font.family.{key}", node["$value"], css_font_list(resolve(blocks, "claro", f"--fuente-{key}")),
                  "portal")
    transition = (resolve(blocks, "claro", "--transicion") or "").split()
    check("duracion.transicion", doc["duracion"]["transicion"]["$value"], transition[0] if transition else None,
          "portal")
    not_compared = [".".join(path) for path, node in leaves(doc)
                    if node.get("$extensions", {}).get("gvade", {}).get("origen") in ("portal", "gvterm")
                    and ".".join(path) not in checked]
    if diffs:
        print(f"{len(diffs)} of {len(checked)} inherited tokens differ:")
        for d in diffs:
            print(f"  {d}")
        if not_compared:
            print("not compared: " + ", ".join(not_compared))
        return 1
    print(f"equal: {len(checked)} inherited tokens match the Portal's base.css and GVTerm's build_themes.py")
    if not_compared:
        print("not compared: " + ", ".join(not_compared))
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("generate", help="validate design/tokens.json and write crates/gvade-core/src/tokens.rs")
    comp = sub.add_parser("compare", help="compare the inherited tokens with the Portal and GVTerm sources")
    comp.add_argument("--portal", default=str(ROOT.parent / "Portal-Galivelop"), help="path of the Portal repo")
    comp.add_argument("--gvterm", default=str(ROOT.parent / "galivelop-terminal"), help="path of the GVTerm repo")
    args = parser.parse_args()
    return {"generate": cmd_generate, "compare": cmd_compare}[args.command](args)


if __name__ == "__main__":
    sys.exit(main())
