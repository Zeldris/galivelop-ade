# 2026-12-05 · gw-orchestrate-dealer · cdf727b · T4

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Window shortcuts (done-when 12, Q-96, Q-101) live in one module (`views/keyboard.rs`); refreshes asked during a scan
become one follow-up scan, so F5 and repeated focus events do not pile up git runs.

## Alternatives

A new scan per request, superseding the one in flight (the earlier behaviour): dropped because focus events can
repeat faster than a large repo is scanned.

## Changed because

Chunk J split in two: J1 (shortcuts and refresh) and J2 (focus fixes and the closing pass over 13 and 14).
