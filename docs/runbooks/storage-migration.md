# Storage migration: add or extend a step

Design and invariants are in [Storage migrations](../architecture/migrations.md). This is the procedure.

The home steps `0001`–`0008` are frozen in the [migrator bundle](../../crates/nerve-storage/migrator/README.md); the server plans them from `crates/nerve-storage/migrator/migrations.lock.json`. No Rust home step or step runner exists yet. The first one is `0009-…`, under `crates/nerve-storage/src/home/steps/<id>/`, and needs the step runner described [below](#the-first-rust-step). A SQL schema change appends to `db::MIGRATIONS` in `nerve-storage` and needs the user's approval first.

1. Read the workspace version in `Cargo.toml`: it is the latest release. Extend the single unreleased step for changes since that release, or create one when there is none.
2. Define owned inputs and isolated units using frozen local shapes and helpers. Keep legacy deletion in commit so earlier failures remain reversible. Do not read project files; project formats change through their own version chains.
3. Write fixture tests for corruption, set-aside, rollback and resume. Include byte-preservation and quarantine assertions where the step changes sources.
4. Rehearse on a stopped home copied into an unused slot, following the slot rule in the root [`AGENTS.md`](../../AGENTS.md): `cargo xtask storage rehearse --from <stopped-home> --slot N`.
5. Run `cargo xtask storage validate-history --home local/slots/N/home` and read every report's set-aside list. A clean exit only proves the history parses; an unexpected set-aside usually means a source was validated with the wrong shape.

Rehearsal limits: tests that inject errors do not cover every process-kill or durability boundary. Copied credentials can still reach real providers, and a daemon started on a copied home opens the registered projects' real directories, so point project paths at disposable locations first.

`cargo xtask storage copy` removes OAuth sign-ins from the copy: providers replace the refresh token on use, so a copy that refreshes signs the original out. `--keep-oauth-sign-ins` keeps them.

## The first Rust step

Not built yet. Whoever adds `0009` builds the runner to these rules:

- There is one home ledger. The planner works on the migrator's metadata followed by the Rust steps, and still rejects unknown ids.
- Rust steps are checksummed like the frozen ones, and use the same work folder (`migrations/work/<id>/`), verification boundary, quarantine and reports.
- The journal is appended to, never rewritten, and synced once for each unit, before the unit changes its sources. The frozen framework reads, rewrites and syncs its whole journal for every file: step `0005` spends two and a half minutes on 1,441 files, most of it in `fsync`.
- The migrator runs only while one of `0001`–`0008` is pending. Home steps run before the database opens, so SQL upgrades after version 5 run last.
