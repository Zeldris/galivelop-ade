# 2026-12-05 · gw-orchestrate-dealer · pending · T4

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Chunk J2: the focus gaps left in the interface (welcome entries without outline, context menu not giving the focus back, tree focus and scroll keyed by position) and the closing pass over done-when 13 and 14.

## Alternatives

Tree rows keyed by index with the focus moved by hand after each refresh: more state for the same result. Keying only the virtual scroll view by workspace: its controller lives above it, so the whole list became a component keyed by root. Handling Escape and Tab only in the menu's global handler: Tab navigation would still move the focus on.

## Changed because

F5 with files added above the focused row left the focus on another file, so rows are keyed by path. Enter on a focused sidebar entry did not switch workspace, because its on_key_down replaced the key handler of on_press; fixed with a test. A focused row pushed out of sight by a refresh is unmounted and loses the focus. Strings, tokens and chamfer: nothing found outside strings.rs and the tokens. Size tests added for the welcome screen, the hidden tree and the widest tree in the smallest window.
