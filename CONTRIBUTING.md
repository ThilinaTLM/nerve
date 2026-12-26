# Contributing

Thanks for your interest in Nerve. The project is currently beta, so small, focused changes are easiest to review.

## Setup

Install Node.js 24+, pnpm 11.28.10, and rustup (toolchain pinned in `rust-toolchain.toml`), then run `pnpm install` and `cargo xtask js build`.

## Testing

- While developing, run unit tests for the code you touched: `cargo test -p <crate>`, or `pnpm --filter <package> run test` for JavaScript.
- Before submitting code changes: `cargo xtask fix && cargo xtask check` plus those unit tests; fix and rerun until green. Docs-only changes need diff review, not validation.
- Broader suites (`cargo xtask test --full`) run in CI. Run them locally only when needed, e.g. to reproduce a CI failure.

`cargo xtask check` compares with `origin/main`; `--base HEAD` checks only uncommitted work and `--dry-run` shows what it would check. See [crates/xtask/README.md](crates/xtask/README.md).

The TypeScript application in `packages/` is not built from this branch; change it on `release/0.44`.

## Development storage

```sh
cargo xtask dev                    # slot 1: desktop app and server
cargo xtask server --slot 2        # server only, another slot
cargo xtask web --slot 2           # server and browser client
cargo xtask storage copy --slot 3  # copy stopped ~/.nerve into unused slot 3
```

- Slot `N` (1–100, default 1) uses `data/storage-N` as its home under the checkout root; `/data/` is gitignored. Ports: HTTP `43967 + 2*(N-1)`, HTTPS the next port. Occupied ports fail instead of picking another.
- Dev commands never touch `~/.nerve`; only `cargo xtask dev --real-home` uses it, including pending migrations.
- DB schema or migration changes: test against a copied or fresh slot, then delete and recopy it as needed. Stop the slot's server before deleting it. Copied homes keep real API keys and project paths, so a slot is not a sandbox.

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
