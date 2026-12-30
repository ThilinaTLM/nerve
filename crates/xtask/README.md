# Repository commands

`cargo xtask <command>` is how the Rust workspace and the JavaScript that ships are checked and built. Without an argument it lists the commands.

| Command                                                      | Does                                                                                                                                                                                                              |
| ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check [part]... [--base REV] [--dry-run]`                   | With parts (`rust desktop web js packages website policies format`), checks those. Without, checks what changed since `--base` (`origin/main`)                                                                    |
| `fix [--base REV]`                                           | rustfmt, oxlint fixes and oxfmt on the files changed since `--base` (`HEAD`)                                                                                                                                      |
| `test [--full \| --base REV \| crate...]`                    | `cargo test`: the backend, the named crates, the changed ones and their dependents, or everything                                                                                                                 |
| `js [build\|check\|test] [--out DIR]`                        | `build` stages the server package's files into `target/assets`; needs `pnpm install`                                                                                                                              |
| `pack server\|gpui\|web\|launchers [--triple T --bin FILE]`  | npm tarballs from built binaries, into `target/npm`; needs `cargo-about` for the licences, which `--licenses DIR` shares between platforms                                                                        |
| `verify-packages [DIR]`                                      | Installs the tarballs from a registry on this machine and starts what they hold                                                                                                                                   |
| `ci-plan [--base REV [--no-macos]]`                          | What CI runs for a change                                                                                                                                                                                         |
| `scenario [name]... [--server PATH] [--keep]`                | Plays `scenarios/*.json5`, four to ten at a time, against a real server with a scripted model provider and no way to the outside. Without `--server` it builds one. A failed run keeps its home; CI runs them all |
| `qa serve [--slot N] [--live] [--script FILE] [--resume]`    | A server on a fresh home (slots 60 to 69) with a scripted model, or with `--live` a cheap real one; for tests by hand and by agents                                                                               |
| `qa ask TEXT`, `qa rpc METHOD [PARAMS]`                      | Sends a prompt or one protocol request to it and prints what happened                                                                                                                                             |
| `fake-provider --script FILE [--port N]`                     | That model provider alone, for tests by hand                                                                                                                                                                      |
| `clean-agents [--below GB] [--dry-run]`                      | Frees `target/agents` when the disk runs low                                                                                                                                                                      |
| `dev [--slot N] [--release\|--perf]`                         | The GPUI client with a slot's daemon (`local/slots/N/home`)                                                                                                                                                       |
| `server [--slot N]`                                          | A slot's daemon without a client                                                                                                                                                                                  |
| `web [--slot N] [--release] [args]`                          | A slot's daemon and browser client; needs `nerve-server web`                                                                                                                                                      |
| `web-build [--release] [--serve\|--npm]`                     | The browser client, `nerve-web-serve` around it, or the two static programs of `@nervekit/web`                                                                                                                    |
| `android [--release\|--package] [--target ABI] [--install]`  | The Android app (`target/android`, `crates/nerve-android/gradle`), and starting it on a device                                                                                                                    |
| `lab [mock]`                                                 | The mock lab                                                                                                                                                                                                      |
| `storage copy\|rehearse\|validate-history\|migrator-check`   | The storage tools                                                                                                                                                                                                 |
| `storage copy-secrets --slot N`                              | API keys and accounts into a stopped slot, never a refresh token; `--api-key PROVIDER` copies that one key only                                                                                                   |
| `gen-ts [--check]`                                           | `packages/extension-api/generated` from `crates/nerve-contracts`                                                                                                                                                  |
| `release list\|checksums\|verify\|dist-tag\|prepare\|commit` | What the release workflows run                                                                                                                                                                                    |

`cargo xtask js build` makes the whole assets folder the server needs for development (`pi-sidecar`, `migrator`, `sandbox`, `skills`); `dev`, `server` and `web` run it.

The policies are in `src/policies/`, one module per rule with a passing and a failing case. Which paths select which parts is `src/plan.rs`.

The TypeScript application is not in this branch; it is released from `release/0.44`.

## The TypeScript server

`crates/nerve-storage/migrator/build.mjs` reads the TypeScript server as it was at the tag `rust-migration-base`. It is only needed to fix a released migration step. Set it up in the main checkout, and remove it afterwards:

```sh
git fetch origin tag rust-migration-base
git worktree add --detach .nerve/worktrees/reference rust-migration-base
cd .nerve/worktrees/reference
pnpm install --frozen-lockfile
pnpm build:native   # the native addon; needs rustup
pnpm build
cd - && node crates/nerve-storage/migrator/build.mjs --reference .nerve/worktrees/reference
```
