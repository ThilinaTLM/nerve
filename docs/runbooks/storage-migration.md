# Storage migration: add or extend a step

Design and invariants are in [Storage migrations](../architecture/migrations.md). This is the procedure.

The home steps `0001`–`0008` are frozen in the [migrator bundle](../../js/migrator/README.md); the server plans them from `js/migrator/migrations.lock.json`. No Rust home step or step runner exists yet. The first one is `0009-…`, under `crates/nerve-storage/src/home/steps/<id>/`, and needs the step runner that [the design](../proposals/rust-migration/areas/03-storage-migrations.md#after-the-first-release) describes. A SQL schema change appends to `db::MIGRATIONS` in `nerve-storage` and needs the user's approval first.

1. Read the workspace version in `Cargo.toml`: it is the latest release. Extend the single unreleased step for changes since that release, or create one when there is none.
2. Define owned inputs and isolated units using frozen local shapes and helpers. Keep legacy deletion in commit so earlier failures remain reversible. Do not read project files; project formats change through their own version chains.
3. Write fixture tests for corruption, set-aside, rollback and resume. Include byte-preservation and quarantine assertions where the step changes sources.
4. Rehearse on a stopped home copied into an unused slot, following the slot rule in the root [`AGENTS.md`](../../AGENTS.md): `cargo xtask storage rehearse --from <stopped-home> --slot N`.
5. Run `cargo xtask storage validate-history --home data/storage-N` and read every report's set-aside list. A clean exit only proves the history parses; an unexpected set-aside usually means a source was validated with the wrong shape.

Rehearsal limits: tests that inject errors do not cover every process-kill or durability boundary. Copied credentials can still reach real providers, and a daemon started on a copied home opens the registered projects' real directories, so point project paths at disposable locations first.
