# Repository scripts

Repository tooling is TypeScript, run by `tsx` (`pnpm <script>`) and type-checked by `tsc -p scripts` (part of `pnpm check`, selected by `pnpm check:focused` when scripts change). Prefer the stable pnpm commands in [package.json](../package.json). Normal code completion uses `pnpm fix:focused && pnpm check:focused` plus relevant unit tests; docs-only changes need diff review only. Run broader suites only when requested; CI covers them.

| Directory             | Responsibility                                                                                                                                         |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `cli/`                | The only cross-domain runtime helper: flag parsing, subprocess steps, uniform error/exit handling, logging. Every entry point uses it.                 |
| `workspace/`          | Repository root, manifest types, the package dependency graph and Git change inventory shared by CI, fix, check and test selection.                    |
| `impact/`             | One path-impact engine: rules (data and the focused-validation semantics), classification into CI areas and validation stages, GitHub Actions outputs. |
| `checks/`             | Focused fix/check orchestration and repository policy rules (`policy-rules.ts` is the registry).                                                       |
| `testing/`            | Focused test selection, import graph, per-package runner table, test orchestration.                                                                    |
| `development/`        | Repository-only slot selection, disposable storage preparation, owned development process orchestration.                                               |
| `build/`              | Asset generation and build assembly.                                                                                                                   |
| `release/`            | Release preparation (`prepare-release.ts`, used by Release: Cut), release commits, packaging, artifact lists and verification, release smoke checks.   |
| `storage-migrations/` | Core importer and safe offline home-copy tools; see its [README](storage-migrations/README.md) for slots, copies and rehearsal.                        |

Package-local script trees (`packages/*/scripts/`) are outside this layout.

## Conventions

- Tests live in a `test/` subdirectory of their domain as `*.test.ts` (or beside the code for storage-migrations); `pnpm test:scripts` runs `scripts/**/*.test.ts` and CI runs it in the lint job. Run a single file with `pnpm exec tsx --test scripts/<domain>/test/<file>.test.ts`.
- No generic `lib/`, global tests directory or domain `lib/` nesting. A module belongs in `cli/` or `workspace/` only when several domains consume it; shared code must not import domain entry points.
- Entry points use `defineCli(import.meta.url, main)` so modules stay importable. Expected failures throw `CliError` (message only, no stack).
- Modules launched by CI before `pnpm install` (`impact/ci.ts` and its imports) and by release workflows run under plain Node's type stripping: erasable TypeScript only (no enums, namespaces or parameter properties) and `.ts` import specifiers.

## Transcript benchmark

`development/transcript-bench.ts` (thin entry; modules in `development/transcript-bench/`: `cdp`, `network`, `measure`, `open`, `heap`, `stream`) measures transcript performance in a running desktop dev instance (`pnpm run desktop:dev --slot N`, CDP on `127.0.0.1:9222`) over raw CDP (`ws`), driving the real UI with trusted input. It never changes app code or starts a daemon, and it writes raw results and CPU profiles to `--out` (default `/tmp/nerve-bench`), never the repo.

```sh
# Large open: click → first transcript row, median of N, with network/scripting/layout split.
pnpm exec tsx scripts/development/transcript-bench.ts --scenario open --runs 5 --no-network \
  --conversation conv_… --search "words from its title" --project nerve [--reload]
# Heap: retained JS heap after GC (Runtime.getHeapUsage) at baseline and after each of N opens of the
# large conversation; --snapshots also writes one .heapsnapshot to --out (slow, ~1 min, and it can wedge
# the renderer, so use it once at the end). Linear growth per open = leak; flat after the first open = bounded.
pnpm exec tsx scripts/development/transcript-bench.ts --scenario heap --runs 5 [--snapshots]
# Streaming: fixed tool-heavy prompt in a new conversation (uses the real model, costs tokens).
pnpm exec tsx scripts/development/transcript-bench.ts --scenario stream --project Random \
  --model "Haiku 5.5" --runs 1 [--profile] --no-network
# Same, deterministic and token-free: dev-only scripted model (see below).
pnpm exec tsx scripts/development/transcript-bench.ts --scenario stream --project Random \
  --scripted --runs 1 --no-network
# Parallel-tool bursts: two turns of eight reads plus one grep that complete together.
pnpm exec tsx scripts/development/transcript-bench.ts --scenario stream --project Random \
  --scripted --burst --runs 3 --no-network
```

Stream runs also report `follow`: post-paint samples of the transcript's distance from the scroll end, the tail space versus its settled value (the end padding), row misplacement and per-frame row-height steps. Nonzero `offEndSamples`, `tailSlackDeviations` or `misplacedSamples` mean the bottom-follow geometry was visibly wrong for a frame.

**Scripted bench model.** Start the dev instance with `NERVE_DEV_SCRIPTED_PROVIDER=1 pnpm desktop:dev --slot N` (the variable is inherited by the daemon; a reused already-running daemon must be restarted by its owner to pick it up). The daemon then offers a keyless "Scripted Bench" model (`nerve-dev-scripted/scripted-bench`) that replays an identical ~35 s run: thinking and text streamed in 64-character deltas every ~30 ms, 12 real tool calls (mkdir, write, edit, grep, read, unittest, a 5 s streaming shell loop) in the prompt's `qa-sandbox-bench-*` folder, and a final summary. It runs through the normal tool path, so the project must auto-approve those tools like the real-model bench. It requires both the variable and the `desktop:dev` slot marker, and packaged builds clear both, so it cannot be enabled in production.

**Trusted read results.** Dev slots validate the results of `conversation.getHistory`/`getEventsSince` on the daemon (`NERVE_VALIDATE_TRUSTED_RESULTS=1`, the default there); production skips it. Start with `NERVE_VALIDATE_TRUSTED_RESULTS=0` to benchmark the production path.

Notes: `--no-network` skips CDP Network capture (it copies every WebSocket frame and inflates the open time); `--profile` records a V8 CPU profile (sampling overhead inflates absolute times, so take long-task numbers from a run without it). The run counts as the app's production-minified bundle when `desktop:dev` serves `packages/workbench-server/dist/web`. Compare against `docs/proposals/transcript-streaming-performance.md`.

## Standard flags

`fix:focused`, `check:focused` and `test:focused` accept the same flags; duplicate, unknown or valueless flags print the usage line and exit non-zero.

| Flag                 | Meaning                                                                                                                                                                                        |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `--base <revision>`  | Compare against the merge-base of `<revision>` and HEAD plus local changes (default `origin/main`; `HEAD` = local only).                                                                       |
| `--dry-run`          | Print every stage's scope, targets, reasons and commands without executing.                                                                                                                    |
| `--only <stage[,…]>` | `fix:focused`/`check:focused` only: run just these stages (`prepare format lint policies migrations packages native`). Declaration preparation is kept when `lint` or `packages` is requested. |

Other entry points declare their flags with `parseCli` (`--help` lists them): `check-package-boundaries.ts [--rule <id>] [--list]`, `impact/ci.ts [--base <rev>] [--head <rev>] [--full]`.

`check:focused` runs declaration preparation first, then format, lint, policies, packages and native concurrently (output is buffered per stage and printed in plan order) and migration integrity last, because it builds outputs the others read. `fix:focused` stays strictly ordered (format, lint autofix, format).

## Selection semantics

Which files select which stages, the root-manifest comparison, fallback rules and the CI `full` triggers are documented, with their data, in [`impact/rules.ts`](impact/rules.ts); the behaviour is pinned by `impact/test/` and the golden plans in `checks/test/plan-golden.test.ts` (regenerate intentionally with `UPDATE_GOLDEN=1` and review the diff). Test selection reads each package's runner from [`testing/test-runners.ts`](testing/test-runners.ts), which a test keeps in agreement with every `package.json` `test` script.

## Policy rules

`checks/policy-rules.ts` registers every repository policy as a `PolicyRule` (`id`, `description`, `check(inventory) → Violation[]`). `pnpm exec tsx scripts/checks/check-package-boundaries.ts --list` shows them; `--rule <id>` runs one. Add a rule by writing it with `defineRule`/`defineFileRule` next to its data and listing it in the registry; `checks/test/policy-rules.test.ts` holds a passing and a failing in-memory fixture per rule. Allowed workspace dependency edges are data in `checks/package-architecture.rules.ts`; the package inventory itself is derived from manifests.

## npm packages and one-time setup

`release/pack-npm.ts` packs seven tarballs: `@nervekit/desktop` (no `.node` files; pins the six platform packages as exact-version `optionalDependencies`) and one `@nervekit/native-<triple>` per napi target (`linux-x64-gnu`, `linux-arm64-gnu`, `darwin-x64`, `darwin-arm64`, `win32-x64-msvc`, `win32-arm64-msvc`), each holding only `nerve_native.<triple>.node`, LICENSE/NOTICE and an `os`/`cpu`/`libc` manifest. `release-artifacts.ts` lists all thirteen release tarballs (these seven, `@nervekit/web` and its two platform packages, plus `extension-api`, `ui-kit`, `extension-sdk`) in publish order, writes and verifies `SHA256SUMS`, and is what the release workflows use to publish and promote. `verify-npm-tarballs.ts` checks all seven and installs them into an isolated project (platform tarballs via `overrides`).

`pack-npm.ts` also packs the experimental GPUI track (`gpui-builds.ts`): one `@nervekit/gpui-<triple>` per triple, each holding a `nerve-gpui` binary from `release/gpui-bins`, its asset licenses and an `os`/`cpu`/`libc` manifest, and `@nervekit/desktop@<version>-gpui`, built from `gpuiBundle`. That is the same runtime bundle with the GPUI launcher as `bin.js`, and no Electron, `main.js`, `preload.cjs` or `build/`. Its manifest has no `dependencies` and pins the native and GPUI platform packages exactly. The verify smoke installs it like the Electron build and also runs the host's `nerve-gpui --help`.

It packs `@nervekit/web` the same way from `webBundle` (launcher and daemon, no `dist/web`), with one `@nervekit/web-linux-<arch>` per program in `release/web-bins` (`web-builds.ts`; `pnpm gpui:web-serve --npm` builds them). On Linux the verify smoke installs it, starts it, pairs and stops it.

**Desktop bundle.** At pack time (`release/bundle-desktop.ts`) the built workspace output is bundled with esbuild (ESM, code splitting, no source maps) into one flat `dist/`; development keeps running unbundled `tsc` output. Entry points are `bin.js` (launcher), `main.js` (Electron main), `daemon.js` (the workbench-server `main` the desktop spawns; `node-process.ts` resolves it next to `main.js` in release mode), and the worker/subprocess entries that code references with `new URL("./x.js", import.meta.url)`: `html-to-markdown.worker.js`, `git-isolated-reader-helper.js` and the migrations `worker.js`. Shared chunks live in the same directory so every sibling reference resolves; keep new worker entries in `runtimeEntryPoints`. `preload.cjs` is already a standalone bundle and is copied as-is. Externals (`externalRuntimeDependencies` in `npm-manifests.ts`, plus `@nervekit/native-*` and node builtins) are the only manifest `dependencies`: `electron`. Runtime assets are copied to where the bundled code computes them (`assets` of each `DesktopBundle`): `dist/web` (UI), `dist/builtin` + `dist/guides` (skills, relative to the module), `dist/preload.cjs` and `build/` (found through the nearest `package.json`, as are `version` and `dist/web`). Third-party notices ship as esbuild `*.LEGAL.txt` files next to the chunks plus `THIRD-PARTY-LICENSES.txt` (each bundled package's license file). The tarball must contain no `.map`, `.d.ts`, `.tsbuildinfo` or `node_modules`; the verify smoke runs `bin.js --version`, checks every bundled import resolves, starts the bundled `daemon.js` headless under plain Node on a free port (health, `index.html`, a static asset; stopped by PID) and runs the HTML-to-Markdown and git helper entrypoints. The verify step checks that bundled imports resolve.

**One-time setup per new package.** Trusted publishing (OIDC) can only be configured for packages that already exist on npm. Publish an initial version manually (`npm publish --access public --tag next` on a packed tarball; `--tag next-gpui` for a `@nervekit/gpui-<triple>` package), then add the trusted publishers listed in the [release runbook](../docs/runbooks/release.md#one-time-setup).

See [Contributing](../CONTRIBUTING.md) for test selection and validation, and the [release checklist](../docs/runbooks/release.md) for the release workflows and local validation commands.
