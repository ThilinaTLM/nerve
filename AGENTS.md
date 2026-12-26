**Layout**

- `crates/`: Rust, the server, the desktop and browser clients, and `xtask` (every repository command is `cargo xtask <command>`; run `cargo xtask` for the list).
- `js/`: JavaScript the product ships or publishes. `assets/`: files compiled into or packed with the programs.
- `packages/`: the website, the packages still published from here (`extension-api`, `extension-sdk`, `ui-kit` and what they build on) and the old TypeScript application. The application is not built from this branch; change it on `release/0.44`.

**Development and validation**

- Testing: run only unit tests for touched code: `cargo test -p <crate> <filter>`; in `packages/<pkg>`, `pnpm exec tsx --test <file>.test.ts`. Add/update tests for important behavior only (not exports, pass-through adapters, cosmetics, or behavior covered at its owning layer).
- Build only the crates you changed (`-p <crate>`); a workspace or GPUI build takes many minutes.
- Rust unit tests go in a `tests/` directory beside the source file, named after it (`foo.rs` → `tests/foo.rs`, `mod.rs` → `tests/mod.rs`), declared as `#[cfg(test)] #[path = "tests/foo.rs"] mod tests;`. This keeps source files short for agents that read them; the module is still a child, so `use super::*;` reaches private items. The `rust-test-modules` policy check rejects inline test modules.
- Full suites (`cargo xtask test --full`, `*.integration.test.ts`): only when the user asks. CI covers them.
- Completion: code changes: `cargo xtask fix --base HEAD && cargo xtask check --base HEAD` plus relevant unit tests; fix and rerun until green. Docs-only: review diff, no validation.
- Before Rust tests that load the JavaScript bundles, after changing `js/`: `cargo xtask js build`.
- Pull requests: after opening a PR or pushing to one, watch its checks until they pass (`gh pr checks <number> --watch`); on a failure read the job log, fix, push and watch again.
- Dev instances: `cargo xtask dev --slot N` (desktop), `server --slot N` (daemon only) and `web --slot N` use `data/storage-N` (default slot 1, HTTP `43967 + 2*(N-1)`, HTTPS the next port), never `~/.nerve`.
- Never stop the daemon that hosts your session. Daemons run as `nerve-server`, or as `packages/workbench-server/dist/main.js` for the TypeScript application, so `pkill -f`/`killall`/port kills can hit the live one. Stop only processes you started, by PID, or let their owner (quick_script `launches.*`, `async_bash`) stop them.
- DB schema changes are sensitive; the schema must stay small. Before planning any table/column change, discuss alternatives (files, memory, existing columns) and justify the change with the user, and get explicit approval. Test schema/migration changes on a copied/fresh slot (`cargo xtask storage copy --slot N`), not slot 1.
- The latest release (staging or stable) is the workspace version in `Cargo.toml`; only `cargo xtask release prepare` changes it. All unreleased data changes since then belong in a single migration step; extend it instead of adding another.
- Use `./.nerve/worktrees` to create additional worktrees only when tasks need to be handled in parallel.

**Architecture**

- Prefer clean, simple architecture over compatibility layers and workaround shims.
- Shared API/event/policy/storage schemas belong in `crates/nerve-contracts`; session/RPC/replay/transport lifecycle mechanics in `crates/nerve-protocol`. Both stay transport-neutral.

**Agent-facing content**

- When editing anything a model reads (prompts, tool descriptions/results/errors, skills, `AGENTS.md`, agent docs, prompt suggestions), follow `assets/skills/prompt-engineering/SKILL.md` (read it from this repository; an installed copy may be older) and Nerve's additions in `docs/architecture/system-prompt.md`.
- A new or restructured prompt, tool or skill also needs a real run in a dev slot (`gpui-qa` skill) or a review of conversation traces (`nerve-debug` skill); a wording fix needs only the diff review.

**UI**

- GPUI client rules live in `packages/nerve-gpui/AGENTS.md`; the design model is in `docs/ui/`.
