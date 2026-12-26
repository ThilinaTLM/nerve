# Pull request sync

> Written for the TypeScript server. Paths now name the Rust file or crate that owns the subject; names of functions and types, and the statements about them, have not been checked against it.

The workbench server owns pull request state. A sync service keeps an in-memory snapshot of each watched GitHub repository's PRs and checks, refreshes it from GitHub, and notifies clients when it changes. It follows the snapshot, demand-watch and invalidate-then-reread model of [Git workspace sync](git-workspace-sync.md#design-decisions); this doc keeps only the PR-specific rules. Every PR surface renders from one shared store, so all surfaces agree.

```mermaid
flowchart LR
  Signals[Signals: mutations, remote refs, agent PR references, client hints] --> S
  W[Per-connection watch demand] --> S
  subgraph Server["Workbench server"]
    S[Sync service] --> P[Conditional REST probes]
    P -->|changed| G[Batched GraphQL fetch] --> SNAP[(In-memory snapshot)]
    P -->|304| S
  end
  SNAP -->|github.pr.changed| ST[Shared PR store]
  ST -->|snapshot read| SNAP
  ST --> UI[PR surfaces]
  UI -->|watch while visible| W
```

## Design decisions

- **REST detects changes; GraphQL fetches details.** An authorized conditional REST request that returns `304 Not Modified` does not count against GitHub's primary rate limit, while every GraphQL query costs points. Repository and checks probes therefore use ETags, and GraphQL runs only for PRs that actually changed. Polling GraphQL directly would make fast updates unaffordable.
- **Keyed by GitHub repository.** Snapshots are keyed by `owner/name`, not by checkout path, so worktrees and clones of one remote share one snapshot, ETag and polling schedule. Clients still address PRs by repository path; the server maps each path to its remote.
- **Signals, not faster polling, make updates feel immediate.** Mutations, branch and remote-ref changes from [Git workspace sync](git-workspace-sync.md), PR [references](conversation-discovery.md) in agent output and client hints trigger an immediate probe. Remote-tracking refs cover agents, terminals and external tools alike, so shell output is never parsed for `git push`.
- **Polling follows demand.** The scheduler polls faster only while pending checks are visible or a PR is expected, slower while PR surfaces are merely visible, and not at all otherwise. PR watches (`github.pr.watch.sync`) are separate from `git.workspace.watch.sync` because a PR tab can be open while the Git panel is closed, and filesystem and GitHub demand have different costs.
- **One rate-limit budget per host.** Rate-limit headers feed a shared budget: a primary or secondary limit pauses every repository on that host, probe cycles are staggered, and polling stretches when little of the limit remains.
- **Small events.** `github.pr.changed` carries a revision and changed PR numbers, not data. `github.pr.snapshot.get` reads memory and never waits on GitHub.
- **One entity per PR in the client.** Lists, the current-branch card, badges and PR tabs read and write the same store entry, so they cannot disagree. Filtering happens locally against the snapshot's capped set of open PRs; when the snapshot reports `truncated`, the client uses `github.pr.list`.
- **No webhooks.** A local daemon has no public endpoint. A relay or GitHub App could later feed in as one more signal.

## Where it lives

| Concern                                  | Owner                                                                                                                                                             |
| ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Snapshot, watch and event contracts      | [`git.rs`](../../crates/nerve-contracts/src/domains/git.rs); [`nerve-contracts`](../../crates/nerve-contracts); [`nerve-contracts`](../../crates/nerve-contracts) |
| Conditional probes and batched summaries | [`nerve-tools`](../../crates/nerve-tools)                                                                                                                         |
| Sync service and signal matching         | [`pr-sync/`](../../crates/nerve-workspace/src/git/pr_sync/mod.rs); [`nerve-server`](../../crates/nerve-server)                                                    |
| Tiers, backoff and retention             | [`nerve-server`](../../crates/nerve-server)                                                                                                                       |
| Client store and watch delivery          | [`nerve-app`](../../crates/nerve-app); [`nerve-app`](../../crates/nerve-app)                                                                                      |
