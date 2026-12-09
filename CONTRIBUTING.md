# Contributing

Galivelop ADE is in early development and the design is still moving, so please **open an issue before sending a pull
request** for anything beyond a small fix.

## Language

Everything public is written in **English**: issues, pull requests, release notes, the changelog and the README.
Spanish is welcome as a secondary language where it helps. Code, identifiers and the notes under `docs/` are in
English too.

## Building and checking

See [`docs/build.md`](docs/build.md). A change must pass:

```
bash tools/cargo.sh fmt --all --check
bash tools/cargo.sh clippy --workspace --all-targets --locked -- -D warnings
bash tools/cargo.sh test --workspace --locked
```

CI runs at least these checks on Linux and Windows for every pull request.

## Branches

Work happens on a branch, goes by pull request into `version/<x.y.z>`, and a version reaches `main` by pull request
when it ships. Send your pull request against the `version/*` branch the maintainers name in the issue.

## Commits and pull requests

- The first line says what changes. Reference the task id (for example `T9`) when there is one.
- Keep a pull request to one change, with its tests.
- Tests that expect a failure must check the reason, not only that it failed.

By contributing you agree that your work is released under the [MIT licence](LICENSE).
