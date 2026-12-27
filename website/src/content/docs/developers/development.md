---
title: Develop Nerve
description: Set up the repository, run a development instance, and validate changes.
sidebar:
  order: 8
---

Requirements: rustup (the repository's `rust-toolchain.toml` installs the pinned toolchain), Node.js 24+ and pnpm 11.28.10. Every repository command is `cargo xtask <command>`; run `cargo xtask` for the list.

```sh
git clone https://github.com/ThilinaTLM/nerve.git
cd nerve
pnpm install
cargo xtask dev --slot 2
```

## Development commands

```sh
cargo xtask dev --slot 2       # desktop client with the slot's daemon
cargo xtask server --slot 2    # the slot's daemon only
cargo xtask web --slot 2       # the slot's daemon and browser client
cargo xtask lab                # UI mocks
cargo xtask storage copy --slot 2   # stopped ~/.nerve -> unused slot 2
cargo xtask js build           # the files the server runs with Node
cargo xtask fix --base HEAD    # format and lint fixes for what changed
cargo xtask check --base HEAD  # format, Clippy, policies and type checks
cargo xtask test --base HEAD   # tests of the changed crates and their dependents
```

Slot `N` uses `local/slots/N/home` (default slot 1), HTTP `43967 + 2*(N-1)` and HTTPS the next port. It never uses `~/.nerve`.

For real-data testing, stop the production daemon, run `cargo xtask storage copy --slot 2`, then `cargo xtask dev --slot 2`. `--from <home>` copies another home. Copies require an unused destination. Copied credentials and project paths can still reach real services and files; storage isolation is not a sandbox.

For the public site:

```sh
pnpm --filter @nervekit/website dev
pnpm --filter @nervekit/website check
pnpm --filter @nervekit/website build
```

See [Contributing](https://github.com/ThilinaTLM/nerve/blob/main/CONTRIBUTING.md) for validation and ownership rules.

## Next steps

- [Package responsibilities](/developers/packages/)
- [Code quality and architecture checks](/developers/code-quality/)
- [Contributing](/developers/contributing/)
