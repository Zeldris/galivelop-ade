# Claude only by API key or the unmodified official CLI

The ADE uses Claude models in two ways only: with the person's own Anthropic API key, or by driving the official
Claude Code CLI, unmodified, which handles its own login. The ADE never reads, stores or forwards a Claude
subscription's credentials. Anthropic's terms allow third-party products to use Claude through API keys and keep
subscription use to Anthropic's own clients; this keeps the ADE inside them.
