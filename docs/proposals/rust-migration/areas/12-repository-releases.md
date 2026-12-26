# Area 12: Repository and releases

Part of the [Rust migration](../README.md). Facts were checked on 2026-12-24 against commit `f2ef82cde`, npm, GitHub and crates.io. "Unmeasured" and "not verified" mean what they say.

## Scope

- Root tooling: `package.json` scripts, `scripts/`, `tests/`, `eslint.config.js`, `knip.jsonc`, `playwright.config.ts`, tsconfig files, `.github/`.
- The one Cargo workspace (specification; phase 0 does the first move) and `crates/xtask`.
- The comparison runner and the fake provider server (package 12.5). Each area writes its own scenarios.
- The inventory script, including text the model reads (package 12.13).
- The `js/` workspace (its build and shipping; code inside the packages belongs to areas 06, 08 and 03).
- npm packages and launchers: what `packages/desktop-shell/src/gpui` does today, and the npm side of `@nervekit/web`. The web launcher logic in `packages/workbench-server/src/cli/web*.ts` is area 02's (`nerve-server web`).
- Website, `.nerve/` skills and launches, repository documentation.
- Phase 4 (removal) and phase 5 (release).

## How it works today

- pnpm workspace of 16 packages (plus `packages/nerve-gpui`, which is Cargo only). Two Cargo workspaces: the root one (`packages/native/native`) and `packages/nerve-gpui`. Scripts are TypeScript run by `tsx`.
- `scripts/impact/` maps changed paths to CI jobs and to `check:focused` stages. `scripts/checks/` holds ten policy rules.
- Releases: four workflows (Cut, Publish, Promote, Website: Deploy), see the [release runbook](../../../runbooks/release.md). Cut builds, tests and packs; Publish uploads the same bytes; Promote moves `latest`.
- Published today: `desktop`, six `native-*`, `extension-api`, `ui-kit`, `extension-sdk`. npm has `latest` = 0.43.3 and `next` = 0.44.2. **`@nervekit/web`, `web-linux-*` and `gpui-*` were never published** (registry returns 404), and no `next-gpui` tag exists.
- `@nervekit/desktop` spawns Electron, which starts `daemon.js` under Node. The unreleased GPUI track runs `nerve-gpui --server dist/daemon.js` with `NERVE_NODE`. `@nervekit/web` starts the daemon and the static `nerve-web-serve`, turns on Tailscale if asked and prints a pairing link.

## Behaviour to keep

Outcome "keep" means the new tooling must do it.

| Behaviour                                                                                                                                                | Why                                                                  | Evidence                                                                                  | Outcome                                                                                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| Storage slots 1–100: `data/storage-N`, HTTP `43967+2(N-1)`, HTTPS next port                                                                              | Parallel dev instances                                               | `scripts/development/storage-slot.ts:36-54`                                               | keep                                                                                       |
| Refuse symlinked or non-directory slot paths                                                                                                             | Never create storage outside the checkout                            | `scripts/development/storage-slot.ts:59-65`                                               | keep                                                                                       |
| Dev launchers ignore ambient `NERVE_HOME` and remove `NERVE_DAEMON_TOKEN`, `NERVE_WEB_DIST`, `NERVE_CGROUP_ROOT`, `NERVE_LINUX_DELEGATED_CGROUP`         | A launch started by Nerve must not adopt its parent's home or cgroup | `scripts/development/storage-slot.ts:110-116`                                             | keep                                                                                       |
| Occupied port fails; a copied foreign `daemon.json` is removed only after ports are checked                                                              | Never attach to or stop another daemon                               | `scripts/development/slot-preflight.ts:149-182`                                           | keep                                                                                       |
| A launcher stops only children it started (SIGTERM, then SIGKILL after 5 s)                                                                              | Live daemon safety                                                   | `scripts/development/owned-processes.ts:11-27`                                            | keep                                                                                       |
| Slot env sets `NERVE_ALLOW_REMOTE=0`, `NERVE_MOBILE_HTTPS=1`, `NERVE_EXTENSION_SDK_SPEC=file:<checkout sdk>`                                             | Extension work tests the local SDK                                   | `scripts/development/storage-slot.ts:106`                                                 | keep                                                                                       |
| `storage:copy` / `rehearse` take a stopped source and an unused target; rehearsal refuses slot 1, redirects projects, writes checksums                   | Data safety                                                          | `scripts/storage-migrations/README.md`                                                    | keep (area 03)                                                                             |
| New: a copy holds no OAuth sign-in (provider or account) unless a flag asks, also for `copy-secrets`                                                     | Refreshing a copied token can invalidate the original                | [interfaces.md](../interfaces.md)                                                         | keep (`nerve-server storage copy`: areas 03, 06, 02)                                       |
| `desktop:dev` sets `NERVE_DESKTOP_DEV_SLOT`; packaged builds remove it and `NERVE_DEV_SCRIPTED_PROVIDER`                                                 | The scripted bench model cannot run in production                    | `packages/desktop-shell/scripts/dev-desktop.ts:18`, `src/main.ts:36-37`                   | keep (`xtask dev`/`server` set it; launchers remove both)                                  |
| Draft migration steps become released, with checksums, in the release commit                                                                             | Released steps are immutable                                         | `scripts/release/release-migrations.ts`, runbook "Release: Cut"                           | keep (mechanism from area 03)                                                              |
| Discover announcements with `releasedIn: "next"` are stamped at release                                                                                  | In-app news                                                          | `scripts/release/discover-release.ts:5`                                                   | drop with Discover ([area 11](11-clients.md) question 3)                                   |
| All packages share one version                                                                                                                           | It states extension compatibility                                    | `scripts/checks/check-lockstep-versions.ts`                                               | keep                                                                                       |
| Staging (`next`) first, then promote to `latest`; nothing rebuilt                                                                                        | Users get the tested bytes                                           | release runbook                                                                           | keep                                                                                       |
| Tag only after the release commit passed everything; signed commit via GraphQL; rerunnable finalize                                                      | `main` ruleset needs signatures                                      | `.github/workflows/release-cut.yml:409-500`, `scripts/release/commit-release.ts`          | keep                                                                                       |
| A real release is cut only from `main` and fast-forwards `main`                                                                                          | The tag must be on the protected branch                              | `.github/workflows/release-cut.yml:45-48,445-457`                                         | changed in the base: also `release/0.44` and `rust-migration` (12.0)                       |
| Staging publish always moves `next`                                                                                                                      | One release line                                                     | `.github/workflows/release-publish.yml:107-108`                                           | changed in the base: a 0.44 fix must not move `next` back (12.0)                           |
| Tarball set verified against `SHA256SUMS` before publish; published versions skipped                                                                     | Partial failure can be rerun                                         | `.github/workflows/release-publish.yml:66,106,129`                                        | keep                                                                                       |
| Promote refuses an older version unless `rollback`                                                                                                       | Accidental downgrade                                                 | `.github/workflows/release-promote.yml:65-83`                                             | keep                                                                                       |
| Website deploys from the promoted tag                                                                                                                    | Docs describe `@latest`                                              | `.github/workflows/website-deploy.yml`                                                    | keep                                                                                       |
| Smokes use temp homes, random loopback ports, stop their own processes                                                                                   | Never touch a live daemon                                            | release runbook "Scope"                                                                   | keep                                                                                       |
| Install smoke: only host platform packages installed; no `workspace:` in the lock; `--version` and `--help` work; server starts and serves               | Catch packaging breaks before publish                                | `scripts/release/verify-npm-tarballs.ts:501-560`                                          | keep                                                                                       |
| Install smoke on Windows and macOS uses the tarballs Ubuntu packed                                                                                       | Test what ships                                                      | `.github/workflows/release-cut.yml:314-348`                                               | keep                                                                                       |
| Third-party license file in each shipped package, including assets that are not code inputs                                                              | License terms                                                        | `scripts/release/bundle-desktop.ts:212-231`                                               | keep (now also Rust crates)                                                                |
| Platform packages declare `os`, `cpu`, `libc: ["glibc"]`; launcher pins them exactly                                                                     | npm installs only the host's                                         | `scripts/release/native-prebuilds.ts:87`                                                  | keep                                                                                       |
| Launcher restores a lost executable bit                                                                                                                  | An installer may drop the packed mode                                | `packages/desktop-shell/src/gpui/bin.ts:99-106`, `cli/web.ts:72-77`                       | keep                                                                                       |
| Missing platform package or unsupported platform gives a message with the fix                                                                            | npm skips optional dependencies silently                             | `gpui/bin.ts:78-97`                                                                       | keep                                                                                       |
| Launcher passes its own Node as `NERVE_NODE`                                                                                                             | The server needs the Node npx runs                                   | `gpui/bin.ts:58`                                                                          | keep                                                                                       |
| Launcher forwards args (dropping `--`), exit code and signal                                                                                             | Shell behaviour                                                      | `gpui/bin.ts:25,65-71`                                                                    | keep                                                                                       |
| Electron launcher flags `--local --connect --pair-code --token --host --port --https-port --allow-remote --mobile-https`                                 | Documented on the website; `nerve-gpui` rejects unknown flags today  | `packages/desktop-shell/src/app/cli-options.ts`, `crates/nerve-desktop/src/main.rs:39-99` | keep (area 11; it proposes dropping `--token`)                                             |
| Web launcher logic (find or start a server, pair, tunnel, banner)                                                                                        | Terminal flow of `@nervekit/web`                                     | `cli/web*.ts`                                                                             | keep ([area 02](02-server-shell.md))                                                       |
| Dev builds use line tables for `nerve-app`                                                                                                               | rustc passed the 4 GiB launch limit and was killed                   | `packages/nerve-gpui/Cargo.toml:29-35`                                                    | keep (line tables for all crates)                                                          |
| Browser crates lint against `std::time`, threads and sleeps                                                                                              | They compile for wasm and panic                                      | `packages/nerve-gpui/web-lints/clippy.toml`                                               | keep                                                                                       |
| `wasm-cc/clang` wrapper compiles tree-sitter C                                                                                                           | Browsers have no libc                                                | `packages/nerve-gpui/.cargo/config.toml`                                                  | keep                                                                                       |
| Shipped Markdown (skills, assets, fixtures) counts as code in change detection                                                                           | It changes behaviour                                                 | `scripts/impact/rules.ts` `RUNTIME_MARKDOWN`                                              | keep                                                                                       |
| Rust unit tests live in `tests/` beside the source                                                                                                       | Agents read less                                                     | `scripts/checks/rust-test-module-policy.ts`                                               | keep                                                                                       |
| Core names no extension                                                                                                                                  | [Extension platform](../../../architecture/extension-platform.md)    | `scripts/checks/extension-naming-policy.ts`                                               | keep                                                                                       |
| No generic file names (`types.ts`, `utils.ts`)                                                                                                           | Findability for agents                                               | `scripts/checks/source-naming-policy.ts`                                                  | keep for `.rs` and `js/`; `mod.rs`, `lib.rs`, `types.rs` inside a named module are allowed |
| Retired packages and surfaces stay gone                                                                                                                  | Stop agents recreating them                                          | `scripts/checks/retired-surface-checks.ts`                                                | keep (new list in 12.11)                                                                   |
| Allowed internal dependency edges                                                                                                                        | Architecture                                                         | `scripts/checks/package-architecture.rules.ts`                                            | keep (crate graph)                                                                         |
| CSS partial and style rules, workbench layers, contracts import rule, test-runtime rule, export surfaces, `@types/node` pin, theme and splash sync tests | TypeScript and Svelte only                                           | `scripts/checks/`                                                                         | not needed                                                                                 |

## Design

### Workspace

Root `Cargo.toml`: `members = ["crates/*"]`, `resolver = "3"`, `[workspace.package] version, edition = "2024", license, publish = false`. All third-party versions live in `[workspace.dependencies]`; a crate that needs a feature adds it on its own line.

- **The version source is `[workspace.package].version`.** `nerve-client/build.rs` (reads `package.json`) is deleted in favour of `CARGO_PKG_VERSION`. `release prepare` copies the version to the `js/` manifests.
- `[patch.crates-io]` keeps the two GPUI git pins (`calloop` `3759371f`, `khronos-egl` `42214b36`). Patches only work in the root manifest.
- `default-members` lists the backend crates, the six [native crates](../foundation.md#native-crates) and `xtask`. A bare `cargo build` then never builds GPUI.
- One `rust-toolchain.toml`: 1.100.1, `clippy`, `rustfmt`. CI adds the wasm and musl targets itself.
- `.cargo/config.toml`: alias `xtask = "run --package xtask --"` and the `CC_wasm32_unknown_unknown` wrapper (moved to `crates/nerve-web/wasm-cc/`, keep its executable bit).
- **`cargo build` and `cargo test` never run Node.** The codegen build script and `nerve-codegen` go when the contracts become source (foundation 0b, 01.1).

Profiles:

| Profile                | Settings                                                                                                |
| ---------------------- | ------------------------------------------------------------------------------------------------------- |
| `dev`                  | `debug = "line-tables-only"`; `[profile.dev.package."*"] debug = false`                                 |
| `release`              | Cargo defaults, `panic = "unwind"` (panic containment is a convention). LTO is not added; measure first |
| `web-dev`, `profiling` | As today                                                                                                |

The `dev` settings repeat what this machine's `~/.cargo/config.toml` already does, so CI and other machines get the same. They replace the `nerve-app` exception.

`gix`, `rquickjs`, `ort` and others move as pinned by their owners. Newer releases exist (gix 0.91, rquickjs 0.15, tokio 1.55 on crates.io); upgrades are not part of the migration. The two lock files have 165 crates in common with small version differences (tokio 1.53.1 and 1.54.2). Merging them is not verified until phase 0 does it.

### Server and browser features

Cargo unifies features across the packages of one build. `-p nerve-web --target wasm32-unknown-unknown` unifies only that tree, so the separation holds if:

1. Shared crates the client uses (`nerve-contracts`, `nerve-protocol`, `nerve-compat`) enable no native-only features by default.
2. No workspace dependency declares `tokio` with `full` or `default-features` that bring `net`, `process` or `fs`.
3. Nobody runs `--workspace --target wasm32`.
4. `cargo xtask check web` runs today's Clippy call and fails when `cargo tree -p nerve-web --target wasm32-unknown-unknown -e normal` lists any backend crate (`nerve-storage`, `nerve-core`, `nerve-server`, the six native crates, …) or `rusqlite`.

`-p` and `--workspace` resolve different features and can compile a dependency twice. `resolver.feature-unification` would fix that but is nightly only (Cargo reference, "Unstable Features"). No `cargo-hakari` workspace-hack: measure first.

### Build time, caching and disk

Measured on this machine (20 cores, 38 GiB RAM, Arch, glibc 2.44, `lld` present, no `mold` or `sccache`):

| What                                             | Measured                                                                                                                     |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------- |
| `packages/nerve-gpui/target`                     | 202 GB: `debug` 150 GB (55 GB of it `incremental`), wasm 19 GB, `profiling` 12 GB, `wp-check` 11 GB, `release` 8.8 GB        |
| Root `target` (native addon only)                | 32 GB                                                                                                                        |
| Free space on `/home`                            | 96 GB of 1.9 TB (95% used)                                                                                                   |
| Binaries                                         | `nerve-gpui` 548 MB debug, 175 MB release; `nerve-web-serve` 16 MB; web wasm 14 MB brotli                                    |
| CI, cold GPUI release build job                  | 160 s (Linux x64), 182 s (Linux arm64), 238 s (mac arm), 471 s (Windows x64), 588 s (mac Intel); Release dry run 50514586690 |
| CI, TypeScript package tests / browser-check job | 482 s / 130–150 s                                                                                                            |
| GitHub Actions cache                             | 10.6 GB in 40 entries, at the 10 GB limit                                                                                    |

Unmeasured: local clean and incremental build times, size of one backend-only `target`, `sccache` hit rate, link time.

Decisions:

- **One `target/` per worktree, never shared.** Cargo locks the directory, so a shared one serialises every agent. A shared `build.build-dir` has the same lock.
- **Disk is the limit, not CPU.** Before phase 0, free at least 200 GB. The worktrees are `reference`, `engine`, `services` and `clients` ([execution.md](../execution.md)); agents in one worktree wait on each other's builds.
- **`build.jobs = 6` in each worktree.** It goes in the ignored file `.nerve/worktrees/.cargo/config.toml`, which Cargo reads for every worktree below it, so the main checkout and CI are not affected. Cargo also reads the main checkout's committed `.cargo/config.toml` from there; keep array settings such as `rustflags` out of it, because Cargo joins them.
- Parallel worktree agents set `CARGO_INCREMENTAL=0` if their `target` passes 30 GB.
- Backend agents build with `-p <crate>`; they never build GPUI.
- `cargo xtask clean` removes `target` of removed worktrees and `incremental`; it prints sizes first.
- No custom linker: Rust already uses `lld` on x86-64 Linux. Do not require `mold`.
- `sccache` (0.23.0) is optional and not configured in the repository: it does not cache incremental or final link steps, and its gain here is unmeasured. Work package 12.1 measures a clean backend build with and without it in two worktrees and records the result here.
- Inside a Nerve launch the memory limit is 4 GiB; lower `-j` further if a build is killed (not verified).
- CI: `Swatinem/rust-cache`, one `shared-key` per OS, `save-if` on `main` only. Release builds stay uncached.

### `xtask`

`crates/xtask` depends on few crates (`clap` 4.6.10, `anyhow`, `serde_json`, `tar`/`flate2`, `sha2`) and on no server crate, so it builds fast. Commands that need server code run a hidden `nerve-server` subcommand. `compare`, `fake-provider` and `inventory` have heavier dependencies and sit behind cargo features; `xtask` runs itself with the feature. It shells out to `cargo`, `pnpm`, `npm` and `git`.

| Command                                                                       | Does                                                                                                                                             |
| ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `dev [--slot N] [--release\|--perf] [app args]`                               | Builds `js`, server and desktop; prepares the slot; runs `nerve-gpui --server <built server>`                                                    |
| `server [--slot N]`                                                           | Headless slot daemon (today's `pnpm dev`)                                                                                                        |
| `web [--slot N] [--release] [web args]`                                       | Builds the server and `nerve-web-serve`, then runs `nerve-server web --web-serve <path>` for the slot on port `5272+N` (today's `gpui:web`)      |
| `lab <mock> [args]`                                                           | Mock lab with rebuild on save                                                                                                                    |
| `storage copy`                                                                | Builds `nerve-server` and runs its hidden `storage copy`, which copies the home and removes OAuth sign-ins; keeping them needs the explicit flag |
| `storage rehearse\|validate-history\|migrator-check`                          | Area 03's tools. A step that needs server code calls a hidden `nerve-server storage` subcommand                                                  |
| `storage copy-secrets`                                                        | Replaces the `nerve-qa` script; calls a hidden `nerve-server storage` subcommand and skips OAuth sign-ins unless asked                           |
| `gen-ts`                                                                      | Written by area 01                                                                                                                               |
| `js [build\|check\|test]`                                                     | pnpm steps and asset staging into `target/assets`                                                                                                |
| `check [--base REV] [--dry-run] [--only …]`                                   | Format, Clippy, policies, `js` checks, web check for what changed                                                                                |
| `fix`                                                                         | `cargo fmt`, `eslint --fix` for `js/` and `website/`, `oxfmt`. No automatic `clippy --fix`                                                       |
| `test [--base REV] [--full]`                                                  | Affected crates and their reverse dependencies, from `cargo metadata`                                                                            |
| `compare <scenario>\|--all\|--platform\|--candidate-only\|--list\|--coverage` | [Package 12.5](#comparison-runner-and-fake-provider)                                                                                             |
| `fake-provider [--script FILE]`                                               | The same fake server alone, for manual and GPUI QA                                                                                               |
| `inventory`                                                                   | [Package 12.13](#inventory); see [verification.md](../verification.md#inventory)                                                                 |
| `web-build`, `pack`, `verify-packages`                                        | Release build of area 11's `nerve-web` with `sw.js` (ports `build-web.ts`), npm tarballs, installed smoke                                        |
| `release prepare X.Y.Z [--dry-run]`, `release checksums\|verify\|list`        | Release steps                                                                                                                                    |
| `clean`                                                                       | See above                                                                                                                                        |

Change detection shrinks to: `git diff` against the merge base, mapped to crates by path, plus three switches (`js`, `website`, `web`). Changes to `Cargo.lock`, the toolchain, `.cargo/`, `xtask` or workflows select everything. The golden-plan machinery of `scripts/impact/` is not ported.

### Outcome of every script and check

| Today                                                                                                             | Outcome                                                                                                                                                                                                            |
| ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `build`, `build:native`, `build:workbench-runtime`, `check-built-package-exports.ts`, `copy-workbench-app-dist-…` | Goes: `cargo build` and `xtask js build`                                                                                                                                                                           |
| `fix`, `check`, `fix:focused`, `check:focused`, `scripts/checks/run-focused.ts`, `focused-validation-*`           | `xtask fix` / `check`                                                                                                                                                                                              |
| `test:*`, `scripts/testing/`, `test:coverage`, `.c8rc.json`                                                       | `xtask test`. Coverage goes (nothing gates on it)                                                                                                                                                                  |
| `test:browser`, `playwright.config.ts`, `tests/browser/` (14 cases)                                               | Goes with Svelte. Area 11 moves the scenarios to `gpui-qa` or comparison scenarios                                                                                                                                 |
| `dev`, `dev:ui`, `desktop:dev`, `gpui:dev`, `gpui:web`, `gpui:lab`, `scripts/development/`                        | `xtask dev`/`server`/`web`/`lab`                                                                                                                                                                                   |
| `desktop:prod`                                                                                                    | `cargo xtask dev --real-home`: the only command that uses `~/.nerve`                                                                                                                                               |
| `transcript-bench`                                                                                                | Goes (drives Svelte over CDP). `gpui-qa` performance guide replaces it                                                                                                                                             |
| `gpui:check-web`                                                                                                  | `xtask check web`                                                                                                                                                                                                  |
| `gpui:web-serve`                                                                                                  | `xtask web-build`                                                                                                                                                                                                  |
| `storage:*`, `migrations:check`, `scripts/storage-migrations/`                                                    | `xtask storage` and the step checksum commands (area 03)                                                                                                                                                           |
| `release:prepare`, `scripts/release/`                                                                             | `xtask release`, `pack`, `verify-packages`; `smoke-*` merge into `verify-packages`                                                                                                                                 |
| `commit-release.ts`, `release-artifacts.ts`                                                                       | Into `xtask release` (publish jobs may stay shell plus `xtask release list`)                                                                                                                                       |
| `scripts/cli/`, `scripts/workspace/`, `scripts/impact/`, `scripts/tsconfig.json`                                  | Goes                                                                                                                                                                                                               |
| `scripts/bench/`, `scripts/benchmarks/`                                                                           | Goes; a benchmark that area 08 or 09 still needs moves to its crate's `benches/`                                                                                                                                   |
| `build-extension-frame-css.ts`, `extension-frame.css`                                                             | `js/` build step writing `ext-frame/` (12.3); goes if area 11's question 1 removes extension UI                                                                                                                    |
| `copy-quick-script-assets.ts`, `copy-extension-assets.ts`                                                         | `js/` build scripts (area 08)                                                                                                                                                                                      |
| `copy-skills-assets.ts`, `skill-reference-assets.ts`                                                              | `xtask` generation of `assets/skills` references (area 04, its package 9); `xtask js build` stages the result                                                                                                      |
| `generate-brand-assets.ts`                                                                                        | `xtask brand-assets` runs it from `js/tools/` (needs `sharp`); outputs are checked into `assets/` and `website/public/`                                                                                            |
| `nerve-gpui/scripts/generate-file-icons.ts`                                                                       | `js/tools/` (input is an npm icon theme)                                                                                                                                                                           |
| `bundle-iosevka.py`, `slant-outfit.py`                                                                            | Stay, next to the fonts                                                                                                                                                                                            |
| `eslint.config.js`                                                                                                | Shrinks to plain TypeScript for `js/` and `website/`; no Svelte plugin                                                                                                                                             |
| `knip.jsonc`, `pnpm knip`                                                                                         | Goes. `tsc` unused checks in `js/`; `cargo-machete` (0.10.1) in the CI lint job for crates                                                                                                                         |
| `tsconfig.json`, `tsconfig.base.json`                                                                             | Base moves to `js/tsconfig.base.json`                                                                                                                                                                              |
| `.oxfmtrc.json`                                                                                                   | Stays; remove Svelte settings and old ignore paths. Formats Markdown, TOML, YAML and TypeScript                                                                                                                    |
| Policy rules kept above                                                                                           | `xtask check policies`, one module per rule with a passing and failing fixture, as today. The crate-graph rule reads `cargo metadata` and enforces the README's edges and [interfaces.md](../interfaces.md) rule 2 |

### `js/` and shipped assets

`js/pnpm-workspace.yaml` with its own lock file; the root has no `package.json`. Overrides, `allowBuilds` and `minimumReleaseAgeExclude` move there, pruned to what remains. Packages: `pi-sidecar`, `migrator`, `sandbox`, `extensions`, `extension-api`, `launcher`, `tools`, plus `extension-sdk` and `ui-kit` if area 11 keeps extension UI. `website/` stays a member through a `../website` entry.

`js/migrator/dist/main.js` is committed (area 03). `.gitignore` excludes `dist/`, so it needs an exception; `.gitattributes` keeps it and `sql/` on LF, and oxfmt ignores it.

**Server package.** `@nervekit/server-<triple>` follows the [shared layout](../interfaces.md#server-package-layout): all shipped files sit beside the binary, found from its own path or from `NERVE_ASSETS_DIR`.

```
nerve-server[.exe]
manifest.json            version and file list; the server refuses another version
pi-sidecar/  migrator/
skills/  guides/  sandbox/  extensions/
web/                     browser client release build, brotli, with sw.js
ext-frame/               if extension panels stay
third-party licences
```

`xtask js build` stages the same tree without the binary into `target/assets`, with its `manifest.json`; `xtask pack` writes the final one. `xtask dev`, `server` and `web` set `NERVE_ASSETS_DIR=target/assets` (an inherited value is removed first). Rust tests that need a JavaScript bundle read `target/assets` and fail with "run `cargo xtask js build`". `nerve-web-serve` keeps embedding the browser build (`NERVE_WEB_DIST`).

### Development workflow

Same slots, ports, copy rules and ownership rules as today (table above); the removed variables now include `NERVE_ASSETS_DIR`. `dev` and `server` set `NERVE_DESKTOP_DEV_SLOT=N`; `NERVE_DEV_SCRIPTED_PROVIDER` is inherited. Commands are in the `xtask` table. `.nerve/launches/definitions.json`: `desktop-dev-slot-N` and `gpui-dev-slot-N` become `cargo xtask dev --slot N`; `workbench-ui` goes; `website-dev` becomes `pnpm --dir js --filter @nervekit/website dev`. Keep the folder and definition ids. The slot's Electron profile directory goes. Worktrees have their own `data/`; copy slot 3 into them only as [verification.md](../verification.md) describes.

### Comparison runner and fake provider

Modules `crates/xtask/src/{compare,fake_provider}/`. The runner speaks plain HTTP, WebSocket and JSON and uses no `nerve-*` crate, so a fault in the new contracts or protocol code cannot hide itself. It runs on Linux, macOS and Windows. Dependencies behind the `compare` feature: `tokio`, `axum` 0.8.9, `tokio-tungstenite` 0.30.0, `rusqlite` 0.44.0 (bundled), `json5` 1.3.8, `similar` 3.3.0, `process-wrap` 11.1.0 (process groups and Windows job objects).

Setting up the reference: [crates/xtask/README.md](../../../../crates/xtask/README.md#the-reference).

**The two servers.**

- Reference: `node <ref>/packages/workbench-server/dist/main.js`. `<ref>` is `.nerve/worktrees/reference` of the main checkout (found through `git rev-parse --git-common-dir`), or `--reference`. The runner checks that its HEAD is `rust-migration-base` and that `dist` exists. `--reference-server <path>` uses the server of a published 0.44.x package instead, for the [way back](../verification.md#the-way-back). It never builds or writes there.
- Candidate: built once; `nerve-server` and `target/assets` are copied into the run directory, so another agent's rebuild cannot change a run. `--candidate <path>` overrides it.
- `--self` uses the reference on both sides. Any difference is a nondeterminism or normalisation fault. Every new scenario must pass it first.
- `--candidate-only` runs the steps and their `wait`s on the new server alone, with no reference. It is the skeleton CI job.
- **Way-back check, after every comparison scenario:** the reference starts on the home the new server leaves and runs the read operations in `scenarios/_way-back.json5`: every conversation's full history and tool calls, and every document. Any error fails the run. Areas add their readers to that file.

**Homes, ports and isolation.**

1. A run claims two slots from 60–99 with a machine-wide file lock (`std::fs::File::lock`) on `<temp dir>/nerve-compare/slot-N.lock` and checks that their ports are free. Homes are `data/storage-N` of the current checkout; ports follow the slot rule. Paths and ports have equal length on both sides, so length limits cut alike.
2. The fixture home is built once: the reference starts on an empty home, runs the scenario's `setup` and stops. The runner copies the result to both slot homes, so both start with the same ids. With `source: "slot3"` the fixture is instead dev slot 3 of the main checkout, copied with `nerve-server storage copy` (no OAuth sign-ins) under a file lock on the source, because the copy takes its lock without waiting. Such a scenario creates a temporary project and never opens a copied one.
3. The sides run one after the other. Project directories and the fake `HOME` (user skills, git config) are recreated at the same paths for each side, so prompts and path digests match.
4. The environment is built from nothing: slot variables, `HOME` and XDG paths in the run directory, `PATH` with scenario stubs first, `TZ=UTC`, `LANG=C.UTF-8`, `NERVE_OAUTH_REFRESH=off`, `NERVE_SHUTDOWN_ON_STDIN_CLOSE=1`, `NERVE_COMPARE_RUN=<id>`. No provider keys, no cgroup variables. On Windows also `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP` in the run directory, and the system's `SystemRoot`, `ComSpec` and `PATHEXT`.
5. `HTTP_PROXY` and `HTTPS_PROXY` point at a proxy of the runner that refuses and records everything but loopback. An attempted outside request fails the run.
6. Cleanup stops the server it started (stdin close, then kill) and the rest of its process group or job object. On Linux it also stops processes that left the group and carry this run's `NERVE_COMPARE_RUN`. Nothing else.

Slot homes move to `target/compare/<run>/` when a run fails or has `--keep`, else they are deleted. Agents share only the read-only reference worktree and the slot locks.

**Scenarios** are `crates/xtask/scenarios/<area>/<name>.json5`, written by the owning area.

```json5
{
  setup: [/* steps run once on the fixture: provider, model, project */],
  provider: [
    {
      when: { lastUser: "list files" },
      respond: {
        text: ["I will "],
        gate: "mid",
        toolCalls: [{ id: "call_1", name: "ls", args: {} }],
      },
    },
    { when: { toolResultFor: "call_1" }, respond: { text: ["Done."] } },
  ],
  steps: [
    { connect: "conversations" },
    {
      rpc: { on: "conversations", method: "…", params: {} },
      bind: { conv: "$.result.id" },
    },
    { subscribe: { on: "conversations", stream: "${conv}" } },
    { wait: { gate: "mid" } },
    { disconnect: "conversations", abrupt: true },
    { release: "mid" },
    { wait: { providerRequest: { index: 1 }, timeout: "20s" } },
    { connect: "conversations" },
  ],
  approved: [],
}
```

| Step                           | Does                                                                                                                                                                          |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `connect`, `disconnect`, `raw` | `/ws/workbench` or `/ws/conversations` with any credential; hello, ready and heartbeats are automatic. `abrupt` drops the socket. `raw` sends exact frames                    |
| `rpc`                          | An operation over either WebSocket or `/api/protocol/v1`; `expect: ok` (default) or an error code                                                                             |
| `http`                         | Method, path, headers, body; no auth, local token, device bearer or cookie; chosen `Host` and `Origin`; also the TLS port                                                     |
| `subscribe`, `stallReading`    | Subscription from a cursor; a client that stops reading                                                                                                                       |
| `wait`                         | An event, notice, response, file, database row, provider request or gate, matched by partial JSON, with a timeout. There is no sleep step                                     |
| `release`                      | Opens a provider gate                                                                                                                                                         |
| `server`                       | `stop` (stdin or SIGTERM), `kill` (SIGKILL), `start`, `expectExit`. `start: { with: "other" }` starts the other implementation, on the candidate side only: the way-back test |
| `fs`, `exec`                   | Write, corrupt or delete files in the home or project; run a command in the project                                                                                           |
| `snapshot`                     | Record files and database now. One is automatic after the final graceful stop                                                                                                 |

`bind` takes values from a reply or event; `${name}` uses them later, per side. Approvals and answers are `rpc` steps after a `wait` that bound the interaction id. A step that fails on the reference is a scenario error, not a difference. `expect` may be given per side for an approved change. `source`, `platform` and `stubs` (canned HTTP services, programs on `PATH`) are top-level keys. `platform: true` marks the scenarios for tools, shell, files and startup; they also run on macOS and Windows. Each side is compared with the other on the same system only, never across systems; Windows skips file modes, and `stop` is stdin close there.

**Fake provider.** One listener per run, kept open for both sides, with its state and log reset between them, so `baseUrl` is the same on both. `setup` adds it to both servers as ordinary custom providers, one per wire format:

| `api`                                     | Encoded                                                                                          |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `openai-completions`                      | SSE chunks, tool-call argument deltas, reasoning fields, usage, `[DONE]`                         |
| `openai-responses` (also the Azure shape) | Typed SSE events, reasoning items, function calls                                                |
| `anthropic-messages`                      | `message_start` to `message_stop`, thinking with signature, `tool_use` input deltas, cache usage |
| `google-generative-ai`                    | `streamGenerateContent` SSE, function calls, thought parts                                       |

Other APIs have no encoder. A `raw` reply (status, headers, chunks) covers a single case; Bedrock stays with area 06's package check.

- A rule matches on request content (model, last user text, system text, tool result id), not on arrival order, because titles and classification run beside turns. `times` limits a rule. A request that matches no rule gets a 500 and fails the scenario.
- A reply lists thinking, text and tool-call chunks, usage and stop reason. Ids come from the script.
- Pace: `chunkBytes` (may split a UTF-8 character or an SSE line), `delayMs`, and named `gate`s. Gates let a scenario stop, disconnect or kill at an exact point.
- Errors: a status with headers such as `retry-after`, usage-limit and context-overflow bodies, an error inside the stream, a cut after N chunks, a stall.
- Every request is recorded in order: method, path, headers, raw body bytes, and whether the client closed early.
- It also serves a fake OAuth2 service (code, device, refresh with rotation, errors) for extension account definitions whose URLs a fixture can set. pi's built-in sign-ins have fixed URLs; area 06 tests them in the sidecar.

**Normalisation.** Each side has one placeholder map, filled in the order values first appear in replies and events, then applied to every surface.

| Value                                                | Becomes                                                  |
| ---------------------------------------------------- | -------------------------------------------------------- |
| Prefixed ids, UUIDs                                  | `<conv#1>`, `<uuid#2>`                                   |
| Times, dates, durations, PIDs, versions              | `<time>`, `<date>`, `<duration>`, `<pid>`, `<version>`   |
| Home, ports, run directory                           | `<home>`, `<port>`, `<run>`                              |
| Tokens, pairing codes, certificates, ciphertext, IVs | `<secret#1>`, so equality within a side is still checked |

Digests are not replaced: stored approvals and trust hashes must match. Any other replacement is a rule with a selector and a reason, in the scenario or `scenarios/_normalize.json5`.

| Surface                 | Compared as                                                                                                                                                                   |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Replies, HTTP responses | Status, listed headers, JSON value; error code and message exactly                                                                                                            |
| Events, notices         | Order within each stream and channel; transient previews reduced to their last value                                                                                          |
| Provider requests       | Body text in received key order, and headers except `host`, `content-length`, `user-agent` and SDK telemetry. This is the prompt and cache check                              |
| Files                   | Tree, kind, mode; JSON and JSONL by value, settings documents also byte for byte; other files by hash. Ignored: locks, WAL, `daemon.json` after stop, logs unless a step asks |
| Database                | `sqlite_master` text, then rows per table with JSON columns parsed, ordered by primary key after replacement                                                                  |
| Project                 | `git status`, `git log`, file contents                                                                                                                                        |

A list is compared without order only through an `unordered` rule with a reason.

**Approved differences** are in the scenario file, or in a file it includes for one that holds everywhere:

```json5
approved: [{ at: "replies/*/error/message", kind: "changed", reason: "Schema error wording", ref: "01 behaviour table" }]
```

`at` names a surface and a path; a whole surface cannot be approved. `reason` and `ref` are required. Dropped behaviour (`kind: "drop"`) also needs `approvedBy` naming the user. An entry that matched nothing fails the run, so approvals do not go stale.

**Report.** Exit 0 pass, 1 differences, 2 scenario or harness error. `target/compare/<run>/report.md`, summarised on stdout, gives: scenario and step; surface and selector; a diff of the two normalised values; for provider requests the first differing byte; the last frames of each side; server stderr tail and error log lines; refused outside requests; approvals used; paths of the raw captures and homes; and the command to run it again. Keys and tokens are redacted, because copied homes hold real API keys.

`--coverage` lists operations and routes from the inventory that no scenario calls; [verification.md](../verification.md#comparison-runner) requires none.
**In CI.** Besides the runner's unit tests:

- `skeleton`: from step 0c, `compare skeleton --candidate-only` on Linux on every push to `rust-migration` and every pull request. One conversation: connect, prompt, `read` through a real permission check, streamed answer. It stays after the release.
- `compare-platforms` (phase 3): `compare --platform` on macOS and Windows runners. It checks out the pushed tag `rust-migration-base`, builds it and caches it by tag commit and system.

After the stable release the reference comparison is deleted with the reference; the fake provider and `--candidate-only` stay.

### Writing comparison scenarios

A scenario is `crates/xtask/scenarios/<area>/<name>.json5`. Files starting with `_` are only included by others. Start from `12/turn.json5`; `12/_setup.json5` gives a fake custom provider (`fake` / `fake-model`), a project (`proj_compare`, directory `${project}`, with `notes.txt`) and a supervised conversation (`conv_compare`).

```sh
cargo xtask compare 12/turn --self                                # first: must pass, repeatedly
cargo xtask compare 12/turn --candidate target/agents/02/debug/nerve-server
cargo xtask compare --all --self
cargo xtask compare --list        # and --coverage, after `cargo xtask inventory`
```

| Key         | Content                                                                                                    |
| ----------- | ---------------------------------------------------------------------------------------------------------- |
| `include`   | Files merged in first; this file's provider rules are tried before theirs                                  |
| `setup`     | Steps run once on the reference. Both sides start from a copy of the result, so ids match                  |
| `provider`  | Rules `{ when, times?, respond }`, first match wins                                                        |
| `steps`     | What both servers do                                                                                       |
| `needs`     | Operations used besides those in `rpc` steps. A candidate that lacks one is reported `not yet`, not failed |
| `approved`  | `{ at, kind, reason, ref, approvedBy? }`; `kind: "drop"` needs `approvedBy`                                |
| `normalize` | `{ at, rule, reason }` with `ignore`, `drop`, `unordered` or `lastOnly`                                    |

`when`: `lastUser` (the newest message is the user's and contains this), `toolResultFor` (the newest is the result of this call), `model`, `system`, `body` (substrings). `respond`: `thinking`, `text`, `toolCalls`, `usage`, `stop`; pacing `gate`, `gateAfter`, `delayMs`, `chunkBytes`; faults `status` with `headers` and `body`, `streamError`, `cutAfter`; `raw` for a wire format without an encoder.

| Step      | Example                                                                                                                                                                                           |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Operation | `{ rpc: { on: "conversations", method, params }, expect: "ok", bind: { id: "$.id" } }`. `on` is `conversations` (default) or `workbench`; `expect` is `ok`, an error code, `any`, or one per side |
| HTTP      | `{ http: { method, path, body, headers, auth: "none" }, expect: 200 }`                                                                                                                            |
| Sockets   | `{ connect: "conversations", as: "second" }`, `{ disconnect: "conversations", abrupt: true }`, `{ subscribe: { stream } }`, `{ raw: { text } }`                                                   |
| Wait      | `{ wait: { event \| gate \| providerRequests \| file \| db, match? }, timeout: "30s", bind }`. `db` is SQL; a row matching `match` ends the wait. There is no sleep                               |
| Gate      | `{ release: "mid" }`                                                                                                                                                                              |
| Server    | `{ server: "stop" \| "kill" \| "start" }`, `{ server: { start: { with: "other" } } }`                                                                                                             |
| World     | `{ fs: { write, content } }`, `{ fs: { remove } }`, `{ exec: ["git", "init"] }`, `{ snapshot: "name" }`                                                                                           |
| Loop      | `{ forEach: "${list}", as: "item", do: [ … ] }`                                                                                                                                                   |

`${project}`, `${home}`, `${userHome}`, `${fake}` and every bound name can be used in any string. Wait for what proves a state (a database row, a gate, a request count) before the next action, or `--self` will be flaky. Before a disconnect, a server stop or kill, and at the end, the runner waits until no event has arrived for half a second. Add the reads of your own stored data to `_way-back.json5`: the reference runs them on the home the candidate left.

**Read scenarios.** `scenarios/reads/` calls the read operations on a home with content (`reads/_home.json5`: a git project, conversations with tool calls, an approval, a fork, a background command, a note, a skill, a launch definition), one file per domain, so an area can run its own early: `cargo xtask compare reads/git --candidate <server>`. Not covered yet, because they need an area's setup or the network: the `extensions.ui.*` reads that name a contribution, `mcp.servers.review`, `agentConfiguration.repairPreview` and `status.latestRelease.get`. GitHub reads only show what a repository without a GitHub remote answers. The reference fails to validate its own `storage.info` answer in a comparison home, so that call takes any answer. The owning area extends its file.

An `rpc` step without `on` uses the channel that offers the operation. The servers get only the system's programs and `node` on `PATH`, and `agent-browser` is stubbed as absent.

A candidate that does not start is a failure. `not yet` means it started but does not offer an operation in `needs` or in an `rpc` step.

A failure names the step or the surface path (`replies/3/reply/ok/title`, `provider/1/body`), shows both values around the first differing byte, and writes `target/compare/<run>/report.md` next to each side's `capture.json`, home and the server logs. `--keep` keeps a passing run too.

### Inventory

Package 12.13 writes `cargo xtask inventory`. The lists in [verification.md](../verification.md#inventory) are read from the reference. For **text the model reads**:

- A script in `js/tools` parses the reference's TypeScript with the compiler it already has, and lists every string literal and static part of a template literal in non-test sources of `tools`, `harness`, `conversation-core`, `workbench-server` and the wrappers of `native`, with file and line. Shipped Markdown and other text assets are listed as whole files with a hash.
- `xtask` collects the unescaped string literals of the backend crates (`syn` 3.0.10) and of `js/`, and the files of `assets/`.
- A text of two words or more must appear byte for byte in that corpus. `format!` placeholders and template holes split both sides. Single words are left to the comparison scenarios.
- The only other way is an entry in `crates/xtask/inventory/dropped-texts.json5` with text, source, reason and area. An entry that matches nothing fails.
- The report groups what is missing by source file and area. Phase 1 ends when it is empty.

### npm packages

| Package                                                | Holds                                             | Depends on (exact version)              |
| ------------------------------------------------------ | ------------------------------------------------- | --------------------------------------- |
| `@nervekit/server-<triple>` ×6 (new)                   | Server, sidecar, migrator, browser client, assets | none                                    |
| `@nervekit/gpui-<triple>` ×6 (first publish)           | `nerve-gpui`                                      | none                                    |
| `@nervekit/web-linux-{x64,arm64}` (first publish)      | Static `nerve-web-serve`                          | none                                    |
| `@nervekit/desktop`                                    | `launcher` desktop entry                          | optional: all server and gpui packages  |
| `@nervekit/web` (first publish)                        | `launcher` web entry                              | optional: linux server and web packages |
| `extension-api`, and `ui-kit`, `extension-sdk` if kept | As today                                          | As today                                |

Triples: `linux-x64-gnu`, `linux-arm64-gnu`, `darwin-x64`, `darwin-arm64`, `win32-x64-msvc`, `win32-arm64-msvc`. `native-*` packages get no new versions; old ones stay (never unpublish). The `-gpui` versions and the `next-gpui` track go. The base 0.44.x release publishes `next-gpui`; point it at the first Rust version, then remove the tag after the stable release.

**Launchers** are plain Node with no dependencies, in `js/launcher`:

- Check `process.versions.node >= 24`; print what to install.
- Resolve the platform packages; on a missing one keep today's message. On Linux without glibc say that musl is not supported.
- Restore the executable bit; when `chmod` fails (root-owned global install) print the path and command instead of a stack.
- Desktop: `nerve-gpui --server <server binary> <args>`, `NERVE_NODE=process.execPath`. Flags are not translated in JavaScript; `nerve-gpui` accepts them (area 11).
- Web: run `nerve-server web --web-serve <path> <args>` with `NERVE_NODE`; `pair` is passed through as `nerve-server web pair`.
- Remove `NERVE_DEV_SCRIPTED_PROVIDER`, `NERVE_DESKTOP_DEV_SLOT` and `NERVE_ASSETS_DIR` from the child environment.
- `--version` prints `<name> <version>`; `--help` lists the flags.
- macOS, if the user accepts it (area 11 question 5): the desktop launcher writes an unsigned `Nerve.app` around `nerve-gpui` in a user directory and starts it from there.

The logic behind `@nervekit/web` is area 02's (`nerve-server web` and `nerve-server pair`). `nerve-web-serve` only serves files.

### Delivery concerns

**Dist-tags.** `next` = staging, `latest` = stable, as today, for all packages. Version stays plain SemVer and a published version is never reused. So, for example: 0.44.3 from the base commit (the way back), 0.45.0 to `next` from the branch, 0.45.1 to `next` from `main`, then stable.

**Existing Electron user.** `npx @nervekit/desktop@latest` after promotion opens the native client on the same home.

| Sees                                                                                           | Handling                                                                                                                                                |
| ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Same projects, conversations, accounts                                                         | No layout or schema change (decision 10)                                                                                                                |
| Window size, zoom, drafts and layout kept by the old clients are reset                         | Release notes                                                                                                                                           |
| Remote server credentials (Electron `safeStorage`) are lost                                    | Pair again; release notes. Area 11 stores new ones in the OS keychain                                                                                   |
| Pairing of phones and browsers that used the Svelte app                                        | Pair again (area 11); release notes                                                                                                                     |
| Tray icon and close-to-tray                                                                    | Area 11 builds them (its question 2); release notes if not                                                                                              |
| An Electron window still open holds an old daemon; the new client accepts only its own version | `nerve-gpui` must say "Quit the other Nerve first" (area 11)                                                                                            |
| Missing Linux libraries                                                                        | Launcher prints them. `nerve-gpui` links `libxcb`, `libxkbcommon`, `libxkbcommon-x11`, `libasound` and loads Wayland, fontconfig and Vulkan at run time |
| Electron download no longer happens                                                            | Nothing to do; `ELECTRON_*` and `NERVE_ELECTRON_*` variables are ignored                                                                                |

**Platform baselines.**

| Platform       | Baseline                                                                                                                                                                                                                                                                                                          |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Linux          | glibc 2.39. This is today's floor: published `native-*` 0.44.2 needs `GLIBC_2.39`. `verify-packages` fails on a higher symbol version. Build on `ubuntu-24.04` and `ubuntu-24.04-arm`, **named explicitly**, because `ubuntu-latest` is now 26.04. The x64 pin is fixed in the base before the migration; port it |
| Server linkage | Dynamic glibc (`ort` loads ONNX Runtime with `dlopen`); `nerve-web-serve` stays static musl                                                                                                                                                                                                                       |
| macOS          | Node 24's floor. Keep Rust's default deployment target (value not verified)                                                                                                                                                                                                                                       |
| Windows        | 10 or newer, as Node 24 (not verified for GPUI)                                                                                                                                                                                                                                                                   |
| Node           | 24 or newer                                                                                                                                                                                                                                                                                                       |

A local Linux build here needs glibc 2.44, so local tarballs are never published. Runners: `macos-15-intel` (x64), `macos-15` (arm64), `windows-latest`, `windows-11-arm`.

**Executable bits.** Artifact upload drops modes, so `xtask pack` sets 0755 itself before `npm pack` and `verify-packages` checks the tar header. Launchers restore it.

**Skipped optional dependencies** (`--omit=optional`, interrupted install, lock file from another platform): the launcher message names the package and says to reinstall. Smoke test it.

**New package names.** Trusted publishing needs an existing package. Fifteen names are new, and nine are needed **before the base release**: `main` already packs and publishes `web`, `web-linux-*` (2) and `gpui-*` (6) (`release-artifacts.ts`, `releasePackages`), and none exists on npm. Without them the 0.44.x publish stops after the earlier packages. The `server-*` names (6) are needed before the first `next` from the branch. The maintainer publishes each, by hand, as a `0.0.1` placeholder that only prints "not released yet" (`npm publish --access public --tag bootstrap`), then adds the trusted publishers (`release-publish.yml`: publish; `release-promote.yml`: dist-tag). npm may also put a first publish on `latest` (not verified); Publish and Promote move the tags.

**Unsigned binaries.** Files unpacked by npm carry no macOS quarantine attribute or Windows mark-of-the-web, so Gatekeeper and SmartScreen should not prompt (not verified on real machines). Apple Silicon needs an ad-hoc signature, which the linker adds on a native build: build on macOS and do not modify the binary after linking. Antivirus or Smart App Control may block unsigned Windows programs; document it. No signing or notarisation, as today. macOS notifications need an app bundle ([native-platforms](../../native-platforms.md); area 11 question 5).

**Smoke tests** (`xtask verify-packages`, on the packed tarballs, Ubuntu x64 and arm64, both macOS, both Windows):

1. Tarball inventory, manifest fields (`os`, `cpu`, `libc`, pins, `repository`), no source maps or `node_modules`.
2. Isolated `npm install --ignore-scripts` with `overrides`; only host packages installed.
3. Launcher `--version` and `--help`; `nerve-gpui --help`.
4. Start the installed server headless on a temp home and free port: health, the served web page, protocol handshake, one operation, a `quick_script` run, migrator on a small old-home fixture. The sidecar starts and cancels every provider's OAuth flow and loads Bedrock (area 06). Stop by PID.
5. Linux: installed `@nervekit/web` starts, pairs and stops.
6. Install with `--omit=optional` shows the message.
7. Linux: glibc symbol check.

Arm64 jobs run 2–5 natively. Today only x64 Ubuntu, Windows and macOS arm64 install; the added runners close that gap.

**Checksums.** `SHA256SUMS` over all tarballs on the draft release, verified before publish, with npm provenance. No separate checksums inside packages.

### CI and release workflows

`ci.yml` keeps the triggers, `workflow_call` with `ref`, concurrency rules and the job name **`CI / Gate`** (branch protection may require it). Phase 0 adds pushes to `rust-migration` to the triggers, because packages are merged there without a pull request.

| Job                 | Runs                                                                                                                                                                                                                                       |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `changes`           | `cargo xtask ci-plan` (a plain `cargo run`, cached)                                                                                                                                                                                        |
| `lint`              | fmt, Clippy `-D warnings` on the whole workspace, policies, `cargo machete`, oxfmt, `js` type check and eslint, `xtask gen-ts` with no diff (area 01), `xtask storage migrator-check` (area 03)                                            |
| `web`               | `xtask check web` (replaces `gpui-web.yml`)                                                                                                                                                                                                |
| `test`              | `cargo test` for affected crates and `js` tests on Ubuntu, Windows, macOS; full nightly and from Cut. Includes the engine's random-order test, with more seeds nightly (area 05). Ubuntu installs the GPUI packages from `release-cut.yml` |
| `skeleton`          | One conversation through the new server ([above](#comparison-runner-and-fake-provider))                                                                                                                                                    |
| `compare-platforms` | macOS and Windows comparison scenarios, phase 3 to the stable release                                                                                                                                                                      |
| `package`           | When packaging paths change and from Cut: host tarballs and `verify-packages`                                                                                                                                                              |
| `website`           | Website check and build                                                                                                                                                                                                                    |
| `gate`              | Fails unless all above passed or were skipped by plan                                                                                                                                                                                      |

`codeql.yml`: same languages; TypeScript now means `js/` and `website/`. `dependabot.yml`: unchanged.

`release-cut.yml`: prepare → CI, `builds` matrix (server and gpui for six triples), `web-builds`, `js` bundles → pack on Ubuntu → install smoke matrix → extension packages → finalize → cleanup. `release-publish.yml` and `release-promote.yml` keep their shape; package list and order come from `xtask release list` (platform packages, launchers, `extension-api`, `ui-kit`, `extension-sdk`). The GPUI track goes.

**Which branch releases what.** A workflow run uses the files of the branch or tag it is started from, so each line has its own workflows. The file names stay the same, because npm trusted publishers name them.

| Release                                       | Started from           | Workflows                           |
| --------------------------------------------- | ---------------------- | ----------------------------------- |
| Base 0.44.x and urgent fixes before the merge | `main`                 | Today's, with the two changes below |
| `next` in phase 3                             | `rust-migration`       | New (12.8)                          |
| `next` and stable in phase 5                  | `main` after the merge | New                                 |
| 0.44.x fixes and rollback to 0.44             | `release/0.44`         | Today's, kept                       |

Two changes to today's TypeScript tooling, made on `main` before the base is tagged (12.0):

1. `release-cut.yml` accepts `main`, `release/0.44` and `rust-migration` for a real release, and finalize fast-forwards the branch it was started from, not always `main` (lines 45-48 and 445-457). The new workflow does the same and drops `rust-migration` after the merge.
2. `release-publish.yml`: when the current `next` of `@nervekit/desktop` is higher than the version being published, staging uses the tag `staging-0.44` instead of `next`.

The maintainer lets the `release` environment and the branch rules accept the two branches (their current settings are not verified). Merges into `rust-migration` pause during a cut, because finalize fails when the branch moved.

While the old packages are still under `packages/` (until phase 4), `release prepare` on the branch also bumps their `package.json` versions, and `pack` takes `extension-api`, `ui-kit` and `extension-sdk` from there.

`xtask release prepare`: plain SemVer above current, tag free, clean tree; bumps the workspace version, `Cargo.lock`, `js` manifests; releases draft home-migration steps through area 03's command.

### Website, skills and documentation

| Item                                                                                                            | Outcome                                                                                                                                                                                                  |
| --------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `packages/website`                                                                                              | Moves to `website/`. `check-content.ts` stops importing `scripts/cli`. `check-token-parity.ts` compares with `ui-kit`'s `theme.css` in `js/`; if `ui-kit` is removed it needs `nerve-ui`'s theme source  |
| Screenshot pipeline (`website/scripts/screenshots`, `workbench-server/scripts/seed-demo-home.ts`, `demo-data/`) | Drives the Svelte app. Keep current images at removal. Before stable: rebuild with a demo-home seeder (`xtask demo-home`) and the `gpui-qa` driver                                                       |
| Website content                                                                                                 | Rewrite `developers/*`, `operations/*`, `start/install`, `troubleshooting/*`, `reference/cli-environment`, shortcuts and anything naming Electron, browser features GPUI lacks, or pnpm                  |
| `.nerve/skills/gpui-qa`, `gpui-mock`                                                                            | New paths and commands; drop the Electron mention                                                                                                                                                        |
| `.nerve/skills/nerve-qa`                                                                                        | Merged into `gpui-qa`. `copy-secrets.ts` imports server and migration TypeScript, so it becomes `cargo xtask storage copy-secrets` (a hidden server subcommand), which skips OAuth sign-ins unless asked |
| `.nerve/skills/nerve-debug`                                                                                     | Update paths to code; logs and database are unchanged. Keep `nerve_debug.py`                                                                                                                             |
| `docs/ui/`                                                                                                      | Rules that still hold go to the GPUI design system document; `ui-kit` rules stay with `ui-kit` (area 11). The rest is deleted                                                                            |
| `docs/architecture/`                                                                                            | Each area rewrites its own pages; 12 checks no link points to a deleted path (`codebase.md` is rewritten by 12)                                                                                          |
| `docs/runbooks/release.md`, `scripts/README.md`, `CONTRIBUTING.md`, `README.md`, `AGENTS.md`, `SECURITY.md`     | Rewritten; `scripts/README.md` becomes `crates/xtask/README.md`                                                                                                                                          |
| `docs/runbooks/full-qa-plan.md`, `performance-diagnostics.md`, `storage-migration.md`                           | Rewritten for the new commands (QA plan with area 11)                                                                                                                                                    |
| `docs/proposals/native-*.md`                                                                                    | Area 11 keeps or removes; `docs/proposals/rust-migration/` is removed after sign-off                                                                                                                     |

### Decisions made while implementing

- **0a, workspace.** `nerve-native` stays one `cdylib` crate with its package name until area 09 splits it. `packages/native` keeps its npm package, scripts and `prebuilds/`; impact and focused checks map `crates/nerve-native/` to it, and other `crates/` and `assets/` paths select no TypeScript package. `assets/app-icon/256x256.png` is a tracked copy; the 0.44 build keeps reading `desktop-shell`. The lock files were merged, not re-resolved, because `gix` needs the yanked `bisync` 0.3.
- **0a, dependencies.** `[workspace.dependencies]` holds what the area plans name; all resolve on Rust 1.100.1 with permissive licences (MPL-2.0 for `nucleo-matcher`, already shipped). Not declared, because the plans keep those behaviours in JavaScript or by hand: an HTML-to-Markdown, shell parser, JSON Schema validator or `which` crate. `[workspace.lints.cargo]` allows unused workspace dependencies; each crate has `[lints] workspace = true`, or Cargo warns.
- **0a, `xtask` and CI.** `dev` runs today's `pnpm gpui:dev` until the Rust server exists. `check [rust] [desktop] [web]` checks everything named (the change-based `check` is 12.1); `test` runs the default members, `test --full` adds the clients. `.github/workflows/rust.yml` runs them on three systems and replaces `gpui-web.yml`; `ci.yml` also runs on pushes to `rust-migration`.
- **12.0.** The dist-tag rule is `publishDistTag` in `scripts/release/release-artifacts.ts`, and it guards `latest` and `next-gpui` as well as `next`: a fix on an older line goes to `staging-X.Y`, `stable-X.Y` or `next-gpui-X.Y`. A stable publish of an older version does not take GitHub's "latest". The GPUI icon stays where the old build reads it and is un-ignored, so the fix can be picked onto `release/0.44`. The `github-pages` environment must also accept `release/0.44`, because Promote deploys the website.
- **12.13.** `node js/tools/reference-texts/inventory.ts [--reference DIR] [--out DIR]` writes one JSON file per list to `target/inventory/reference` (generated, not checked in). Computed lists are read by importing the reference's source through `tsx` with `@nervekit/*` mapped to `src`, so the reference needs installed `node_modules` but no build. `contracts` is added to the model text roots, because its validation messages reach the model. The comparison with the Rust side (`dropped-texts.json5`, `xtask inventory`) is not written yet.
- **12.5.** `xtask compare` and `fake-provider` are behind the cargo feature `compare`; plain `xtask` runs itself again with it. The reference runs a scenario's `setup` once and both sides start from a copy. Linux only for now. Not built yet, to be added by the package that first needs it: `source`, `platform` and `--platform`, `stubs`, `stallReading`, `expectExit`, `--reference-server`, and the `skeleton` CI job. A server publishes events after it writes rows, so the runner waits for the sockets to be quiet; without it `--self` was flaky.
- **12.13 comparison.** `node js/tools/reference-texts/compare.ts` (after `cargo xtask inventory`) reports what has no counterpart into `target/inventory/missing.json`; `crates/xtask/inventory/dropped-texts.json5` holds the explained items, one entry per text read on both sides. What is still reported is unexplained.
- **12.14.** `js/launcher` holds the launchers (package 12.4's part). `node js/launcher/proof/run.mjs` installs them with stand-in binaries from a local registry and runs them with `npx`; `.github/workflows/proof-npx.yml` does so on Linux, macOS and Windows when `js/launcher` changes on `rust-migration`. Result: linux-x64 passes; macOS arm64 and Windows wait for the first push. Delete the proof and the workflow after that.

- **12.2, 12.6.** `xtask server`, `dev`, `web` and `lab` own the slots. `web-build` replaces `build-web.ts` (brotli runs in Node, so `xtask` gains no dependency). `storage copy|rehearse|validate-history|migrator-check` are area 03's; `copy-secrets` has its own module and calls `nerve-server storage copy-secrets`.
- **12.7.** CI has a `package` job (this platform's tarballs, debug builds) selected by `js/launcher` and licence configuration changes. `compare-platforms` is not written: the runner is Linux only.
- **12.8.** `xtask release list|checksums|verify|dist-tag|prepare|commit` replaces the release scripts on this branch; `scripts/release/` stays for removal. `prepare` refuses a draft migration step instead of releasing it, because the first Rust release adds none. The GPUI `-gpui` track is gone: `gpui-*` are ordinary release packages. Publish builds `xtask` in the job without `id-token` and passes the binary on.

### To verify

Written, compiled with `cargo check`, not run (stage 2):

- Unit tests of `release` and `copy_secrets`, and the `package` case in `plan`.
- `xtask server` and `dev` on a slot to healthy and a clean stop. `dev` attaches the client to a server it starts, because `nerve-client` still launches servers through `node` (area 11).
- `xtask web-build` (development, `--release`, `--npm` with the musl targets): the page it writes loads in a browser. `xtask web` needs `nerve-server web`, which does not exist yet (areas 02, 11).
- `xtask pack web`, and `verify-packages` with the server, gpui and web tarballs. Licences were packed with cargo-about 0.7.1; the workflows install 0.9.3.
- `release prepare` on a clean copy: that each manifest is rewritten and `cargo update --workspace --offline` changes only workspace entries. `release commit` has never talked to GitHub.
- Every workflow on GitHub (actionlint only): CI, a dry run of Cut on six platforms, Publish, Promote, and the npx proof on macOS and Windows.
- The skills on the new stack (12.9). `nerve-qa` is not merged into `gpui-qa` until `copy-secrets` has its server side.
- The comparison of every scenario with the new server.

Maintainer, before the first `next`: the six `server-*` placeholders and trusted publishers, the `web-*` and `gpui-*` ones if missing, and the `release` and `github-pages` environments and branch rules.

### Phase 3: `next` from the branch

The old code is still there. Preconditions: the Installed and Platforms levels of [verification.md](../verification.md#levels) pass; the 0.44.x from the base is published and stable; all fifteen names and publishers exist.

1. Cut 0.45.0 from `rust-migration`: dry run, then real. Merges pause.
2. Publish `staging` from the tag. `next` moves to Rust; `latest` stays on 0.44.x.
3. The user, or a named tester, installs with `npx` on real Linux, macOS and Windows machines and on Android and iOS phones, first on a copied home, then for daily work.
4. Way back: the published 0.44.x package opens a copy of a real home that the Rust server used.
5. Fix forward with new patch versions from the branch. Do not run Promote for any of them.

To leave `next`, a user quits Nerve and runs `npx @nervekit/desktop@latest`.

### Phase 4: removal

One agent, on `rust-migration` (together with area 11's package 14), after every box in [verification.md](../verification.md#sign-off) is ticked. One commit per step; `cargo xtask check` and `test --full` pass after each.

1. Run `cargo xtask inventory` a last time against the reference and store the report in the pull request.
2. Create `release/0.44` at the tip of `main`: the base plus any urgent fixes, with today's workflows. Check it with a dry run of Cut. Later 0.44 fixes go there.
3. Check [area 11's rescue list](11-clients.md#what-is-deleted-and-what-is-rescued-first). Its package 1 and step 0a have already moved icons, sounds, PWA icons, the file icon manifest and theme tests; the workspace must build with `workbench-app` and `desktop-shell` moved away. The GPUI launcher and its platform test are in `js/launcher`. The brand generator, browser scenarios, design rules and website screenshots have their new homes. Each old client test is marked ported or not needed in the inventory.
4. Move what else survives, with its tests: `workbench-server/src/builtin-skills/builtin` and guides → `assets/skills`, `assets/guides`; `extension-api` and `extensions` → `js/`; `extension-sdk` (with `UPGRADING.md`) and `ui-kit` → `js/` if area 11 keeps extension UI; `website` → `website/`; what remains of `nerve-gpui` (fonts scripts, documents) beside its crates; test fixtures to the owning crates (`test/extensions/installed/sdk-fixture`: area 08). Then grep the tree for `packages/` and fix every hit.
5. Delete the rest of `packages/`: `workbench-app`, `workbench-server`, `desktop-shell`, `contracts`, `protocol`, `conversation-core`, `harness`, `tools`, `native`, `primitives`, `test-kit`, `nerve-gpui`, and `ui-kit` and `extension-sdk` if area 11 removes extension UI.
6. Delete `tests/`, `scripts/`, `playwright.config.ts`, `knip.jsonc`, `tsconfig.json`, `tsconfig.base.json`, `.c8rc.json`, root `package.json`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`. `.nvmrc` stays.
7. Delete dependencies with their packages: Electron, Svelte, Vite and Tailwind (except what the website, `extension-sdk` or `ui-kit` still need), Playwright, c8, knip, tsx where `node --test` with type stripping suffices, `@napi-rs/cli`, `napi*` crates, Hono, `ws`, Zod (except `extension-sdk`'s copy; the migrator is a committed bundle), esbuild (kept in `js/` for bundles), `png-to-ico` and `sharp` (kept in `js/tools`).
8. Workflows: delete `gpui-web.yml` and the CI jobs `native-addon-*`, `native-tests-*`, `native-gate`, `native-linux`, `validate-check`, `validate-test`, `typecheck`, `package-tests`, `browser-tests`; in Cut delete `native-prebuilds`, `gpui-builds` and `native-package-smoke` in their old form.
9. Documents: apply the table above; replace the root and per-package `AGENTS.md` (`crates/nerve-app/AGENTS.md` keeps the GPUI rules, `js/AGENTS.md` is new and short); update `.gitignore`, `.oxfmtrc.json`, `eslint.config.js`, `.nerve/launches`, skills.
10. New retired-surface list in the policy: `packages/`, `scripts/`, `napi`, `@nervekit/native` in manifests.
11. Run the release workflow as a dry run from the branch. Merge to `main`. Remove `rust-migration` from the release guard and the CI triggers. Update branch-protection check names, npm trusted publishers and `dependabot` if needed.

The reference worktree, the tag and `release/0.44` stay until the stable release has been used.

### Phase 5: release and rollback

Preconditions: phase 4 is merged; the first Rust release has no new home-migration step or schema change; the newest 0.44.x is `latest` and passed the way-back check.

1. Cut 0.45.x from `main` (dry run first).
2. Publish `staging` (`next`). Nobody on `latest` changes.
3. The user runs `@next` for daily work. Install smoke and the way-back check pass on the published packages.
4. The user decides; run Promote from `main`. Website deploys from the tag.

**Rollback** of a bad stable release:

1. Tell users to quit Nerve (a running new server keeps serving).
2. To return to TypeScript, run Promote **from `release/0.44`** with `version` = the last good 0.44.x and `rollback`. Today's script moves `latest` for its thirteen packages, which include `web` and `web-linux-*`. `server-*` and `gpui-*` keep `latest`; this is harmless, because `desktop` and `web` pin exact versions. To return to an earlier Rust release, run Promote from `main`.
3. Run `npm deprecate` on the bad version of the launchers. Never unpublish.
4. Anyone can pin: `npx @nervekit/desktop@0.44.x`.
5. A fix on the old line is cut from `release/0.44`, published (the tag rule above keeps `next`) and promoted from there.
6. The home needs no repair (decision 10). If a fix needs a data change, it goes forward as a new release.

### Rules for the rewritten root `AGENTS.md`

Write them with the prompt-engineering skill (moved to `assets/skills/prompt-engineering/SKILL.md`; update the path). Content:

- Layout: one line per directory (`crates/`, `js/`, `assets/`, `website/`, `docs/`) and where dependency rules are checked.
- Run Rust commands for your crate: `cargo test -p <crate> <filter>`, `cargo clippy -p <crate> --all-targets -- -D warnings`. Do not build the workspace or GPUI unless you changed it.
- Completion for code: `cargo xtask fix && cargo xtask check` plus relevant unit tests; rerun until green. Docs only: review the diff. Full suites only when asked.
- Rust unit tests go in `tests/` beside the source (keep today's wording). Test important behaviour only.
- After changing a browser crate: `cargo xtask check web`. After changing `js/`: `cargo xtask js build` before Rust tests that load bundles.
- Pull requests: watch checks until they pass.
- Dev instances: `cargo xtask dev --slot N` and `server --slot N` use `data/storage-N`, never `~/.nerve`; only `dev --real-home` uses real data.
- Never stop the daemon that hosts your session. All daemons are `nerve-server`, so `pkill`, `killall` and port kills hit the live one. Stop only processes you started, by PID, or through their owner.
- A new dependency goes into `[workspace.dependencies]` with a reason. A change to a shared crate goes through its owner.
- Never build a shared `target` directory for worktrees; with several worktrees, keep `build.jobs = 6`; worktrees go in `./.nerve/worktrees`, only for parallel work; remove them when done.
- Database and schema rule, one unreleased migration step, and "the latest release is the workspace version in `Cargo.toml`".
- The version is changed only by `xtask release prepare`.
- Contracts are Rust: where they live and that wire changes need area 01's rules. Model-read text rule unchanged.

## Needs from others

Every area also writes its comparison scenarios in `crates/xtask/scenarios/<area>/`.

| Area    | Need                                                                                                                                                                                                           |
| ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Phase 0 | The workspace as specified above, with 12's dependencies declared (step 0a); included files moved to `assets/`; `xtask` with `dev`, `check`, `test`; CI on three systems; the pushed tag `rust-migration-base` |
| 01      | `xtask gen-ts`; JSON Schema output from the Rust contracts; no native-only default features in shared crates                                                                                                   |
| 02      | `nerve-server web [flags] [pair]` with `--web-serve`; `NERVE_ASSETS_DIR` and the `manifest.json` check; hidden `storage` subcommands (copy, copy of API keys, history check); `web/` served at `/`             |
| 03      | The home copy behind `storage copy` and the other `xtask storage` commands; `migrator/` bundle and `migrator-check`; marking draft steps released                                                              |
| 04      | `assets/skills` and the generation of its reference files; the new prompt-engineering path                                                                                                                     |
| 06      | `js/pi-sidecar` bundle and its smoke checks; `remove_oauth_sign_ins(home)`; its comparison scenarios                                                                                                           |
| 08      | Build steps and output of `js/sandbox`, `js/extensions`, `extension-api` and `extension-sdk`                                                                                                                   |
| 11      | `nerve-web` and `sw.js`; `nerve-gpui` takes `--server <binary>` and the old flags; rescue package 1; package 14 together with 12.11; answers to its questions 1, 2, 3 and 5                                    |

## Provides to others

| Area | Provided                                                                                                                                                                |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| All  | `xtask` commands, profiles, CI (with `skeleton`), staged assets in `target/assets`, slot workflow with the dev slot marker, comparison runner, fake provider, inventory |
| 02   | Package layout with `web/`, launcher environment                                                                                                                        |
| 11   | Desktop and web launchers, the `web-build` command and packaging, `.app` bundle if chosen, CI for the clients on three systems, website                                 |

## Work packages

| #     | Work                                                                                                                | Files                                                                                         | Depends on                                                                         | Done when                                                                                                                                                                     |
| ----- | ------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 12.0  | Before the base: the two release workflow changes; maintainer publishes the nine placeholders and sets branch rules | `.github/workflows/release-{cut,publish}.yml` (TypeScript line, on `main`)                    | Before phase 0                                                                     | The base 0.44.x is cut and published with these workflows                                                                                                                     |
| 12.1  | `xtask` check, fix, test, policies, ci-plan, clean; measure build times and `sccache`                               | `crates/xtask/**`                                                                             | Phase 0                                                                            | Each kept policy has passing and failing fixtures; numbers recorded here                                                                                                      |
| 12.2  | `dev`, `server`, `web`, `lab` commands                                                                              | `crates/xtask/src/dev/**`                                                                     | 12.1; 02 to start and for `web`                                                    | Slot rules tested; a slot runs end to end                                                                                                                                     |
| 12.3  | `js/` workspace, `xtask js`, `target/assets`, `ext-frame` step, brand and icon tools                                | `js/{pnpm-workspace.yaml,tools}`, `crates/xtask/src/js/**`                                    | Phase 0; 03, 04, 06, 08 for content                                                | A clean checkout stages all assets                                                                                                                                            |
| 12.4  | Launchers                                                                                                           | `js/launcher/**`                                                                              | none (fake binaries)                                                               | Unit tests for resolution, chmod, args, environment, signals                                                                                                                  |
| 12.5a | Fake provider and fake OAuth2 (step 0b)                                                                             | `crates/xtask/src/fake_provider/**`                                                           | 0a                                                                                 | Each wire format drives a full tool turn on the reference; error and gate cases pass                                                                                          |
| 12.5b | Comparison runner (step 0b); `skeleton` CI job (with 0c)                                                            | `crates/xtask/src/compare/**`, `crates/xtask/scenarios/{_normalize.json5,_way-back.json5,12}` | 0a; 12.5a; reference build. `source` and the way-back check need later server code | `--self` passes 20 runs in a row of turn, tool, approval and kill scenarios; two runs at once pass; a planted prompt change is reported; `skeleton` is green at the end of 0c |
| 12.6  | `web-build`, packaging and `verify-packages`, licenses (`cargo-about` 0.9.3 for crates)                             | `crates/xtask/src/pack/**`                                                                    | 12.3, 12.4; 11 for `sw.js`                                                         | Smoke list passes for the host                                                                                                                                                |
| 12.7  | CI workflows, including `compare-platforms`                                                                         | `.github/workflows/{ci,codeql}.yml`                                                           | 12.1, 12.3; 12.5b                                                                  | Green on the branch; platform scenarios pass on macOS and Windows by the end of phase 3                                                                                       |
| 12.8  | Release workflows, `release` commands, `server-*` placeholders                                                      | `.github/workflows/release-*`, `crates/xtask/src/release/**`                                  | 12.6, 12.0                                                                         | Dry run green on six platforms                                                                                                                                                |
| 12.9  | Skills, launches, `copy-secrets`                                                                                    | `.nerve/**`, `crates/xtask/src/copy_secrets/**`                                               | 12.2; 02, 06, 11                                                                   | Each skill used once on the new stack; a copy holds no OAuth sign-in                                                                                                          |
| 12.10 | Docs, `AGENTS.md`, website move and text (drafted, merged in 12.11)                                                 | `docs/`, `website/`                                                                           | areas finished                                                                     | Link check and website build pass                                                                                                                                             |
| 12.15 | Phase 3 `next` release from the branch                                                                              | workflows                                                                                     | 12.8; phase 3 levels                                                               | Used on all five platforms; way back passed                                                                                                                                   |
| 12.11 | Phase 4                                                                                                             | everything                                                                                    | sign-off (includes 12.15); with 11 package 14                                      | Sequence above; CI green                                                                                                                                                      |
| 12.12 | Phase 5                                                                                                             | workflows                                                                                     | 12.11                                                                              | Stable released, or rolled back                                                                                                                                               |
| 12.13 | Inventory script (step 0b)                                                                                          | `crates/xtask/src/inventory/**`, `crates/xtask/inventory/`, `js/tools/reference-texts`        | 0a; reference build                                                                | Lists everything in verification.md; a planted changed text is reported                                                                                                       |
| 12.14 | Proof: a platform package starts through `npx` on macOS and Windows (step 0b)                                       | a throwaway workflow and packages                                                             | 0a                                                                                 | A native test binary installed from tarballs runs on macOS arm64 and Windows; result recorded here                                                                            |

Order: 12.0 before phase 0. In step 0b: 12.5a then 12.5b, 12.13 and 12.14. Wave 1: 12.1, 12.3, 12.4 together; then 12.2, then 12.6 and 12.7, then 12.8 and 12.9, as in [execution.md](../execution.md#waves). 12.15 is in phase 3; 12.10, 12.11 and 12.12 come last, in order. 12.2, 12.5, 12.6, 12.13 and area 03's storage commands share `crates/xtask/src/main.rs`; the first package that touches it declares all subcommands.

## Tests

- `xtask`: slot resolution and environment (port the cases in `scripts/development/test/`), symlink refusal, foreign `daemon.json`, port conflict; change mapping; each policy; version bump; tarball list, order and checksums (port `scripts/release/test/`); `extension-frame-css.test.ts` with its build step.
- Every old case under `scripts/**/test/` is ported or listed in the inventory with a reason. The impact and focused-plan tests are "not needed" except the behaviours in the table. Storage command tests are area 03's, `skill-reference-assets.test.ts` is area 04's.
- Fake provider: each encoder is read by pi-ai through the reference; rule matching, gates, cuts, request recording.
- Runner: placeholders (order of first appearance, digests kept), each surface with a planted difference, stale and too-wide approvals, slot claims, cleanup of own processes only, redaction.
- Launchers: `node --test`, with `gpui-platform.test.ts` ported.
- Packaging: `verify-packages` is the test; it runs on six platforms in Cut.
- Inventory: a planted missing, changed and dropped text; stale drop entries.
- Release branches: dry runs of Cut from `release/0.44` and `rust-migration`; the staging tag rule.
- Phases 3 and 5: way back with the published 0.44.x on a copy of a real home.

## Risks and open questions

The questions on disk, the 0.44 release, screenshots and package names are W1 to W4 in the [README](../README.md#work-and-release). One change to them:

1. **W3 cannot wait for phase 1.** Recommendation: publish the nine `web` and `gpui` placeholders before the base 0.44.x is cut, and the six `server` ones in phase 1.

Risks:

- macOS and Windows builds of the client have never been run by a person.
- npm package size limits for the server package are not verified; measure in 12.6.
- Licenses of the Rust dependency tree (GPUI's included) have never been collected.
- A lock-file merge can move versions; phase 0 must compare the resolved tree with both old locks.
