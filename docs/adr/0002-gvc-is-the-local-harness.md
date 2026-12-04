# gvc is the local harness; the ADE has no tool loop

Local and API models are driven by `gvc` (galivelop-code, from galivelop-developer) over ACP; the ADE itself never
runs a model's tool loop. `gvc` already holds the measured model catalogue, the edit formats that work with small local
models, the permission layers and the bench suite; a second harness inside the ADE would split that knowledge and its
tests. What the ADE needs from it (an ACP mode, an OpenAI-compatible engine for APIs) is asked of galivelop-developer
and planned in the ADE's roadmap. Until then, API models are reached through agents that support them, and there is
no plain chat without tools.

## Consequences

- The ADE's local-model features follow `gvc`'s releases; its 0.2 depends on `gvc`'s ACP mode.
- Bugs in edits, tools or prompts with local models are fixed in galivelop-developer, not here.
