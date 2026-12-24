# Foundation

Phase 0. It makes parallel work possible, so it is done by one agent and kept small. Part of the [Rust migration](README.md).

## Steps

Phase 0 ends with a small server that really works. Areas then deepen it, instead of building beside each other against fakes.

### 0a: one agent, in order

1. **Freeze the reference.** The base commit is the one the last 0.44 release was cut from (see [verification.md](verification.md#the-way-back)). Tag it `rust-migration-base`, create the worktree `.nerve/worktrees/reference`, install and build it. It is never edited.
2. **One workspace.** Move the icons, sounds and other files that the clients include from `workbench-app` and `desktop-shell` into `assets/` first, or the builds break. Then move the crates of `packages/nerve-gpui/crates` and the native library to `crates/`, merge both workspaces and lock files, and keep GPUI's dependency patches and build profiles. The browser client must still build for WebAssembly.
3. **Dependencies.** Declare every crate the area plans name in the workspace manifest, so that later packages rarely change the lock file.
4. **CI** for Linux, macOS and Windows, and `xtask` with `dev`, `check` and `test`.

### 0b: parallel

1. **Native library** (09): remove the N-API layer and split it into the crates below. What the TypeScript wrappers add (limits, defaults, error mapping) is recorded in the area that uses it.
2. **Contracts** (01.1): export all schemas once and generate Rust as the new source.
3. **`nerve-compat`**, with tests generated from Node.
4. **Inventory script** ([verification.md](verification.md#inventory)), including text the model reads.
5. **Fake provider and comparison runner** (12.5a, 12.5b), proven by comparing the reference with itself.
6. **Database thread** (03.4), so that the skeleton uses the real one.
7. **Proofs.** One throwaway test for each unproven choice below. A failure changes the plan now, before others build on it.

| To prove                                                                                                              | Area   |
| --------------------------------------------------------------------------------------------------------------------- | ------ |
| The migrator bundle upgrades a real old home                                                                          | 03     |
| `rcgen` loads the existing LAN certificate authority; Web Push with existing keys                                     | 02     |
| `rmcp` connects to a stdio and an HTTP server, and reconnects                                                         | 08     |
| `swc_ts_fast_strip` gives Node's output and errors                                                                    | 08     |
| Atlassian and web search run in QuickJS with real response sizes                                                      | 08     |
| `reqwest` with our own resolver, redirect rules and a proxy behaves as `web_fetch` does today; multipart uploads work | 07, 10 |
| ChatGPT accepts dictation requests from Rust (needs the user's account)                                               | 10     |
| Tray icon and GPUI in one process on all three systems                                                                | 11     |
| A platform package starts through `npx` on macOS and Windows                                                          | 12     |

### 0c: one agent, in order

1. **Traits** from [interfaces.md](interfaces.md) with fakes. A second agent reviews them against the area plans; afterwards a change needs the coordinator. Packages 01.2 (with a first server session for the two WebSocket channels) and 05.1 are part of this step and not repeated later.
2. **Working skeleton** in `nerve-server`: all services constructed with `new`, `bind` and `start`; the real database; a minimal run loop; the real sidecar with one streaming provider; the `read` tool with a real permission check; the two WebSocket channels the GPUI client opens (`/ws/conversations` and `/ws/workbench`), the second with only what the client needs to start.

**Exit criteria:** the GPUI client connects to the skeleton, sends a prompt and shows a streamed answer that used `read`. The workspace builds and tests on all three systems. The desktop and browser clients still work with the reference server. Every inventory item has an area, and every proof has a result.

### Native crates

The area plans say `nerve-system`. That is a family of crates, so that a change to one does not rebuild everything and small users do not compile git and speech code. `nerve-system::<module>` in an area plan means the crate that holds the module.

| Crate           | Modules                                                                      | Written by                      |
| --------------- | ---------------------------------------------------------------------------- | ------------------------------- |
| `nerve-process` | `process`, `shell`, `executable`                                             | 09; `shell` 10; `executable` 07 |
| `nerve-files`   | `files`, `search`, `monitor`, `path_key`                                     | 09                              |
| `nerve-git`     | `git`, `lanes`                                                               | 09                              |
| `nerve-media`   | `image`, `archive`; `speech` and `transcription` behind the feature `speech` | 09                              |
| `nerve-net`     | `client`, `UrlGuard`                                                         | 09; `UrlGuard` 07               |
| `nerve-sandbox` | QuickJS engine, type stripping                                               | 08                              |

## Conventions

| Topic            | Rule                                                                                                                                                                                                                                                      |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Toolchain        | Rust 1.100.1, edition 2024, `rustfmt`, Clippy with warnings denied                                                                                                                                                                                        |
| Async            | Tokio. Blocking work (SQLite, git, hashing, large files) runs on blocking threads or a dedicated thread, never on a runtime worker                                                                                                                        |
| Cancellation     | `tokio_util::sync::CancellationToken`, passed explicitly wherever the old code took an `AbortSignal`. Dropping a future must be safe at every await that can be cancelled                                                                                 |
| Errors           | `thiserror` types per crate that carry the wire error code; `anyhow` only in binaries and `xtask`                                                                                                                                                         |
| Panics           | A panic in one task or request is contained, logged and reported as a failure of that task. **Exception:** inside an engine database job it ends the process ([interfaces.md](interfaces.md#threads-locks-and-the-database)). No `unwrap` on input or I/O |
| Locks            | Never held across an await. Order and database rules are in [interfaces.md](interfaces.md#threads-locks-and-the-database)                                                                                                                                 |
| Serial work      | Where the old code used `SerialQueue` or a promise chain, order is part of the behaviour. Use one owning task or an ordered queue, and test the order                                                                                                     |
| Logging          | `tracing`, writing today's log format and fields, because the logs tab and `nerve-debug` read it                                                                                                                                                          |
| HTTP server      | `axum` on `hyper`                                                                                                                                                                                                                                         |
| HTTP client      | One shared `reqwest` setup in `nerve-system` with proxy, `NO_PROXY` and system certificate rules matching `prepareEnterpriseNetworkEnvironment` in the old `main.ts`                                                                                      |
| SQLite           | `rusqlite` with bundled SQLite, the same pragmas and `BEGIN IMMEDIATE` transactions                                                                                                                                                                       |
| Time and ids     | Through a clock and id source that tests can fix                                                                                                                                                                                                          |
| Unit tests       | In `tests/` beside the source file, as `AGENTS.md` describes                                                                                                                                                                                              |
| New dependencies | Named with the reason in the area plan                                                                                                                                                                                                                    |

## JavaScript behaviour

These differences change results without an error. `nerve-compat` holds one tested helper for each; use it instead of a local solution.

| Topic                     | Helper must match                                                                                                                                                                                   |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lengths and offsets       | UTF-16 code units, wherever a limit, slice or position came from a JavaScript string. **Exception:** length limits in Zod schemas (`min`, `max`, `length`) count Unicode code points                |
| `localeCompare`           | Order used by sorted output and by stored digests. `canonicalJson` in `tools/src/policy/permission-policy.ts` sorts keys with it before hashing, so another order would invalidate stored approvals |
| Plain `.sort()`           | UTF-16 code unit order, which differs from Rust's byte order outside the basic plane                                                                                                                |
| `JSON.stringify`          | Key order (integer-like keys first), number formatting, escaping, omitted `undefined`                                                                                                               |
| Regular expressions       | ECMAScript syntax for patterns from users, the model or files, including lookaround. Bounded, so a bad pattern cannot hang the server                                                               |
| `Date`                    | ISO strings with millisecond precision; parsing rules where user input is parsed                                                                                                                    |
| Trim, case, normalization | JavaScript's whitespace set and Unicode rules                                                                                                                                                       |
| Numbers                   | Doubles; `Math.round` for negative halves; `Number()` parsing                                                                                                                                       |
| Lone surrogates           | JavaScript strings and stored JSON can hold half of a surrogate pair, which `serde_json` rejects. Stored rows and model output need a lenient reader                                                |
| Buffers to text           | Invalid UTF-8 becomes U+FFFD, including sequences split between chunks                                                                                                                              |

## Interfaces between areas

They are settled in [interfaces.md](interfaces.md). Phase 0 turns that table into traits with fakes.
