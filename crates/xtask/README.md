# Repository commands

`cargo xtask <command>` is how the Rust workspace and the JavaScript that ships are checked and built. Without an argument it lists the commands.

| Command                                                     | Does                                                                                                                                               |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check [part]... [--base REV] [--dry-run]`                  | With parts (`rust desktop web js packages website policies format`), checks those. Without, checks what changed since `--base` (`origin/main`)     |
| `fix [--base REV]`                                          | rustfmt, ESLint fixes and oxfmt on the files changed since `--base` (`HEAD`)                                                                       |
| `test [--full \| --base REV \| crate...]`                   | `cargo test`: the backend, the named crates, the changed ones and their dependents, or everything                                                  |
| `js [build\|check\|test] [--out DIR]`                       | `build` stages the server package's files into `target/assets`; needs `pnpm install`                                                               |
| `pack server\|gpui\|web\|launchers [--triple T --bin FILE]` | npm tarballs from built binaries, into `target/npm`; needs `cargo-about` for the licences                                                          |
| `verify-packages [DIR]`                                     | Installs the tarballs from a registry on this machine and starts what they hold                                                                    |
| `ci-plan [--base REV]`                                      | What CI runs for a change                                                                                                                          |
| `compare`, `fake-provider`                                  | The comparison of the new server with the TypeScript one; see [the area plan](../../docs/proposals/rust-migration/areas/12-repository-releases.md) |
| `inventory`                                                 | What the reference has that must be kept                                                                                                           |
| `clean-agents [--below GB] [--dry-run]`                     | Frees `target/agents` when the disk runs low                                                                                                       |
| `dev`                                                       | The GPUI client with a slot's daemon                                                                                                               |

`pnpm check:focused` and `pnpm fix:focused` run `check --base HEAD` and `fix --base HEAD`.

The policies are in `src/policies/`, one module per rule with a passing and a failing case. Which paths select which parts is `src/plan.rs`.

The TypeScript application in `packages/` is not built from this branch; it is released from `release/0.44`.
