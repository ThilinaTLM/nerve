# Storage migrations

An upgrade changes the home before the server opens it. It owns the home only and never reads or writes project files; project files are converted when a feature reads them ([project configuration versions](configuration.md#project-file-versions)).

There are two ledgers:

- **SQL upgrades** (`crates/nerve-storage/sql/`, recorded in `schema_migrations`) for a change inside the database.
- **Home steps** (recorded in `manifest.json`) for a change across files, settings and the database.

## The frozen steps

Home steps `0001` to `0008` were released by the TypeScript server. They are kept as one committed bundle, [`crates/nerve-storage/migrator`](../../crates/nerve-storage/migrator/README.md), which the server runs with Node 24 while it holds the home lock (`crates/nerve-storage/src/migrator/mod.rs`). The server plans from `crates/nerve-storage/migrator/migrations.lock.json`; `cargo xtask storage migrator-check` verifies the bundle. No Rust home step exists yet ([runbook](../runbooks/storage-migration.md)).

## What a step guarantees

- **Admission first.** A home that is too old, has an unreadable manifest, an unexpected ledger or an unknown layout is rejected before anything is touched. A fresh home starts at the current layout with the steps recorded.
- **Sources are kept until verified.** A step preserves sources and journals replaced files, converts, verifies, and only then deletes legacy files. Rollback is possible up to that point; after it, an interrupted step resumes.
- **Damage is isolated.** An item that fails to convert (a conversation, a settings file) is moved to quarantine with its reason, and the step runs again without it. Only a failure of the whole home stops the upgrade and asks the user to retry or roll back.
- **Rollback undoes the failed step only.** What earlier steps converted stays. When the disk is too full to write the failure report, no rollback is offered; freeing space and retrying completes the upgrade.
- **It is reported.** What was set aside and what was lost is written to a report. The clients show it once from the bell until the user dismisses it.
- **Released steps never change.** Their checksums are locked; a fix is a new step.

## What it logs

The server writes the log lines itself, from the progress the migrator sends: each step with its duration, and every five seconds how far a long one is. The migrator's own lines on stderr are dropped, because Node holds them back while a step works. SQL upgrades are logged with their duration too.

## Offline use

`nerve-server migrate --home <dir> [--dry-run]` runs the upgrade without starting a server. `cargo xtask storage rehearse --from <home> --slot N` runs it on a copy, and `cargo xtask storage validate-history --home <stopped home>` parses every stored event and tool call with the current contracts.
