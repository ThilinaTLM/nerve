# Pull request sync

The server keeps an in-memory snapshot of each watched GitHub repository's pull requests and checks, refreshes it from GitHub and notifies clients when it changes. It follows the watch and invalidate-then-read model of [Git workspace sync](git-workspace-sync.md#design-decisions).

```mermaid
flowchart LR
  Signals[Operations, moved refs, references, hints] --> S[Sync service]
  W[Watch demand] --> S
  S --> P[Conditional REST probes]
  P -->|changed| G[GraphQL fetch] --> SNAP[(Snapshot)]
  SNAP -->|github.pr.changed| C[Client]
```

## Design decisions

- **REST detects changes; GraphQL fetches details.** A conditional request answered `304` does not count against GitHub's rate limit, so GraphQL runs only for pull requests that changed.
- **Keyed by `host/owner/name`,** so worktrees and clones of one remote share a snapshot and a polling schedule.
- **Signals make updates feel immediate:** Git operations, moved remote refs, pull requests a conversation created and client hints trigger a probe. Shell output is not parsed for pushes.
- **Polling follows demand:** faster while checks are pending or a pull request is expected, not at all without a watch ([`policy.rs`](../../crates/nerve-workspace/src/git/pr_sync/policy.rs)). Pull request watches are separate from Git watches.
- **One rate-limit budget per host,** shared by all repositories.
- **Small events.** The change notice carries no data; reading the snapshot never waits on GitHub.
- **No webhooks.** A local daemon has no public endpoint.

GitHub is called over HTTP with the token `gh` holds ([`api.rs`](../../crates/nerve-workspace/src/github/api.rs)).

## Where it lives

| Concern                     | Code                                                                      |
| --------------------------- | ------------------------------------------------------------------------- |
| Contracts                   | [`git.rs`](../../crates/nerve-contracts/src/domains/git.rs)               |
| Sync service                | [`git/pr_sync/`](../../crates/nerve-workspace/src/git/pr_sync/mod.rs)     |
| GitHub requests             | [`github/`](../../crates/nerve-workspace/src/github/mod.rs)               |
| Pull request views          | [`github/`](../../crates/nerve-app/src/github/mod.rs)                     |
