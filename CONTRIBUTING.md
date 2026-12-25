# Contributing

Thanks for your interest in Nerve. The project is currently beta, so small, focused changes are easiest to review.

## Setup

Install Node.js 24+, pnpm 11.28.10, and rustup (toolchain pinned in `rust-toolchain.toml`), then run `pnpm install`.

## Testing

- While developing, run unit tests for the code you touched: `cargo test -p <crate>`, or `pnpm --filter <package> run test` for JavaScript.
- Before submitting code changes: `pnpm fix:focused && pnpm check:focused` plus those unit tests; fix and rerun until green. Docs-only changes need diff review, not validation.
- Broader suites (`cargo xtask test --full`, `pnpm test:full`) run in CI. Run them locally only when needed, e.g. to reproduce a CI failure.

The focused commands work on the changes since `HEAD`; `cargo xtask check` without `--base` compares with `origin/main`, and `--dry-run` shows what it would check. See [crates/xtask/README.md](crates/xtask/README.md).

The TypeScript application in `packages/` is not built from this branch; change it on `release/0.44`.

## Development storage

```sh
pnpm dev                     # slot 1: daemon + browser UI
pnpm desktop:dev             # slot 1: desktop
pnpm dev --slot 2            # another slot
pnpm dev:ui --slot 2         # UI against the running slot 2 daemon
pnpm storage:copy --slot 3   # copy stopped ~/.nerve into unused slot 3
```

- Slot `N` (1–100, default 1) uses `data/storage-N` (daemon home) and `data/desktop-profile-N` (Electron profile) under the checkout root; `/data/` is gitignored. Ports: HTTP `43967 + 2*(N-1)`, HTTPS the next port, Vite `5173 + (N-1)`. Occupied ports fail instead of picking another.
- Dev launchers ignore ambient `NERVE_HOME`/profile/target overrides and never touch `~/.nerve`.
- DB schema or migration changes: test against a copied or fresh slot, then delete and recopy it as needed. Stop the slot's daemon/desktop before deleting it. Copied homes keep real credentials and project paths, so a slot is not a sandbox.
- `pnpm desktop:prod` runs source against your real `~/.nerve` and Electron profile, including pending migrations.
- Desktop automation over CDP (for example `agent-browser connect 9231`): `NERVE_ELECTRON_REMOTE_DEBUGGING_PORT=9231 pnpm desktop:dev`. The endpoint binds to `127.0.0.1`. Use a different port per slot.
- UI against another daemon: `NERVE_HOME="$HOME/.nerve" NERVE_API_TARGET=http://127.0.0.1:3747 pnpm dev:ui`.

## Guidelines

- Keep changes scoped. Test important behavior: public contracts, security/redaction, persistence/migrations, destructive operations, concurrency/state machines, recovery, and complex parsing/orchestration.
- Don't test static exports, pass-through adapters, cosmetics, or behavior covered at its owning layer. Prefer representative boundary cases; extend existing test files when practical.
- Do not commit secrets, local data, build output, or machine-specific paths.
- Keep user-facing text and documentation concise.
- For security issues, follow `SECURITY.md` instead of opening a public issue.

## Issues and labels

Bugs, follow-ups and backlog designs (planned for later) are GitHub issues. A design under active development is a proposal in `docs/proposals/` instead, removed when implemented. Give each open issue one `type:` label, one `stage:` label and at least one `area:` label. Add `platform:`, `priority:` and `status: blocked` when they apply.

| Group       | Labels                                                                                                                             |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `type:`     | `bug`, `feature`, `performance`, `chore`, `docs`                                                                                   |
| `stage:`    | `brainstorm` (direction open) → `research` (measure or investigate) → `plan` (direction clear, needs a plan) → `ready` (implement) |
| `area:`     | `agent-runtime`, `tools`, `extensions`, `transcript`, `ui`, `desktop`, `release`                                                   |
| `platform:` | `windows`, `macos`                                                                                                                 |
| `priority:` | `high`, `medium`, `low`                                                                                                            |
| `status:`   | `blocked` (waiting on another issue or an external dependency)                                                                     |

Move the `stage:` label forward as the work progresses. Example: open issues ready to implement are `is:open label:"stage: ready" -label:"status: blocked"`.
