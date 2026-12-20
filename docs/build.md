# Building galivelop-ade

The workspace is Rust (ADR [0006](adr/0006-rust-and-freya.md)): `crates/gvade-core` (no UI) and `crates/gvade`
(Freya 0.5.4). The toolchain is pinned in `rust-toolchain.toml` (1.100.1, with rustfmt and clippy); rustup installs it
on first use. Every command uses `--locked`.

## Linux

Install rustup, `pkg-config`, a C compiler and the development packages of fontconfig, freetype, libxkbcommon, Wayland
and X11, plus Mesa (OpenGL/EGL). The names CI installs on Ubuntu are in `ciInstall` of `.claude/gw.json`; they are Ubuntu 24.04's names (ubuntu-latest), checked 2026-12-04: if ubuntu-latest moves, recheck them. Then:

```
bash tools/cargo.sh build -p gvade          # or: cargo build -p gvade
bash tools/cargo.sh run -p gvade
bash tools/cargo.sh test --workspace --locked
```

`tools/cargo.sh` runs `cargo` on the host when it has cargo and a C linker (`cc`), and otherwise inside the `gvade-build` box (below).
A `test` run gets its own `TMPDIR` under `~/.cache` (`gvade-test.*`), removed on exit, because `/tmp` may have a
per-user quota; a killed run can leave one behind, safe to delete.

## Interface language

The interface follows the system language: `LC_ALL`, then `LC_MESSAGES`, then `LANG` (the system locale on Windows).
A value that starts with `es` gives Spanish; anything else gives English. To try it: `LC_ALL=es_ES.UTF-8 bash tools/cargo.sh run -p gvade`.

## Steam Deck (SteamOS)

SteamOS is read-only and has no Rust, so the build runs in a distrobox box named `gvade-build`:

```
distrobox create --name gvade-build --image docker.io/library/archlinux:latest
distrobox enter gvade-build
# inside the box:
sudo pacman -Syu --needed base-devel git clang pkgconf fontconfig freetype2 libxkbcommon mesa \
    vulkan-intel vulkan-radeon ttf-dejavu rustup
rustup default stable      # the first cargo run in the repo installs the version pinned in rust-toolchain.toml
```

The box that produced the T1 and T2 figures also had gtk3 and webkit2gtk-4.1 (from the Tauri spike); Freya does not
need them. The spikes needed no other package. `tools/cargo.sh` finds the box by name and runs `cargo` in it, from the
current directory (rustup is in `~/.cargo/bin` of the box):

```
bash tools/cargo.sh build --release --locked -p gvade
bash tools/cargo.sh run -p gvade
```

Run the window from inside the box (`distrobox enter gvade-build`): it uses the box's Mesa and shares the host's display.

**Box binaries do not run on the SteamOS host.** The box is Arch with glibc 2.44; SteamOS has 2.43, so a binary linked in
the box fails to start outside it. Binaries meant to run on the host come from CI, not from the box.

## Windows

Install rustup and the Visual Studio Build Tools (MSVC, "Desktop development with C++"), then run the same `cargo`
commands in PowerShell. Untested by hand: it is pending the Windows machine (Q-48). The `Windows` workflow
(`.github/workflows/windows.yml`) runs fmt, clippy and the tests on every pull request.

## Check

`bash .claude/gw/scripts/check.sh` runs the project's check, which includes `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` through
`tools/cargo.sh`.

The worktree where `pre-push` checks a commit other than the current clean tree builds in `target/pre-push` of the main
checkout, apart from `target/debug`. A push of the current commit with a clean tree is checked in the main checkout
itself: build nothing there meanwhile.

`target/` grows without bound: each change gives the workspace crates a new build-script dir (153 for `gvade`, 42 GB,
by T16) and `target/pre-push` adds its own copy. At each task close run `bash tools/prune-target.sh`: it removes
`target/pre-push` and the `gvade`/`gvade-core` build-script dirs older than today.

## Releases

Push a tag `v*` (for example `git tag v0.1.0 && git push origin v0.1.0`). `.github/workflows/release.yml` runs the full
check, builds `gvade` in release mode on `ubuntu-22.04` and `windows-latest`, fails if a binary is over 50 MB, and leaves
a **draft** release with `gvade-<tag>-x86_64-linux.tar.gz`, `gvade-<tag>-x86_64-windows.zip` and `SHA256SUMS`.
Publishing the draft is the person's step. Linux is built on ubuntu-22.04 (glibc 2.35) so the binary also runs on
SteamOS; the `gvade-build` box links against a newer glibc and its binary does not.

## Measuring

`python3 tools/measure.py size <bin>` prints the binary size and exits 1 over 50 MB. `python3 tools/measure.py idle <bin>
[--runs 5] [--idle 30] [--wayland-display NAME]` starts the binary with a throwaway `HOME`, reads the median PSS/RSS
from `/proc/<pid>/smaps_rollup` and exits 1 over 180 MB (Linux only; run it on the Steam Deck, not in CI). Limits use
decimal MB, as ADR 0006 does.
