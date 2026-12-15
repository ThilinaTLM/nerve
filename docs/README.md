# Repository documentation

Root `docs/` is for maintainers working across package boundaries. Public product and developer documentation lives in [`packages/website/src/content/docs/`](../packages/website/src/content/docs/) and is published at [nerve.tlmtech.dev](https://nerve.tlmtech.dev).

## Guidelines

- [Prompt engineering](../packages/workbench-server/src/builtin-skills/builtin/prompt-engineering/SKILL.md) — rules for anything a model reads: prompts, tools, results, errors, skills and `AGENTS.md` files. It is a built-in skill, so users' agents follow the same rules; Nerve's own additions are in [system prompt and tool descriptions](architecture/system-prompt.md).

## Current architecture

Start with the codebase overview, then the conversation core.

**Platform**

- [Codebase architecture](architecture/codebase.md) — packages, layers and allowed dependencies.
- [Startup and reconnection](architecture/startup.md) — daemon early bind, shell supervision, storage failure handoff and client reconnect.
- [Storage architecture](architecture/storage.md) — `NERVE_HOME` areas and the home layout standard (`agent/`, `config/`, `data/`), SQLite versus files versus memory, the `account` table, restart behavior and settings health.
- [Storage migrations](architecture/migrations.md) — home upgrades, damage isolation and rollback.
- [Access and authentication](architecture/access.md) — principals, device credentials, pairing, owner passkeys, public URL and proxy trust, and the audit log.
- [Scoped configuration](architecture/configuration.md) — user/project/conversation scopes, save guarantees and when changes take effect.
- [Trust and consent](architecture/trust.md) — the `trusted_resource` table, trust kinds, what each approval covers and when it must be given again.

**Conversations and agents**

- [Conversation core](architecture/conversation-core/README.md) — the portable agent core: data model, events and context, tool-call lifecycle, input queue, delegation, async bash, background tasks and channels.
- [Agent profiles and delegation](architecture/conversation-core/delegation.md) — profile catalog and precedence, lead lifecycle, child configuration and sub-agent lifecycle.
- [Permissions](architecture/permissions.md) — rule sets, overlays, guardrails and tool-call authorization.
- [System prompt and tool descriptions](architecture/system-prompt.md) — prompt assembly and tool-writing rules.
- [Tool-result projection](architecture/tool-result-projection.md) — complete payload, agent projection and user projection.
- [Extension platform](architecture/extension-platform.md) — extension API contract, `ctx` security rules, accounts (levels, platforms, credential vault, credential providers), direct tools, display kinds and the naming rule.
- [Code mode (`quick_script`)](architecture/code-mode.md) — sandboxed TypeScript scripts with integration SDKs, nested authorization, artifacts and results.
- [Conversation state and attention](architecture/conversation-state-and-attention.md) — composer and drafts, execution status, summary activity and notifications.
- [Conversation discovery](architecture/conversation-discovery.md) — local and AI titles, PR/issue references, list sections, stable ordering and smart search.

**Workbench**

- [Background jobs](architecture/background-jobs.md) — the daemon's periodic work: scheduler, limits, Settings and bell reporting, credential refresh.
- [Launch catalog](architecture/launch-definitions.md) — saved project commands, folders, safe shared editing and client cache.
- [Log output and the log viewer](architecture/logs.md) — the shared log window and view, launch and async bash sources, launch output storage and reads.
- [Git workspace sync](architecture/git-workspace-sync.md) — server-owned repository and worktree state, demand-driven reads and background fetch.
- [Pull request sync](architecture/pull-request-sync.md) — server-owned PR snapshots, rate-limit-free change detection and the shared client store.
- [Media preview](architecture/media-preview.md) — video and audio in file tabs and artifacts: range streaming, the shared format list, the player chrome and the clipboard path.
- [Voice](architecture/voice.md) — read aloud and dictation: where each part runs, on-demand engines, speakable text and playback, dictation readiness, Automatic model resolution, packs and vocabulary correction.

**UI design system**

- [Styling](ui/styling.md) — tokens, surfaces, themes, type scale, controls, scoped styles and global CSS.
- [Settings UI](ui/settings.md) — headings, navigation, sections, lists, the Accounts and Jobs pages, entity cards and provenance.
- [Transcript notices](ui/transcript-notices.md) — notice cards and their shared anatomy with tool calls.
- [Panel views](ui/panels.md) — dock panel primitives and layout rules.

## Maintainer runbooks

- [Storage migration](runbooks/storage-migration.md) — add or extend a home migration step.
- [Performance diagnostics](runbooks/performance-diagnostics.md) — analyze source-desktop performance samples.
- [Release](runbooks/release.md) — validate, tag, package, and publish a release.

## Where documentation belongs

| Content                                                                     | Canonical location                                                                               |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Public behavior, guides, operations, protocol, and developer reference      | [`packages/website/src/content/docs/`](../packages/website/src/content/docs/)                    |
| Cross-package architecture, its design rationale, and maintainer procedures | Root `docs/`                                                                                     |
| Designs in active development                                               | `docs/proposals/` (create when needed; delete when implemented)                                  |
| Backlog designs (planned for later)                                         | GitHub issues, labeled as described in [`CONTRIBUTING.md`](../CONTRIBUTING.md#issues-and-labels) |
| Package ownership and local development rules                               | Package `README.md` and `AGENTS.md` files                                                        |
| Repository contribution and security policy                                 | [`CONTRIBUTING.md`](../CONTRIBUTING.md) and [`SECURITY.md`](../SECURITY.md)                      |
| Schemas, catalogs, limits, and changing behavior                            | Owning contracts, implementation, and tests                                                      |

Do not copy changing schemas or catalogs into prose. Link the owning symbols and describe only stable boundaries or rationale. Implemented or superseded proposals are removed from `docs/proposals/` (Git history is the archive); backlog designs are closed as issues.
