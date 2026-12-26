# Removal of the old stack (12.10, 12.11): prepared, not run

Run it as [phase 4](areas/12-repository-releases.md#phase-4-removal) describes, after sign-off. Every list below is `git ls-files` of the named path; run the references check again before deleting.

## Move first

| From                                                                                                          | To                                                                                                       |
| ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `packages/website/**`                                                                                         | `website/`                                                                                               |
| `packages/extension-api/{package.json,tsconfig.json,test/**}` + `crates/nerve-extensions/js/extension-api/**` | `js/extension-api/` (the crate's copy is the source; diff it against `packages/extension-api/src` first) |
| `packages/nerve-gpui/{AGENTS.md,docs/**,scripts/*.py,scripts/generate-file-icons.ts}`                         | `crates/nerve-app/AGENTS.md`, `docs/ui/`, `js/tools/`                                                    |
| `packages/workbench-server/test/extensions/installed/sdk-fixture/**`                                          | `crates/nerve-extensions/tests/fixtures/`                                                                |
| `scripts/release/copy-license.mjs`, `scripts/cli/**`                                                          | `js/tools/`                                                                                              |
| `packages/{harness,tools}/node_modules` users                                                                 | dependencies of `js/pi-sidecar` and a new `js/libraries`                                                 |

## Delete

- `packages/**` (what was not moved): `contracts conversation-core desktop-shell extension-api extension-sdk extensions harness native nerve-gpui primitives protocol test-kit tools ui-kit workbench-app workbench-server`. `ui-kit` goes because extension UI is dropped.
- `scripts/**`, `tests/**`, `release/**`
- Root: `playwright.config.ts knip.jsonc tsconfig.json tsconfig.base.json .c8rc.json` (`package.json`, rewritten, and `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `.nvmrc`, `eslint.config.js`, `.oxfmtrc.json` stay)
- Workflows: the old jobs of phase 4 step 8.
- One-off generators that import the reference: `crates/nerve-tools/tests/golden/*.mjs`, `crates/nerve-tools/compat/export-catalog.mjs`, `crates/nerve-extensions/js/from-reference.mjs`, `crates/nerve-core/src/conversations/title/tests/golden.mjs`, `crates/nerve-pi/src/tests/live_reference.ts`, `js/migrator/build.mjs` (keep its committed `dist/`). Their checked-in output stays. `crates/xtask/src/compare/` and `inventory/` go too.

## What still references them (must change in the same step)

| File                                                                                                                                                                     | Change                                                                                                                      |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `crates/xtask/src/files.rs` `LINTED`                                                                                                                                     | `js/`, `website/`, `crates/nerve-web/`                                                                                      |
| `crates/xtask/src/js.rs`                                                                                                                                                 | build `js/extension-api`; move `write-skill-references.ts`, `skill-reference-assets.ts` to `js/tools/`                      |
| `crates/xtask/src/policies/lockstep_versions.rs`, `release/{prepare,packages}.rs`                                                                                        | `js/extension-api`, `js/extension-sdk`; drop `ui-kit`; `MIGRATION_LOCK` = `js/migrator/migrations.lock.json`                |
| `crates/xtask/src/slot.rs`                                                                                                                                               | SDK at `js/extension-sdk`                                                                                                   |
| `crates/nerve-client/src/daemon.rs:390`                                                                                                                                  | drop the TypeScript server fallback                                                                                         |
| `js/extension-sdk/{package.json,scripts/fixture.ts,test/api-docs.test.ts}`                                                                                               | paths to `js/tools/` and `js/extension-api`                                                                                 |
| `crates/nerve-extensions/js/libraries.mjs`, `js/pi-sidecar/build.mjs`                                                                                                    | new `node_modules` locations                                                                                                |
| `website/scripts/{check-content,check-token-parity}.ts`, `screenshots/*.ts`                                                                                              | script helpers from `js/tools/`; theme tokens from `crates/nerve-ui`; start `nerve-server`, seed without `workbench-server` |
| `.github/workflows/ci.yml` (eslint paths), `website-deploy.yml` (`website/dist`), `release-cut.yml` (`ui-kit`, `extension-api`)                                          | new paths                                                                                                                   |
| `eslint.config.js`, `.oxfmtrc.json`, `.gitignore`, `.nerve/launches`                                                                                                     | drop `packages/` entries, add `website/`, `js/extension-api`                                                                |
| `AGENTS.md`, `README.md`, `CONTRIBUTING.md`, `assets/skills/configure-nerve/reference/{launches,permission-matchers}.md`, `.nerve/skills/{gpui-qa,nerve-debug,nerve-qa}` | new paths and commands                                                                                                      |
| `docs/architecture/**`, `docs/ui/**`, `docs/runbooks/**`, `docs/README.md`                                                                                               | 12.10 text; all link into `packages/`                                                                                       |

Comments in `crates/**` that name `packages/` paths are harmless to the build; rewrite them with the file they are in.

## New root files

- `AGENTS.md`: [rules](areas/12-repository-releases.md#rules-for-the-rewritten-root-agentsmd); plus `js/AGENTS.md`.
- `package.json`: keep a small one (decided): private, `packageManager`, `engines` and the dev tools for `js/` and `website/` only (eslint, oxfmt, typescript, tsx, esbuild, zod, sharp, png-to-ico). This replaces "delete root `package.json`" in phase 4 step 6; `pnpm-workspace.yaml` and the lock file stay with it.
- `pnpm-workspace.yaml`: `js/*`, `website`; remove the `!js/extension-sdk` exclusion; keep the overrides still used. New `pnpm-lock.yaml`.
- `README.md`, `.gitignore`: as above. The release version is `Cargo.toml`'s.

## Check

`git grep -nE 'packages/|scripts/' -- . ':!docs/proposals' ':!Cargo.lock' ':!pnpm-lock.yaml' ':!js/migrator/dist'` returns nothing that is a path into this repository.
