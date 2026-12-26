# Repository commands

`cargo xtask <command>` is how the Rust workspace and the JavaScript that ships are checked and built. Without an argument it lists the commands.

| Command                                                      | Does                                                                                                                                               |
| ------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check [part]... [--base REV] [--dry-run]`                   | With parts (`rust desktop web js packages website policies format`), checks those. Without, checks what changed since `--base` (`origin/main`)     |
| `fix [--base REV]`                                           | rustfmt, ESLint fixes and oxfmt on the files changed since `--base` (`HEAD`)                                                                       |
| `test [--full \| --base REV \| crate...]`                    | `cargo test`: the backend, the named crates, the changed ones and their dependents, or everything                                                  |
| `js [build\|check\|test] [--out DIR]`                        | `build` stages the server package's files into `target/assets`; needs `pnpm install`                                                               |
| `pack server\|gpui\|web\|launchers [--triple T --bin FILE]`  | npm tarballs from built binaries, into `target/npm`; needs `cargo-about` for the licences                                                          |
| `verify-packages [DIR]`                                      | Installs the tarballs from a registry on this machine and starts what they hold                                                                    |
| `ci-plan [--base REV]`                                       | What CI runs for a change                                                                                                                          |
| `compare`, `fake-provider`                                   | The comparison of the new server with the TypeScript one; see [the area plan](../../docs/proposals/rust-migration/areas/12-repository-releases.md) |
| `inventory`                                                  | What the reference has that must be kept                                                                                                           |
| `clean-agents [--below GB] [--dry-run]`                      | Frees `target/agents` when the disk runs low                                                                                                       |
| `dev [--slot N] [--release\|--perf]`                         | The GPUI client with a slot's daemon (`data/storage-N`)                                                                                            |
| `server [--slot N]`                                          | A slot's daemon without a client                                                                                                                   |
| `web [--slot N] [--release] [args]`                          | A slot's daemon and browser client; needs `nerve-server web`                                                                                       |
| `web-build [--release] [--serve\|--npm]`                     | The browser client, `nerve-web-serve` around it, or the two static programs of `@nervekit/web`                                                     |
| `lab [mock]`                                                 | The mock lab                                                                                                                                       |
| `storage copy\|rehearse\|validate-history\|migrator-check`   | The storage tools                                                                                                                                  |
| `storage copy-secrets --slot N`                              | API keys and accounts into a stopped slot, never a refresh token                                                                                   |
| `release list\|checksums\|verify\|dist-tag\|prepare\|commit` | What the release workflows run                                                                                                                     |

`cargo xtask js build` makes the whole assets folder the server needs for development (`pi-sidecar`, `migrator`, `sandbox`, `skills`); `dev`, `server` and `web` run it.

The policies are in `src/policies/`, one module per rule with a passing and a failing case. Which paths select which parts is `src/plan.rs`.

The TypeScript application is not in this branch; it is released from `release/0.44`.

## The reference

`compare`, `inventory`, `js/migrator/build.mjs` and `crates/nerve-server/src/adapters/tests/random-policy.mjs` read the TypeScript server as it was at the tag `rust-migration-base`. It is not in this branch; set it up once, in the main checkout:

```sh
git fetch origin tag rust-migration-base
git worktree add .nerve/worktrees/reference rust-migration-base
cd .nerve/worktrees/reference
pnpm install --frozen-lockfile
pnpm build:native   # the native addon; needs rustup
pnpm build
```

Nothing builds or writes there afterwards. `compare` checks that the worktree is at the tag and that `packages/workbench-server/dist/main.js` exists; `--reference DIR` names another one, also from a linked worktree. `--candidate-only` needs no reference.
