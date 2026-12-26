# Rust migration

**Status:** Planning · **Labels:** architecture, server, native

> Rewrite Nerve's backend in Rust in one project, then remove the TypeScript server, the Svelte app and the Electron app. Afterwards Cargo manages the repository, and TypeScript remains only where Rust cannot do the job. Behaviour stays the same, including the workarounds and past decisions in today's code.

This directory is the authority for the implementation. When it disagrees with a conversation, an older document or an agent's own idea, it wins; when it disagrees with today's code about behaviour, the code wins and the document is corrected in the same change.

## Documents

| Document                           | Read it for                                                              |
| ---------------------------------- | ------------------------------------------------------------------------ |
| This file                          | Decisions, architecture, phases, rules for everyone                      |
| [foundation.md](foundation.md)     | Phase 0: workspace, shared crates, conventions, interfaces between areas |
| [interfaces.md](interfaces.md)     | Traits between areas, ownership, who writes which data                   |
| [couplings.md](couplings.md)       | Effects of one service on another that no single area sees               |
| [verification.md](verification.md) | How parity is proven, test homes and models, final sign-off              |
| [execution.md](execution.md)       | Order of work, worktrees, what each agent gets and returns               |
| [areas/](areas/)                   | One plan per area: behaviour inventory, design, work packages            |

| Area                                                            | Owns                                                                                                    |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| [01 Contracts and protocol](areas/01-contracts-protocol.md)     | `nerve-contracts`, `nerve-protocol`, moving clients to them                                             |
| [02 Server shell](areas/02-server-shell.md)                     | `nerve-server`: startup, lifecycle, HTTP, WebSocket, access, TLS, tunnel, diagnostics                   |
| [03 Storage and migrations](areas/03-storage-migrations.md)     | `nerve-storage`: home layout, locks, atomic files, secrets, SQLite, home migrations                     |
| [04 Configuration](areas/04-configuration.md)                   | `nerve-config`: scoped settings, profiles, trust, permission configuration, skills, system prompt       |
| [05 Conversation engine](areas/05-conversation-engine.md)       | `nerve-core`: history, agent loop, context, compaction, tool-call lifecycle, sub-agents                 |
| [06 Models and accounts](areas/06-models-accounts.md)           | `nerve-pi` and `js/pi-sidecar`: pi-ai, sign-in, credentials, accounts, usage                            |
| [07 Tools and permissions](areas/07-tools-permissions.md)       | `nerve-tools`: tool catalog, execution, permission policy, result projection                            |
| [08 Scripting and extensions](areas/08-scripting-extensions.md) | `nerve-extensions` and `js/`: quick_script, extension host, built-in extensions, MCP                    |
| [09 Files and git](areas/09-files-git.md)                       | `nerve-system` and the file, git, pull request and project services in `nerve-workspace`                |
| [10 Workbench services](areas/10-workbench-services.md)         | Launches, processes, speech, dictation, packs, completions, suggestions, notes, activity, storage usage |
| [11 Clients](areas/11-clients.md)                               | What GPUI needs before Svelte and Electron go, and their removal                                        |
| [12 Repository and releases](areas/12-repository-releases.md)   | Cargo tooling, npm packages, launchers, CI, documentation, website                                      |

## Decisions

Made by the user on 2026-12-24:

1. **One project, no gradual migration.** The new backend is built completely, verified, then switched. No forwarding between an old and a new server ships.
2. **pi-ai stays,** in a Node sidecar. It handles subscriptions, providers and caching.
3. **Built-in extensions stay JavaScript,** in the embedded QuickJS engine.
4. **The Svelte app, the Electron app and the TypeScript server are removed** once the new stack is verified. This replaces the earlier decision to retire the two apps separately.
5. **Cargo manages the project.** TypeScript and HTML remain for side features only.
6. **Delivery stays npm:** `npx @nervekit/desktop` and `npx @nervekit/web` with `@latest` or `@next`, including `npx @nervekit/web pair`. Users never run the binaries directly, and messages never tell them to. Node.js is a prerequisite.
7. **The server package is complete.** `@nervekit/server-<triple>` holds the binary, the sidecar, the migrator and assets.
8. **Parity first.** Features, workarounds and earlier decisions carry over with understanding. No major new features meanwhile.
9. **Work runs in parallel** sub-agents by area, followed by thorough verification.

Decided by the user on 2026-12-23 ([native-web-remaining.md](../native-web-remaining.md)): before the Svelte app goes, the web client has push notifications and the desktop client has run on real macOS and Windows machines.

Design decisions that follow:

10. **No change to stored data in the first Rust release:** no new SQL version, home migration id, manifest field, file or layout change. The last 0.44 release refuses a home with any it does not know, and must be able to open a home the new server used. That is the [way back](verification.md#the-way-back).
11. **No change to Protocol v1** on the wire, so the old and new servers can be compared with the same clients and requests.
12. **Rust becomes the source of the contracts.** The Zod schemas go with their last user.
13. **One Cargo workspace** at the repository root.
14. **The old stack is frozen as a reference,** built once from a fixed commit in its own worktree. It is never edited.

## Target layout

```
nerve/
  Cargo.toml                 one workspace; version of every crate
  crates/
    nerve-contracts/         wire and domain types, validation, operation catalog
    nerve-contracts-derive/  macros for the above
    nerve-protocol/          sessions, RPC, replay, subscriptions
    nerve-compat/            JavaScript-compatible helpers (see foundation.md)
    nerve-process/  nerve-files/  nerve-git/  nerve-media/  nerve-net/  nerve-sandbox/
                             the native library, split; area plans call them `nerve-system`
    nerve-storage/           home, locks, atomic files, secrets, SQLite access
    nerve-config/            settings, profiles, trust, skills, system prompt
    nerve-pi/                sidecar process, model catalog, credentials, accounts
    nerve-tools/             tools, permission policy, result projection
    nerve-extensions/        quick_script, extension host, MCP
    nerve-core/              conversations and agent runtime
    nerve-workspace/         services behind the workbench panels
    nerve-server/            the binary: startup, HTTP, WebSocket, access, wiring
    nerve-client/  nerve-app/  nerve-ui/  nerve-desktop/
    nerve-web/  nerve-web-serve/  nerve-lab/
    xtask/                   repository commands: dev, checks, packaging, release
  js/
    pi-sidecar/              pi-ai
    migrator/                released home migrations, frozen
    sandbox/                 code evaluated inside QuickJS
    extensions/              built-in extensions
    extension-api/           public package
    launcher/                `npx` entry points
  assets/                    skills, brand and other shipped files
  website/
  docs/
```

`js/` is one small pnpm workspace. Whether `extension-sdk` and `ui-kit` join it depends on the open question about extension panels in area 11.

```mermaid
flowchart TD
  server[nerve-server] --> core[nerve-core]
  server --> workspace[nerve-workspace]
  server --> extensions[nerve-extensions]
  server --> pi[nerve-pi]
  server --> config[nerve-config]
  server --> protocol[nerve-protocol]
  server --> tools[nerve-tools]
  server --> system[nerve-system]
  workspace --> config
  workspace --> system
  extensions --> tools
  tools --> system
  pi --> storage[nerve-storage]
  config --> storage
  core --> storage
  protocol --> contracts[nerve-contracts]
  client[nerve-client] --> protocol
  pi <-->|stdio| sidecar[js/pi-sidecar]
```

Every backend crate may use `nerve-contracts`, `nerve-compat`, `nerve-storage`, `nerve-system` and `nerve-protocol` (for `OperationRegistry` and `NoticeSink` only). Anything else goes through a trait listed in [interfaces.md](interfaces.md) and is wired in `nerve-server`. `nerve-core` never depends on the server, workspace, extensions or pi crates: it reaches them through ports, as today.

## Phases

| Phase          | Work                                                                                                                          | How                                                                        |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| 0 Foundation   | Reference, workspace, contracts, proofs of risky choices, traits, and a skeleton server that answers a prompt                 | One agent, then parallel, then one agent                                   |
| 1 Areas        | Areas 01 to 10, client gaps and packaging                                                                                     | Parallel, one owner per crate                                              |
| 2 Integration  | Replace the last fakes; every operation answers                                                                               | One agent, with area owners fixing their crates                            |
| 3 Verification | [verification.md](verification.md), all sections. Then a `next` release **from the branch**, used on real machines and phones | Parallel by area, with reviewers who did not write the code; then the user |
| 4 Removal      | After the sign-off: delete the old stack, finish the move to Cargo, merge to `main`                                           | One agent                                                                  |
| 5 Release      | A second `next` release from `main`, then stable                                                                              | User decides when                                                          |

Work happens on the branch `rust-migration`. `main` keeps the old stack and gets urgent fixes only; every such fix is listed in [verification.md](verification.md#fixes-made-on-main) and carried over. The branch merges after phase 4.

A phase starts when the one before it met its exit criteria. In phase 1 an area starts its first work package at once and stubs what it needs from others behind the traits.

## Rules for everyone

1. **Read for intent before writing.** Read the implementation, its comments, its tests, its architecture page and the commits behind anything odd (`git log -S`, `git blame`, the pull request). Record what you learn in the area's behaviour table.
2. **Nothing is dropped silently.** Each behaviour ends as _keep_, _not needed_ (its cause was Node or TypeScript; say why) or _drop_ (needs the user's approval). When the reason is not found, keep it and write "reason unknown".
3. **Port tests with the behaviour.** Every old test case is ported or listed with the reason it no longer applies.
4. **Port the behaviour, not the file layout.** Write idiomatic Rust. Classes, dependency containers and Node workarounds do not need a copy.
5. **Text the model reads is contract:** prompts, tool descriptions, results, errors and truncation notes are copied byte for byte. So are persisted strings and wire values.
6. **Stay in your crate.** A change to a shared crate or trait goes through its owner, as a small separate commit.
7. **Do not touch the user's running Nerve.** Dev slot 1 hosts live sessions. Stop only processes you started, by PID.
8. **Keep the plan true.** Update the area document in the commit that changes what it says.

## Answers of the user

Given on 2026-12-25, C1 and C2 on 2026-12-26. The numbers are used in the area plans. No question is open.

| #        | Decision                                                                                                                                                                                          |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| P1       | **Extension pages, panels, previews and colour themes are dropped** with the Svelte app. Extensions keep tools, scripts, commands and settings. `ui-kit` and the page parts of `extension-sdk` go |
| P2       | No tray icon and no close-to-tray                                                                                                                                                                 |
| P3       | Discover and the tour, the offline app shell, toasts, the error dialog and `--token` are dropped                                                                                                  |
| P4       | The browser client has no screen reader support, find in page or translation                                                                                                                      |
| P5       | The three missing History features (message search, sub-agent history, continue inside a turn) do not hold up the removal and are not built now                                                   |
| P6       | macOS notifications: try an unsigned app bundle, else ship without                                                                                                                                |
| P7       | Who tests macOS, Windows and the iPhone is decided before a release. It does not hold up the removal on the branch, but it does hold up a stable release                                          |
| P8       | ChatGPT dictation requests go through the Node sidecar (06.14). No proof with a real account is needed                                                                                            |
| F1 to F7 | All fixed in TypeScript first (below)                                                                                                                                                             |
| S1 to S3 | After the release: [permission-followups.md](../permission-followups.md)                                                                                                                          |
| S4       | `NODE_TLS_REJECT_UNAUTHORIZED=0` is no longer honoured by the server; `NODE_EXTRA_CA_CERTS` is                                                                                                    |
| W1       | Build folders deleted on 2026-12-25                                                                                                                                                               |
| W2, W3   | A 0.44.x release from the base, made stable; the user publishes the npm names                                                                                                                     |
| W4 to W6 | Old screenshots for the first `next`; unused code is left out; client gaps may be closed in any order                                                                                             |
| C1       | Commands shown to the user name the exact running version, not `@latest` (2026-12-26)                                                                                                             |
| C2       | The desktop keeps a remote device credential in the OS keychain: a forced change, Electron's store goes                                                                                           |

**One branch and one pull request.** All work, including the TypeScript fixes, happens on `rust-migration` and reaches `main` in a single pull request that the user merges. Where a plan says "on `main` before the base", read: on the branch before the base commit. The base commit is tagged locally as `rust-migration-base`; the way-back release can be cut from it.

### The old faults, fixed first

| #   | Fault today                                                                                                                                                                                                                                                                                               |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Five faults in the conversation engine, all reproduced: forks inherit unfinished work, a parent is not woken after a restart, a stopped tool can run after a crash, an unoffered tool can run after a crash, a crash during creation leaves a broken conversation ([05](areas/05-conversation-engine.md)) |
| F2  | Saving a custom provider or model deletes headers that refer to a stored credential ([06](areas/06-models-accounts.md))                                                                                                                                                                                   |
| F3  | The settings name `GOOGLE_API_KEY`, but `GEMINI_API_KEY` is read ([06](areas/06-models-accounts.md))                                                                                                                                                                                                      |
| F4  | Four crash-safety faults in home setup ([03](areas/03-storage-migrations.md))                                                                                                                                                                                                                             |
| F5  | New skills appear only after a restart; a fork loses the conversation's extension settings; a link to a file inside a skill folder breaks review and turns (read, not reproduced) ([04](areas/04-configuration.md))                                                                                       |
| F6  | `edit` silently damages files that are not valid UTF-8 ([07](areas/07-tools-permissions.md))                                                                                                                                                                                                              |
| F7  | Commands that hide a write behind a newline or an unusual operator are labelled `read` on the approval card ([07](areas/07-tools-permissions.md))                                                                                                                                                         |

Fixed in Rust only, decided on 2026-12-26: `storage.usage.get` returned `conv_conv_…` ids, so Storage showed "Untitled conversation" and its links led nowhere.

Decided without asking, and easy to change: four odd protocol behaviours stay ([01](areas/01-contracts-protocol.md)); processes left over after a crash stay as today, and dictation clips are kept ([10](areas/10-workbench-services.md)).
