# GitHub is reached only through the person's `gh`

Everything the ADE does on GitHub (login, pull requests, checks) runs the GitHub CLI as a child process. The ADE has no
HTTP client for GitHub, never asks `gh` for its token and never reads, stores or logs one: `gh` signs the person in with
GitHub's device flow and keeps the token in the system keyring. Without `gh` the GitHub views say how to install it and
the rest of the ADE works the same (Q-306, Q-307, Q-319, T12).

## Considered options

- **Own device flow, HTTPS client and keyring from the start.** Rejected for `0.1`: it needs an OAuth app registered
  by the person and three more dependencies, to serve only people without `gh`. It is T45, after T13 brings the keyring.
- **A pasted personal access token.** Rejected: it hands the ADE a secret it has no need to hold.

## Consequences

- The ADE depends on `gh`'s JSON output; a `gh` too old for a flag it uses gets a message asking to update it.
- What `gh` finds in its environment (`GH_TOKEN`, `GITHUB_TOKEN`) wins over a login; the ADE says so instead of hiding it.
- Only `github.com` through the `origin` remote; other hosts are out (Q-308).
- The workflow's scripts (`ci-status.py`, the merge guard) use the same `gh` login, so the ADE and the guards see the
  same GitHub.
