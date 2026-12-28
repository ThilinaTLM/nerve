---
title: Package responsibilities
description: Learn the dependency boundaries and ownership model.
sidebar:
  order: 2
---

The server and the clients are Rust crates under `crates/`. JavaScript lives beside the crate that uses it; `packages/` holds what is published to npm.

## Rust crates

- `nerve-contracts` — wire, domain and stored shapes; the source of truth for Protocol v1.
- `nerve-protocol`, `nerve-client` — codec, sessions, subscriptions and replay; the protocol client and daemon discovery.
- `nerve-storage` — the home: layout, locks, secrets, database and migrations.
- `nerve-files`, `nerve-git`, `nerve-media`, `nerve-net`, `nerve-process`, `nerve-sandbox` — operating system primitives.
- `nerve-core` — conversations and the agent runtime.
- `nerve-config` — settings, profiles, trust, permissions, skills and the system prompt.
- `nerve-pi` — the model library sidecar, credentials and accounts.
- `nerve-tools`, `nerve-extensions` — tools and permission policy; extensions, MCP and `quick_script`.
- `nerve-workspace`, `nerve-server` — the services behind the panels, and the daemon that composes everything.
- `nerve-ui`, `nerve-app`, `nerve-desktop`, `nerve-web`, `nerve-web-serve` — design system, client, desktop program and browser build.

## JavaScript

- `packages/extension-api`, `packages/extension-sdk` — published for extension authors.
- `crates/nerve-pi/sidecar`, `crates/nerve-storage/migrator` — run by the server.
- `packages/launcher` — `npx @nervekit/desktop`, `server` and `web`.
- `website/` — the public site.

`cargo xtask check policies` enforces the allowed edges between crates. Backend crates reach each other mostly through traits that `nerve-server` implements. The [codebase architecture](https://github.com/ThilinaTLM/nerve/blob/main/docs/architecture/codebase.md) has the diagram.

## Next steps

- [Development setup](/developers/development/)
- [Extension model](/developers/extensions/)
