# Release checklist

> **Scope:** Maintainer procedure. The release workflows and release scripts are authoritative when this document differs.

Every release goes to the **staging** channel (npm `next`) first. A maintainer later **promotes** a staging version to **stable** (npm `latest`) once it has had time to show bugs. Four manual GitHub workflows cut, publish, promote and deploy; nothing is tagged until the release commit has passed the full test suite, and the files tested at cut time are the ones published.

```mermaid
flowchart LR
  C["Release: Cut<br/>version, dry_run"] -->|"tag + draft release<br/>with its files"| P["Release: Publish<br/>(from the tag) channel"]
  P -->|"npm next (or latest)"| S[(npm)]
  R["Release: Promote<br/>version"] -->|"dist-tag latest"| S
  R --> W["Website: Deploy<br/>ref"]
```

## Packages

What people run, all with `@next` for staging or `@latest` for stable:

| Command                   | Runs                                                                             | Platforms                                    |
| ------------------------- | -------------------------------------------------------------------------------- | -------------------------------------------- |
| `npx @nervekit/desktop`   | The desktop app, which starts a server when none runs                            | Linux (glibc), macOS, Windows; x64 and arm64 |
| `npx @nervekit/server`    | Only the server; `pair` prints a pairing code                                    | the same                                     |
| `npx @nervekit/web`       | The browser client, and a server when none runs (`--no-daemon`: only the client) | Linux (glibc), x64 and arm64                 |
| `nerve-android-X.Y.Z.apk` | The Android app, an asset of the GitHub release and not on npm                   | Android 8 and newer, arm64                   |

Nineteen public npm packages share Nerve's version and move together. `cargo xtask release list X.Y.Z` is the single list of them, in publish order:

- `@nervekit/server-<triple>` for `linux-x64-gnu`, `linux-arm64-gnu`, `darwin-x64`, `darwin-arm64`, `win32-x64-msvc` and `win32-arm64-msvc`: `nerve-server`, the model sidecar, the migrator, the browser client and the assets folder.
- `@nervekit/gpui-<triple>` for the same six: `nerve-gpui`.
- `@nervekit/web-linux-x64` and `-arm64`: a static `nerve-web-serve`.
- `@nervekit/desktop`, `@nervekit/server` and `@nervekit/web`, the `npx` launchers (`packages/launcher`), which pin the platform packages as optional dependencies.
- `@nervekit/extension-api` and `@nervekit/extension-sdk` for extension authors. `cargo xtask check policies` fails when one differs from the workspace version. When a release breaks extensions, add a section to `packages/extension-sdk/UPGRADING.md` before cutting it.

Extensions that pin a caret range such as `^0.42.0` can resolve to a staging-only patch version. That is acceptable: patch versions are bug fixes and do not change the extension contract.

Version numbers are plain SemVer (`0.45.0`) with no pre-release suffix; a staging version becomes stable unchanged. Minor versions bring features and improvements, patch versions bring bug fixes.

## Release: Cut

**Actions → Release: Cut → Run workflow** from `main`, with `version` (`X.Y.Z`, no `v`) and `dry_run`. From a terminal, with GitHub CLI:

```sh
cargo xtask release cut patch    # 0.47.3 -> 0.47.4; `minor`: 0.47.3 -> 0.48.0
```

This takes the version from `main` on GitHub, starts the workflow and follows it to the end. It prints each job that starts, passes or fails, and every five minutes a summary with the time left, estimated from the last successful cut. It runs failed jobs again when no runner was available or an artifact did not download, and stops at any other failure. After the cut it saves the screenshots in `local/scratch/release-X.Y.Z/` and prints the publish command; `--publish` publishes to staging right away, without a look at the screenshots. `--dry-run` only prints the version. `cargo xtask release watch <run-id>` follows a run that was already started.

To start the workflow without following it:

```sh
gh workflow run release-cut.yml --ref main -f version=X.Y.Z            # real cut
gh workflow run release-cut.yml --ref <branch> -f version=X.Y.Z -f dry_run=true
```

1. **Prepare.** `cargo xtask release prepare X.Y.Z` on the dispatched commit checks that the version is above the current one, that `vX.Y.Z` does not exist and that no migration step is a draft, then bumps the Cargo workspace, `Cargo.lock` and the JavaScript manifests.
2. **Commit.** `cargo xtask release commit` creates `release/vX.Y.Z` at the base and commits the changes through the GraphQL `createCommitOnBranch` mutation. GitHub signs it, which satisfies the `main` ruleset's signature rule.
3. **Test**, in parallel: `ci.yml` with the commit as `ref` (every job but Packages, which this workflow does with the real builds), server and desktop release builds on a runner of each of the six platforms, the browser client and static `nerve-web-serve`, the Android app (unsigned, `cargo xtask android --package`), packing on Ubuntu (`cargo xtask pack`), an install smoke of the tarballs on all six platforms (`packages/launcher/verify.mjs`; on Windows and macOS it also opens the app and keeps a picture of the screen in the `screenshot-*` artifacts, which a person looks at before publishing), and the extension packages with the SDK end-to-end test.
4. **Finalize**, only when everything passed and `dry_run` is false: fast-forward the branch the cut was started from to the release commit (fails when the branch moved during the run; rerun the cut), create the lightweight tag `vX.Y.Z` with the `nervekit-release` app token, and create a **draft** GitHub release with the nineteen tarballs, the signed Android app and `SHA256SUMS`. The Android app is signed here, because only this job can read the key.
5. **Clean up.** `release/vX.Y.Z` is deleted whether the run passed, failed or was a dry run.

A dry run may start from any branch; it tests the release commit built on that branch and stops before finalize. Real cuts must start from `main`.

Finalize is idempotent: when it fails partway (for example after moving `main`), use **Re-run failed jobs** on the same run. A fresh cut of the same version would fail, because `main` already carries it. The fast-forwarded `main` commit gets no `push` CI run of its own; it already passed the same jobs.

To check the preconditions locally on a clean checkout: `cargo xtask release prepare X.Y.Z --dry-run`.

## Release: Publish

**Actions → Release: Publish**, choose the tag `vX.Y.Z` in "Use workflow from", and pick `channel`:

```sh
gh workflow run release-publish.yml --ref vX.Y.Z -f channel=staging
```

It refuses unless the tag has a draft GitHub release whose files match `SHA256SUMS` and the tag's names and versions (`cargo xtask release verify`). It publishes the tarballs with provenance under `next` (`staging`, the default) or `latest` (`stable`), skipping versions already on npm so a partial failure can be rerun, then publishes the GitHub release, with the Android app: as a pre-release for `staging`, as the latest release for `stable`.

Use `stable` only when a release should not wait, such as an urgent fix. Nothing is rebuilt.

## Release: Promote

```sh
gh workflow run release-promote.yml --ref main -f version=X.Y.Z
```

Checks that all packages are published at `version` and that it is above the current `latest` (set `rollback` to move `latest` back deliberately), runs `npm dist-tag add <pkg>@X.Y.Z latest` for each, marks the GitHub release as latest and not a pre-release with notes regenerated from the previous stable release, and calls **Website: Deploy** with `ref: vX.Y.Z`. `next` keeps pointing at the newest staging version. There is no minimum time on staging.

Check the channels with `npm view @nervekit/desktop dist-tags`.

## Website: Deploy

The website describes what `@latest` installs, so it is deployed by Promote, not by every release. To redeploy by hand (for example a docs fix on the stable tag):

```sh
gh workflow run website-deploy.yml --ref main -f ref=vX.Y.Z
```

`ref` can be a tag, branch or commit. Without it, the workflow builds the branch or tag it runs from, so `--ref main` alone deploys `main`, including docs for unreleased changes, until the next Promote. Tags up to v0.47.3 have an older workflow that requires `ref`: deploy them with the command above.

## Fixes while staging is ahead

Fix an urgent bug on `main`, cut a new staging version and promote it (or publish it with `channel: stable`). If `main` holds work that is not ready, finish or revert it first.

## The TypeScript line

0.45.0 is the last release of the TypeScript programs. It has its own workflows and package list; this runbook's `xtask` commands do not exist there.

A workflow run uses the files of the branch or tag it starts from, so run them from there:

- **Go back to it:** `gh workflow run release-promote.yml --ref v0.45.0 -f version=0.45.0 -f rollback=true` moves `latest` of its packages back.
- **Fix it:** run Cut from `chore/pi-ai-1.12.0-release-0.45`, the only branch besides `main` that its Cut workflow accepts, then Publish from the new tag.

Publishing never moves a dist-tag back. A 0.45 fix published while `next` or `latest` is newer goes to `staging-0.45` or `stable-0.45`.

To cut a fix, the `release` environment must accept that branch, which it does not now.

## Storage migrations

Each staging version releases its draft migration steps, so "all unreleased data changes since the latest release belong in one migration step" applies per staging version. A bug in a step that staging users have already applied is fixed by a new step. Promotion is safe: stable users apply the same steps in the same order. A home migrated by a staging version cannot be opened by an older stable version (the ledger rejects unknown step IDs); the install docs tell staging users to use a separate `NERVE_HOME`.

Never validate a release or migration against the live home. Copy the source home to an isolated directory under `/tmp`, set an explicit `NERVE_HOME`, use explicit non-default ports. See [Storage, cleanup, and migration](https://nerve.tlmtech.dev/operations/storage-migration/) and the repository [storage architecture](../architecture/storage.md).

## Local validation

These validate the packaging on this platform; they do not tag or publish. A dry run of Release: Cut covers all six.

```sh
pnpm install --frozen-lockfile
cargo build --release -p nerve-server -p nerve-desktop
cargo xtask js build
cargo xtask web-build --release
cargo xtask pack server --triple linux-x64-gnu --bin target/release/nerve-server --web-dist target/web/release/dist
cargo xtask pack gpui --triple linux-x64-gnu --bin target/release/nerve-gpui
cargo xtask pack launchers
cargo xtask verify-packages
```

Packing writes licence files and needs `cargo install cargo-about --version 0.9.3 --locked --features cli`; `--without-licenses` skips them.

Requirements: Node.js 24+, pnpm 11.28.10, rustup with the toolchain pinned in `rust-toolchain.toml`.

## One-time setup

- **`nervekit-release` GitHub App**, owned by the maintainer and installed on this repository with **Contents: read and write**. It is the only actor that can create release tags; an app is needed because `GITHUB_TOKEN` cannot be a ruleset bypass actor. Everything else in Cut uses `GITHUB_TOKEN`.
- **`release` environment** used only by `release-cut.yml`: variable `RELEASE_APP_CLIENT_ID` and secret `RELEASE_APP_PRIVATE_KEY`. Add required reviewers to get an approval step before `main` moves and the tag is created.
- **Android signing key**, in the `release` environment: `ANDROID_KEYSTORE_BASE64` (a PKCS12 keystore with the key `nerve`) and `ANDROID_KEYSTORE_PASSWORD`. GitHub does not give secrets back, so the maintainer keeps a copy of both. Android refuses an update signed with another key: without the copy, every user would have to uninstall the app.
- **Tag ruleset** on `refs/tags/v*` restricting creation, update and deletion, with the `nervekit-release` app as the only bypass actor (no repository admins), so release tags cannot be pushed by hand.
- **`main` ruleset**: `GITHUB_TOKEN` must be able to fast-forward `main` (signed commits and linear history are satisfied by the API commit).
- **`github-pages` environment**: allow deployments from `main` (workflows are dispatched from `main`).
- **npm trusted publishers** (no npm token is stored). For each of the nineteen packages on npmjs.com (`cargo xtask release list`), Settings → Trusted Publisher → GitHub Actions, repository `ThilinaTLM/nerve`:
  - workflow `release-publish.yml` with **npm publish** allowed;
  - workflow `release-promote.yml` with **npm dist-tag** allowed only (OIDC dist-tags need npm 11.21.0+; the workflow upgrades npm when needed).

  Remove any trusted publisher that names another workflow. Trusted publishing can only be configured for a package that already exists on npm, so a new package first needs a `0.0.0` placeholder, published by hand with `npm publish --access public`. Then `npm trust github <package> --repo ThilinaTLM/nerve --file release-publish.yml --allow-publish` adds the first publisher; the one with **npm dist-tag** can only be added on the website (npm 12.2). npm points `latest` at the placeholder until the first Promote.

Do not unpublish desktop versions or legacy packages: pinned older installs may still need them.

## Scope

The npm launcher supports Linux, Windows and macOS. Signed or notarized app bundles and native installers are not part of the release path. Every smoke uses temporary homes and workspaces and random loopback ports, terminates its child processes and removes the temporary install projects it creates.
