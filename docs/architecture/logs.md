# Log output and the log viewer

Launch runs, background commands (`async_bash`) and extension frames show line-oriented output through one viewer and one paging model. This page owns the boundaries and the reasons; field-level contracts live in the linked code.

```mermaid
flowchart LR
  subgraph Sources
    L[Launch source<br/>seq cursors, push on launch.output]
    B[Async bash source<br/>byte-offset cursors, polls]
    X[Extension source<br/>backend.call, polls]
  end
  L & B & X --> W[createLogWindow<br/>paging · catch-up · cap · following]
  W --> V[LogView<br/>VirtualScroller, anchor end]
```

## Log window and view (ui-kit)

[`log-view/`](../../packages/ui-kit/src/lib/components/composites/log-view/) holds the contract and both halves:

- **`LogSource`** ([`log-source.ts`](../../packages/ui-kit/src/lib/components/composites/log-view/log-source.ts)): `tail`, `before(cursor)`, `after(cursor)`, an optional `subscribe` push hint and `live()`. Cursors are opaque strings, so sequence numbers, byte offsets and provider tokens (CloudWatch's forward and backward tokens) all fit. Line keys are unique and stable while the source exists; a line returned again under the same key replaces the loaded one (an unterminated last line that grew).
- **`createLogWindow`** ([`log-window.ts`](../../packages/ui-kit/src/lib/components/composites/log-view/log-window.ts)) is plain TypeScript and owns everything stateful: the initial tail, earlier pages, coalesced catch-up across `more` pages, dedupe, the line cap, stale-response generations and errors in both directions. `following` is explicit: paging back past the cap gives up the newest lines and stops following until `jumpToLatest`. While the reader is scrolled away (`hold`), appends stop at the cap so the lines being read are never trimmed. Sources with `subscribe` are not polled (except to retry a failure); others are polled while `live()`, backing off while nothing arrives. Push and polling run only while a view is active.
- **`LogView`** renders a window: virtualized rows anchored at the end, follow only while the reader is pinned to the end (only a user scroll unpins), earlier output loaded on a user scroll near the top, a jump-to-latest control and ANSI rendering. It pauses its window while the document is hidden.

_Why one window:_ launches and async bash had separate implementations of the same paging, coalescing and stale-response logic, and extensions need the same behaviour without reimplementing it.

The window belongs to the mounted view, not to global feature state: each host (desktop center tab, launches panel pane, mobile screen) creates its own and disposes it on unmount.

## Sources in the app

- **Launches** ([`launch-log-source.ts`](../../packages/workbench-app/src/lib/features/launches/state/launch-log-source.ts), [`launch-log-window.ts`](../../packages/workbench-app/src/lib/features/launches/state/launch-log-window.ts)): cursors are event `seq`s over `launch.logs` (`recent`, `beforeSeq`, `since_cursor`); `subscribe` listens to `launch.output` for the run, status events and reconnects; `live()` is false once the run is terminal.
- **Async bash** ([`async-bash-log-source.ts`](../../packages/workbench-app/src/lib/features/conversations/state/async-bash-log-source.ts)): cursors are byte offsets into the run's single output file over `asyncBash.logs`; lines are keyed by the offset of their first byte, a page that starts mid-line drops its partial first line, and only the text after a line's last carriage return is shown, as a terminal would. It polls while the command runs.
- **Extensions** build a source over their own backend methods through `host.backend.call` and render `LogView` from `@nervekit/extension-sdk/ui` ([extension platform](extension-platform.md#ui-contributions)).

## Launch output storage (server)

A run's bundle under `<data>/launches/<launch id>/` holds the raw `stdout` and `stderr` bytes, a combined file and the events JSONL, one row per line with a contiguous `seq`. The JSONL is the source of truth for queries.

- **Writes** go through one [`LaunchLogWriter`](../../packages/workbench-server/src/domains/launches/persistence/launch-log-writer.ts) per running launch with long-lived handles: raw bytes, then the combined file, then the JSONL rows, so a row never points at bytes that were not written. There is no `fsync` per chunk; files are synced when the run ends and on shutdown. _Accepted trade-off:_ a machine crash can lose the last moments of a run's output.
- **Reads** cost what they return. [`LaunchLogIndex`](../../packages/workbench-server/src/domains/launches/persistence/launch-log-index.ts) is a sparse in-memory `seq` to byte offset index (one checkpoint every `LOG_INDEX_STRIDE` events), extended by the writer on append and otherwise built by one streaming scan on first query, kept in a small LRU. `recent` and `beforeSeq` read backwards, `since_cursor` reads forwards from a checkpoint ([`launch-log-query.ts`](../../packages/workbench-server/src/domains/launches/application/launch-log-query.ts)); filtered modes (`errors`, `warnings`, `contains`, `regex`, `first_failure`) stream forwards. Each query works on a consistent prefix of the file, so concurrent appends never produce a torn read.
- **No retention cap.** A run keeps all of its output; `truncated` stays in the query contract for sources that discard output.
- **Bundles follow records.** Launch records live in memory, so at startup the adapters reconcile the bundle directory against the live records in the background and remove bundles of earlier daemon runs. Membership is checked per directory against the live map, so a launch started meanwhile keeps its bundle.

## Change risk

| Change                                     | Risk                                                                                            |
| ------------------------------------------ | ----------------------------------------------------------------------------------------------- |
| `LogSource`, `LogView` or window behaviour | Public SDK surface for installed extensions; additive only, or raise the oldest compatible SDK. |
| Events JSONL format or `seq` contiguity    | Index checkpoints and cursor semantics; old bundles must stay readable.                         |
| Write order in `LaunchLogWriter`           | A row could point at raw bytes that were never written.                                         |
| Calling `reconcile` with a snapshot set    | Deletes the bundle of a launch started during reconciliation.                                   |
