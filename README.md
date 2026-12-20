# Galivelop ADE

[Español](README.es.md)

A light, local-first **agentic development environment** (ADE) for the desktop. It puts agent CLIs, APIs and local
models in one interface of its own, next to your repos, diffs, git and GitHub.

> **Status: early development, no release yet.** The design is closed and the shell is being built. Nothing here is
> installable or stable. The version `0.1` work is on the
> [`version/0.1.0`](https://github.com/Zeldris/galivelop-ade/tree/version/0.1.0) branch and reaches `main` when that
> version ships.

## What it is for

- Open any git repository and see where its workflow stands: branch, task, next step, check and open questions.
- Work with one agent session per git worktree and branch, started and cleaned up by the app.
- Keep control of what agents do: approvals, rules and guards that behave the same whatever agent runs.
- Review the changes of a session as a diff, then accept, reject and commit them.
- Later: local models through `gvc` with a shared GPU, and the rest of what GitHub offers for daily work.

Every agent is reached through one internal model, the [Agent Client Protocol](https://agentclientprotocol.com)
([ADR 0001](docs/adr/0001-acp-as-the-agent-model.md)), so a new agent costs an adapter, not a new set of panels.

## Stack

Rust (edition 2024) with [Freya](https://freyaui.dev) 0.5.4 over a UI-free core
([ADR 0006](docs/adr/0006-rust-and-freya.md)). Targets Linux (including the Steam Deck) and Windows, with an idle
memory budget of 180 MB.

## Building

```
bash tools/cargo.sh build -p gvade
bash tools/cargo.sh run -p gvade
bash tools/cargo.sh test --workspace --locked
```

Requirements, the Steam Deck box and Windows notes are in [`docs/build.md`](docs/build.md).

## Roadmap

Versions and tasks are in [`docs/roadmap.md`](docs/roadmap.md): `0.1` shell, `0.2` local models, `0.3` GitHub,
`0.4` ecosystem. Changes are listed in [`CHANGELOG.md`](CHANGELOG.md).

## Contributing and security

See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`SECURITY.md`](SECURITY.md).

## Licence

[MIT](LICENSE). Third-party credits are in [`CREDITS.md`](CREDITS.md).

The ADE makes no network calls of its own: nothing is sent home, and `git` and `gh` run only when you ask.
