# Removal of the old stack (12.10, 12.11)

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
- One-off generators that import the reference: `crates/nerve-tools/tests/golden/*.mjs`, `crates/nerve-tools/compat/export-catalog.mjs`, `crates/nerve-extensions/js/from-reference.mjs`, `crates/nerve-core/src/conversations/title/tests/golden.mjs`, `crates/nerve-pi/src/tests/live_reference.ts` Their checked-in output stays. `crates/xtask/src/compare/`, `inventory/`, `js/migrator/build.mjs` and `random-policy.mjs` stay: they take a reference checkout as an argument ([set-up](../../../crates/xtask/README.md#the-reference)).

## What still references them (must change in the same step)

| File                                                                                                                                                                                                                       | Change                                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `crates/xtask/src/files.rs` `LINTED`                                                                                                                                                                                       | `js/`, `website/`, `crates/nerve-web/`                                                                                      |
| `crates/xtask/src/js.rs`                                                                                                                                                                                                   | build `js/extension-api`; move `write-skill-references.ts`, `skill-reference-assets.ts` to `js/tools/`                      |
| `crates/xtask/src/policies/lockstep_versions.rs`, `release/{prepare,packages}.rs`                                                                                                                                          | `js/extension-api`, `js/extension-sdk`; drop `ui-kit`; `MIGRATION_LOCK` = `js/migrator/migrations.lock.json`                |
| `crates/xtask/src/slot.rs`                                                                                                                                                                                                 | SDK at `js/extension-sdk`                                                                                                   |
| `crates/nerve-client/src/daemon.rs:390`                                                                                                                                                                                    | drop the TypeScript server fallback                                                                                         |
| `js/extension-sdk/{package.json,scripts/fixture.ts,test/api-docs.test.ts}`                                                                                                                                                 | paths to `js/tools/` and `js/extension-api`                                                                                 |
| `crates/nerve-extensions/js/libraries.mjs`, `js/pi-sidecar/build.mjs`                                                                                                                                                      | new `node_modules` locations                                                                                                |
| `website/scripts/{check-content,check-token-parity}.ts`, `screenshots/*.ts`                                                                                                                                                | script helpers from `js/tools/`; theme tokens from `crates/nerve-ui`; start `nerve-server`, seed without `workbench-server` |
| `.github/workflows/ci.yml` (eslint paths), `website-deploy.yml` (`website/dist`), `release-cut.yml` (`ui-kit`, `extension-api`)                                                                                            | new paths                                                                                                                   |
| `eslint.config.js`, `.oxfmtrc.json`, `.gitignore`, `.nerve/launches`                                                                                                                                                       | drop `packages/` entries, add `website/`, `js/extension-api`                                                                |
| `AGENTS.md`, `README.md`, `CONTRIBUTING.md`, `assets/skills/configure-nerve/reference/{launches,permission-matchers}.md`, `.nerve/skills/gpui-qa/{performance.md,load/start.mts}` (the load generator imports `packages/`) | new paths and commands                                                                                                      |
| `docs/architecture/**`, `docs/ui/**`, `docs/runbooks/**`, `docs/README.md`                                                                                                                                                 | 12.10 text; all link into `packages/`                                                                                       |

Comments in `crates/**` that name `packages/` paths are harmless to the build; rewrite them with the file they are in.

## New root files

- `AGENTS.md`: [rules](areas/12-repository-releases.md#rules-for-the-rewritten-root-agentsmd); plus `js/AGENTS.md`.
- `package.json`: keep a small one (decided): private, `packageManager`, `engines` and the dev tools for `js/` and `website/` only (eslint, oxfmt, typescript, tsx, esbuild, zod, sharp, png-to-ico). This replaces "delete root `package.json`" in phase 4 step 6; `pnpm-workspace.yaml` and the lock file stay with it.
- `pnpm-workspace.yaml`: `js/*`, `website`; remove the `!js/extension-sdk` exclusion; keep the overrides still used. New `pnpm-lock.yaml`.
- `README.md`, `.gitignore`: as above. The release version is `Cargo.toml`'s.

## Texts still describing the old stack

Already rewritten: root `AGENTS.md`, `README.md` (development), `CONTRIBUTING.md`, `js/AGENTS.md`, `docs/architecture/codebase.md`, the `nerve-debug` and `gpui-qa` skills (`nerve-qa` is merged into `gpui-qa`).

At removal:

- Root `AGENTS.md`: delete the `packages/` layout line, the `packages/<pkg>` test command and the TypeScript daemon from the "never stop" rule; `packages/nerve-gpui/AGENTS.md` becomes `crates/nerve-app/AGENTS.md`.
- `README.md`: the screenshot paths move to `website/`; "builds an extension" side panels are dropped.
- `CONTRIBUTING.md`: delete the `release/0.44` paragraph's `packages/` wording.

Not yet rewritten (each links into `packages/`; check every statement against the crate while changing its links):

- `docs/README.md` and `docs/architecture/`: `access background-jobs code-mode configuration conversation-discovery conversation-state-and-attention extension-platform git-workspace-sync launch-definitions logs media-preview migrations permissions pull-request-sync startup storage system-prompt tool-result-projection trust voice` and all of `conversation-core/`
- `docs/ui/{settings,styling,transcript-notices}.md`
- `docs/runbooks/storage-migration.md`; `full-qa-plan.md` and `performance-diagnostics.md` describe the Electron app: delete or rewrite for `gpui-qa`.

| Old                                                     | New                                                                       |
| ------------------------------------------------------- | ------------------------------------------------------------------------- |
| `packages/contracts`                                    | `crates/nerve-contracts`                                                  |
| `packages/protocol`                                     | `crates/nerve-protocol`, `nerve-client`                                   |
| `packages/conversation-core`, `harness`                 | `crates/nerve-core`, `nerve-pi`                                           |
| `packages/tools`                                        | `crates/nerve-tools`, `nerve-extensions`, `nerve-sandbox`                 |
| `packages/workbench-server`                             | `crates/nerve-server`, `nerve-workspace`, `nerve-config`, `nerve-storage` |
| `packages/native`                                       | `crates/nerve-{files,git,media,net,process}`                              |
| `packages/workbench-app`, `ui-kit`, `desktop-shell`     | `crates/nerve-{app,ui,desktop,web}`                                       |
| `packages/extensions`, `extension-api`, `extension-sdk` | `crates/nerve-extensions`, `js/extension-api`, `js/extension-sdk`         |
| `packages/website`, `nerve-gpui`                        | `website/`, `crates/nerve-app`                                            |
| `scripts/`, `tests/`                                    | `cargo xtask` (`crates/xtask/src`), `js/tools`                            |

## Check

`git grep -nE 'packages/|scripts/' -- . ':!docs/proposals' ':!Cargo.lock' ':!pnpm-lock.yaml' ':!js/migrator/dist'` returns nothing that is a path into this repository.

## Differences from this plan, as carried out

- The screenshot tooling of the website drove the removed application and is deleted; the committed images stay, and nothing seeds or captures new ones.
- The generator of the skill's JSON Schemas read the removed contracts. The committed schemas stay; nothing checks them against `nerve-contracts`.
- The extension SDK's end-to-end test lost its UI half with `ui-kit`.
- `docs/architecture` and `docs/ui` got their links remapped by file or crate name. Their statements and symbol names were not checked, and each says so.
- Website pages other than the developer setup, package and check pages, and the four diagrams, still describe the Electron application.
