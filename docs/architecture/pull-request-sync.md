# Pull request and issue sync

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
- **One rate-limit budget per host** ([`budget.rs`](../../crates/nerve-workspace/src/github/budget.rs)), shared by all repositories and by issues.
- **Small events.** The change notice carries no data; reading the snapshot never waits on GitHub.
- **No webhooks.** A local daemon has no public endpoint.

## Issues

[`git/issue_sync/`](../../crates/nerve-workspace/src/git/issue_sync/mod.rs) does the same for open issues, as a service of its own: an issue has no checks, branch or expected successor, so most of the pull request policy would be dead weight.

- **One list, several readers.** The Issues panel, the issue tabs and the `@` suggestions read the same snapshot, so they never ask GitHub twice. Suggestions refresh an old list but never keep it polling.
- **The probe covers closed issues too.** An issue that closes moves to the front of the recently updated ones, but may be anywhere in the open list. GitHub counts pull requests as issues here, so their activity can cause a list read that finds nothing new.
- **At most 100 issues per repository.** Beyond that, a search in the panel also asks GitHub (`github.issue.search`).
- **Text is read per issue** (`github.issue.get`), again when the list reports that the issue changed or left it.
- **Read only.** Agents change issues with `gh`. One that a conversation creates shows up at once; other edits with the next poll.

GitHub is called over HTTP with the token `gh` holds ([`api.rs`](../../crates/nerve-workspace/src/github/api.rs)).

## Where it lives

| Concern         | Code                                                                        |
| --------------- | --------------------------------------------------------------------------- |
| Contracts       | [`git.rs`](../../crates/nerve-contracts/src/domains/git.rs)                 |
| Sync service    | [`git/pr_sync/`](../../crates/nerve-workspace/src/git/pr_sync/mod.rs)       |
| GitHub requests | [`github/`](../../crates/nerve-workspace/src/github/mod.rs)                 |
| Issue sync      | [`git/issue_sync/`](../../crates/nerve-workspace/src/git/issue_sync/mod.rs) |
| Client models   | [`github/`](../../crates/nerve-app/src/github/mod.rs)                       |
