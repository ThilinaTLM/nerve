# Git workspace sync

The server owns local Git state. It keeps a summary of every repository and worktree of a watched project, plus file detail for those a client is looking at, and notifies clients when either changes. [Pull request sync](pull-request-sync.md) uses the same model.

```mermaid
flowchart LR
  M[Monitor notices] --> S
  MUT[Git operations and fetch] --> S
  W[Per-connection watch] --> S
  S[Sync store] --> R[Git reads] --> SNAP[(Summaries and detail)]
  SNAP -->|git.workspace.changed| C[Client]
  C -->|read| SNAP
  C -->|watch| W
```

## Design decisions

- **Worktrees group under their repository.** Linked worktrees inside the project are found too.
- **Two tiers, read on demand.** Summaries (branch, ahead and behind, counts) for watched projects; detail only for worktrees a connection asks for. A hover sends a hint that warms detail on the server.
- **One bounded queue** with priorities, debouncing and coalescing, so a change during a read schedules one more. Where the change monitor cannot be trusted, a slow poll fills in ([`policy.rs`](../../crates/nerve-workspace/src/git/sync/policy.rs)).
- **Events invalidate, clients re-read.** Snapshots live in memory only. Without demand nothing is read; notices only mark entries dirty. A revision per project moves only when content changes, and `git.workspace.changed` carries no data.
- **The server fetches in the background,** one repository at a time, every 5 to 10 minutes, without prompting for credentials, backing off on failure ([`background_fetch.rs`](../../crates/nerve-workspace/src/git/background_fetch.rs)).

## Where it lives

| Concern                          | Code                                                                        |
| -------------------------------- | --------------------------------------------------------------------------- |
| Contracts                        | [`git.rs`](../../crates/nerve-contracts/src/domains/git.rs)                 |
| Git reading and commands         | [`nerve-git`](../../crates/nerve-git/src/lib.rs)                            |
| Sync store and watch             | [`git/sync/`](../../crates/nerve-workspace/src/git/sync/mod.rs)             |
| Change monitoring                | [`monitoring/`](../../crates/nerve-workspace/src/monitoring/mod.rs)         |
| Git panel                        | [`panels/git/`](../../crates/nerve-app/src/panels/git/mod.rs)               |
