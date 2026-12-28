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

## What a start costs

`logs/startup.jsonl` has a line for every start. `appMountParts` splits the time after storage opened; look there first when a start is slow.

The start reads no conversation history, except of conversations with work to recover, because the pages of a large database are rarely in memory then. Idle conversations are settled together in one transaction (`crates/nerve-core/src/recovery.rs`).

## Log lines

Every program logs with `tracing` through `crates/nerve-log`, which sets the line format, the filter and the shape of a stored record. Dependencies that use the `log` crate arrive through its bridge under their own module names. `cargo xtask check policies` refuses the `log` macros and `env_logger`.

| Program                                | Prints          | Shows without `NERVE_LOG`           | Also writes                                                             |
| -------------------------------------- | --------------- | ----------------------------------- | ----------------------------------------------------------------------- |
| `nerve-server` (the daemon, `migrate`) | stdout          | `info`                              | `logs/application-*.jsonl`                                              |
| `nerve-gpui`                           | stderr          | `warn`, some libraries only `error` | `logs/desktop-*.jsonl`, and its warnings and errors to the server's log |
| `nerve-lab`                            | stderr          | `warn`                              |                                                                         |
| Browser, Android                       | console, logcat | `info`                              | warnings and errors to the server's log                                 |

`NERVE_LOG` (such as `nerve_app=debug,warn`) replaces that filter, also for a server that the desktop starts. It does not change what the files get. Lines have no colours when the output is not a terminal or `NO_COLOR` is set. The files are written only while application logging is on, except that a panic of the desktop is always recorded. The fields `conversation_id`, `project_id`, `agent_id`, `run_id`, `tool_call_id`, `request_id`, `launch_id`, `duration_ms` and `error` of an event become fields of the stored record; other fields go into its `context`.

Commands whose stdout is data, such as `storage validate-history`, print no log lines. An error that ends the process goes to stderr.

## Clients

The desktop program uses the home's running server or starts `nerve-server`, and restarts one it started (`crates/nerve-client/src/supervisor.rs`). The desktop and browser clients draw progress, failures and storage decisions from the lifecycle (`crates/nerve-app/src/backend.rs`, `startup_failure.rs`). They refuse a server of another version, because both are built from one set of contracts.

Once connected, a client lists the projects and their conversations and restores its tabs, but loads only the conversation on screen. The others load when they are first shown: a long history is megabytes, and loading them together delays the visible one.

After a lost connection a client reconnects and reloads its state. A remote server that refuses the device ends the connection: the desktop shows a signed-out screen and the browser reloads to the sign-in page.
