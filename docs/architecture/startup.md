# Startup and reconnection

```mermaid
sequenceDiagram
  participant C as Client
  participant D as nerve-server
  participant M as Migrator (Node)
  D->>D: Lock the home, bind HTTP with the boot routes
  D->>M: Run pending home steps
  C->>D: Read /api/lifecycle
  alt Storage opens
    M-->>D: Done
    D->>D: Open the database, mount the full routes
    C->>D: Connect the protocol channels
  else Storage fails
    M-->>D: Failure
    C->>D: POST /api/lifecycle/retry or /api/lifecycle/rollback
  end
```

## Why HTTP starts first

The server listens before it opens storage, so a slow or failed upgrade can be seen instead of looking like a dead process. The lifecycle states and failure details are in `crates/nerve-contracts`; the boot routes are `crates/nerve-server/src/http/boot.rs` and the storage phase is `crates/nerve-server/src/lifecycle/startup.rs`.

- A change of bind address or port made by an upgrade applies at the next start.
- A home that cannot be admitted (too old, unreadable manifest, unexpected ledger, unknown layout) fails with that kind, and no retry is offered for it ([migrations](migrations.md)).
- A failed upgrade leaves the server reachable to offer retry and, where possible, rollback. After a rollback it stays failed until it is stopped, so nothing upgrades the restored home again at once.
- A failure to build the services after storage opened ends the process.

## Clients

The desktop program uses the home's running server or starts `nerve-server`, and restarts one it started (`crates/nerve-client/src/supervisor.rs`). The desktop and browser clients draw progress, failures and storage decisions from the lifecycle (`crates/nerve-app/src/backend.rs`, `startup_failure.rs`). They refuse a server of another version, because both are built from one set of contracts.

After a lost connection a client reconnects and reloads its state. A remote server that refuses the device ends the connection: the desktop shows a signed-out screen and the browser reloads to the sign-in page.
