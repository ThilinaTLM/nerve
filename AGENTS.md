**Layout**

- `crates/`: Rust, the server, the desktop and browser clients, and `xtask` (every repository command is `cargo xtask <command>`; run `cargo xtask` for the list).
- JavaScript lives beside the crate that uses it: the model sidecar (`crates/nerve-pi/sidecar`), the frozen home migrations (`crates/nerve-storage/migrator`), the built-in extensions (`crates/nerve-extensions/js`), the tools' bundle (`crates/nerve-tools/compat`). `packages/`: only what is published to npm. `tools/`: Python scripts that generate committed assets (`uv run tools/<script>.py`). `assets/`: files compiled into or packed with the programs. `website/`: the public site. `docs/`: how Nerve works now. `plans/`: what should change.
- `local/` is gitignored and only on this machine: `slots/N/home` (dev homes), `snapshots/` (homes of released versions, read-only: copy one to a slot to use it), `qa/<date>-<topic>/` (evidence that a report names; from a worktree, save it in the main checkout's `local/qa/`, the first path of `git worktree list`, because a worktree's own `local/` is deleted with it) and `scratch/` (throwaway scripts, logs and output; anyone may delete it at any time). `target/` is for build output, which `cargo clean` deletes.

**Development and validation**

- Unit tests: only for touched code: `cargo test -p <crate> <filter>`; in a JavaScript package or `website/`, `pnpm exec tsx --test <file>.test.ts`. Add/update tests for important behavior only (not exports, pass-through adapters, cosmetics, or behavior covered at its owning layer).
- Build only the crates you changed (`-p <crate>`); a workspace or GPUI build takes many minutes.
- Rust unit tests go in a `tests/` directory beside the source file, named after it (`foo.rs` → `tests/foo.rs`, `mod.rs` → `tests/mod.rs`), declared as `#[cfg(test)] #[path = "tests/foo.rs"] mod tests;`. This keeps source files short for agents that read them; the module is still a child, so `use super::*;` reaches private items. The `rust-test-modules` policy check rejects inline test modules.
- Verify by running, without asking: `cargo xtask scenario` (10 s, whole conversations against a real server) after changes to agent runs, tools, storage or the protocol; `cargo xtask qa serve`, `qa ask` and `qa rpc` for a throwaway Nerve with a free scripted model or, with `--live`, a cheap real one. The `nerve-qa` skill says which check fits, also for the clients.
- Full suites (`cargo xtask test --full`): only when the user asks. CI covers them.
- Completion: code changes: `cargo xtask fix --base HEAD && cargo xtask check --base HEAD`, the relevant unit tests, and the changed behaviour seen working; fix and rerun until green. Docs-only: review diff, no validation.
- After changing the sidecar or `packages/extension-api`, run `cargo xtask js build` before Rust tests that load the bundles. After changing `crates/nerve-extensions/js` or `crates/nerve-tools/compat`, run its `build.mjs`: that output is committed.
- Pull requests: after opening a PR or pushing to one, watch its checks until they pass (`gh pr checks <number> --watch`); on a failure read the job log, fix, push and watch again.
- Dev instances: `cargo xtask dev --slot N` (desktop), `server --slot N` (daemon only) and `web --slot N` use `local/slots/N/home` (default slot 1, HTTP `43967 + 2*(N-1)`, HTTPS the next port), never `~/.nerve`.
- Never stop the daemon that hosts your session. Daemons run as `nerve-server`, and one installed from 0.44 runs as `node` with a `workbench-server` script, so `pkill -f`/`killall`/port kills can hit the live one. Stop only processes you started, by PID, or let their owner (quick_script `launches.*`, `async_bash`) stop them.
- DB schema changes are sensitive; the schema must stay small. Before planning any table/column change, discuss alternatives (files, memory, existing columns) and justify the change with the user, and get explicit approval. Test schema/migration changes on a copied/fresh slot (`cargo xtask storage copy --slot N`), not slot 1.
- The latest release (staging or stable) is the workspace version in `Cargo.toml`; only `cargo xtask release prepare` changes it. All unreleased data changes since then belong in a single migration step; extend it instead of adding another.
- Use `./.nerve/worktrees` to create additional worktrees only when tasks need to be handled in parallel.

**Architecture**

- Prefer clean, simple architecture over compatibility layers and workaround shims.
- Shared API/event/policy/storage schemas belong in `crates/nerve-contracts`; session/RPC/replay/transport lifecycle mechanics in `crates/nerve-protocol`. Both stay transport-neutral.

**Plans**

- Designs, staged work and follow-up lists go in `plans/`; read `plans/README.md` before you write or change one. It replaces the `engineering-docs` skill in this repository: do not use that skill here, because its `docs/proposals/` layout and headers differ.
- When your change does a task of a plan, tick it in the same pull request, and delete the plan when nothing is left.

**Agent-facing content**

- When editing anything a model reads (prompts, tool descriptions/results/errors, skills, `AGENTS.md`, agent docs, prompt suggestions), follow `assets/skills/prompt-engineering/SKILL.md` (read it from this repository; an installed copy may be older) and Nerve's additions in `docs/architecture/system-prompt.md`.
- A new or restructured prompt, tool or skill also needs a real run (`cargo xtask qa serve --live`, `nerve-qa` skill) or a review of conversation traces (`nerve-debug` skill); a wording fix needs only the diff review.

**UI**

- GPUI client rules live in `crates/nerve-app/AGENTS.md`; the design model is in `docs/ui/`.
