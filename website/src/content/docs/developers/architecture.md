---
title: Architecture overview
description: Understand Nerve's desktop, browser, daemon, runtime, storage, and protocol boundaries.
sidebar:
  order: 1
---

Nerve is a server written in Rust with a native desktop client and a browser client. The diagrams on this page are generated from the editable sources in the website package's [`diagrams/`](https://github.com/ThilinaTLM/nerve/tree/main/website/diagrams) directory.

## System context

The desktop app uses or starts a local daemon, or connects to a remote one. The browser client talks to its daemon over authenticated HTTP and Nerve Protocol v1 WebSocket. The daemon owns the agent runtime, persistence, tools, model access, and external resource boundaries.

<figure>
  <img src="/diagrams/01-system-context.svg" alt="System context diagram showing the user, the desktop app, the browser client, the daemon, NERVE_HOME, the Node model sidecar, model providers, and project resources." loading="lazy" />
  <figcaption>System context: the daemon is the application boundary.</figcaption>
</figure>

## Runtime and daemon ownership

The desktop app uses one of three daemons:

1. a healthy local daemon that already runs (not owned);
2. a local child that it starts and supervises (owned);
3. a configured remote daemon (not owned).

Quit stops only the owned child.

<figure>
  <img src="/diagrams/03-desktop-runtime.svg" alt="Desktop runtime diagram showing the desktop app, the browser client, an owned or existing local daemon, a remote daemon, the Node child processes, NERVE_HOME, and external services." loading="lazy" />
  <figcaption>Desktop runtime: only a daemon the app started is restarted and stopped by it.</figcaption>
</figure>

The server listens before it opens storage, so clients can show the progress and failures of a data upgrade.

<figure>
  <img src="/diagrams/05-desktop-startup.svg" alt="Sequence diagram showing daemon selection, home lock, data migration, database opening, client connection, supervision, and shutdown." loading="lazy" />
  <figcaption>Startup and shutdown.</figcaption>
</figure>

## Crate boundaries

The daemon is `nerve-server`, composed from the backend crates; the clients are `nerve-app` with its desktop and browser programs; `nerve-contracts` and `nerve-protocol` are what both share. See [package responsibilities](/developers/packages/) for the ownership map and [contributing](/developers/contributing/) for repository rules.

## State and external boundaries

`NERVE_HOME` keeps canonical conversation records and durable event streams in SQLite. Complete tool results that exceed the agent preview contract use private owner-scoped files beneath `data/conversations/`; SQLite records retain their projections, ownership, and integrity references. See [persistence and security boundaries](/developers/persistence-security/) for storage, secrets, authentication, and migration details.

The server reaches project files and processes locally. Model providers, OAuth, voice transcription and speech, extension services (web search, Atlassian, a Kroki diagram server, image generation), and Git remotes are explicit external paths. [Platform reliability](/developers/platform-reliability/) documents the native filesystem, process, and desktop-state rules behind those boundaries.

## Protocol recovery

Nerve Protocol uses typed RPC plus per-stream cursors, replay, snapshots, and resynchronization. It has no wire-level acknowledgement window; cursor advancement happens after reducers successfully process events. Durable events and transient notifications have different delivery guarantees. [Tool output lifecycle](/developers/tool-output-lifecycle/) explains the same distinction for tool execution and live output.

## Next steps

- [Package responsibilities](/developers/packages/)
- [Harness and conversation runtime](/developers/harness/)
- [Tools and approval policy](/developers/tools-policy/)
- [Protocol overview](/developers/protocol/)
