# Native state and rendering (GPUI client)

**Status:** Proposed · **Labels:** native, desktop-gpui, architecture, performance

> Restructures how the GPUI client (`packages/desktop-gpui`) holds state and decides what to re-render, so cost follows what changed on screen instead of everything that happened. It splits the one `Store` entity into models that change independently, gives each screen region a cached view that observes only its own models, turns transcript rows into cached views, and moves layout work out of `render()`. It also sets the rules new code follows and the tests that keep them. Nothing here changes the daemon, the protocol or the database.

## Problem

Any change anywhere in the client re-renders the whole window. A perf trace (`.nerve/skills/gpui-qa/performance.md`) of slot 3 while one conversation ran 3 sub-agents and 2 background commands, with that conversation open and its parent idle, showed:

| Measurement (busy 350 s)      | Value                                                                                                                            |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `conversation.live` notices   | up to 32/s, each followed by `workspace.sync_thread_views` and a draw                                                            |
| Renders per draw              | 1.00 for Workspace, StatusBar, Notifications, GitPanel, BranchPicker, ConversationsPanel, Composer, PromptEditor, TranscriptView |
| `TextArea` renders per draw   | 1.75–1.97                                                                                                                        |
| Transcript rows rebuilt       | 38/s average, 2–8 per draw, while the shown conversation was idle                                                                |
| `TreeView<GitKey>` prepaint   | 1269 times (0.85 s) with nothing in the git panel changing                                                                       |
| Worst frame                   | 55 ms: `TranscriptView` prepaint 50.9 ms when a message with a Markdown table arrived                                            |
| Idle window, composer focused | about 1.2 draws/s, every view re-rendered on each                                                                                |

On a fast machine this stays within budget (p95 4.3 ms, main thread 3% busy). The cost is proportional to the number of running conversations times the number of views, so it turns into lag with more parallel work, a slower machine or a debug build. Every new panel or view adds to the cost of every event.

## How GPUI decides what to re-render

These are the mechanics the design relies on, read from the `gpui` 0.3.0 source (`~/.cargo/registry/src/*/gpui-0.3.0/src/`).

1. **`cx.notify()` invalidates one entity.** `App::notify` (`app.rs`, `fn notify`) marks the entity dirty in each window that read it during its last draw, and that window draws again. Windows track the entities their views read (`detect_accessed_entities`), so notifying a model that any view read is enough to cause a draw.
2. **Every draw renders the root view, and an uncached child renders whenever its parent does.** `request_layout_view` (`view.rs`) calls `render` unless the element is cached. A view embedded with `.child(entity)` re-renders on every draw of its parent, whether or not it changed.
3. **A cached view is replayed until it is notified itself.** `Entity::cached(style)` / `AnyView::cached(style)` reuse the previous frame's prepaint and paint unless the view's own entity is in `dirty_views`, the bounds, content mask, text style or opacity changed, or `Window::refresh` ran (`view.rs`, `prepaint_view`). Notifying a model a cached view reads does not invalidate that view; it must observe the model and notify itself.
4. **A cached view is laid out from its style, not measured from its contents.** It needs a definite size from the style it is given.
5. **A cached view does not see globals change.** Only its own notify, its bounds, content mask, text style or opacity invalidate it. A change to a global that affects appearance (theme, reduced motion, icon caches) must call `cx.refresh_windows()`, which bypasses every cache. `nerve_ui::theme::set_theme` already does.
6. **`window.request_animation_frame()` notifies the view that is rendering** (`window.rs`), so an animation re-renders that view and, by rule 2, every uncached view under it.

So the granularity of entities decides what gets invalidated, and cached views decide where a re-render stops. The client today has one large `Store` entity and an uncached view tree (2 `.cached` uses in the app), which makes every event a full-window re-render.

## Current state

- **`Store`** (`crates/nerve-app/src/store.rs`, 2376 lines) holds the client, connection state, projects, conversation summaries per project, tabs, open threads, agent views, unseen results, project memory, sending/forking flags, errors, daemon status, async bash per conversation, dirty files, the file readout, and handles to `GitWorkspace`, `PrModel`, `LaunchModel` and `FilesModel`. It has 55 `cx.notify()` calls. `Store::handle` ends with an unconditional `cx.notify()`, and `handle_notice` notifies again, so a `conversation.live` notice notifies the Store twice even though it changes only one `Thread`.
- **`Thread`** (`store.rs`, `pub struct Thread`) is already an entity per open conversation: transcript, queue, async bash, children, working directory, compaction, stopping flag and an activity tick task. Live deltas update it and notify it.
- **Observers of the whole Store:** 21 `observe`/`subscribe` sites. `shell/workspace.rs` (`observe_in`, runs `sync_thread_views` and `refresh_project_sections`, then notifies), `shell/status_bar.rs`, `panels/conversations.rs` (full `rebuild`), `panels/git/mod.rs`, `panels/launches/mod.rs`, `panels/pull_requests/mod.rs`, `views/launchpad.rs`, `views/notifications.rs`, `views/composer/mod.rs`, `composer/state.rs`, `launch_output/mod.rs`, `command_output/mod.rs`, `git_diff.rs`. Most notify themselves on every Store change.
- **Views:** 73 `impl Render`. Workspace embeds its regions uncached (`.child(self.status_bar.clone())`, `.child(self.composer.clone())`, …). The precedent for a cached view is the transcript's activity row (`views/transcript/activity.rs`, `content.cached(style)` with a fixed row height, drawn uncached while it animates).
- **Transcript:** `TranscriptView` (`views/transcript/mod.rs`) renders GPUI's `list` with `render_row` for every visible row on every render; rows are elements, not views. `RowCache` keeps one parsed `MarkdownDoc` per row by version (`views/transcript/cache.rs`). `sync` notifies even when a delta produced no changes, and the Store's `schedule_tick` notifies on every timer wake. `notify_once_per_frame` already coalesces live changes per frame.
- **Markdown tables:** `markdown/table.rs` `measure` walks every character of every cell for each column on every render; nothing is cached.
- **Tests:** no GPUI tests exist in the app; `gpui` has a `test-support` feature with `TestAppContext`.

## Goals

1. Each change re-renders only the views that show the changed data. A live notice for a conversation that is not on screen causes no draw.
2. Rendering cost does not grow with the number of open panels, tabs or running conversations. Adding a panel adds no work to unrelated events.
3. Streaming re-renders only the streaming row, and animations re-render only the animated view.
4. `render()` only builds elements from precomputed data; parsing and measuring happen when data changes.
5. Rules and tests that keep these properties as the app grows (see [Rules for new code](#rules-for-new-code) and [Guardrails](#guardrails)).

## Non-goals

- Daemon, protocol, contract or schema changes. Coalescing `conversation.live` on the daemon side is out of scope; revisit it with the WP3 measurements, when a live notice for a conversation that is not on screen should already cost the client almost nothing.
- Visual or behavioural changes. Every screen looks and acts the same afterwards.
- Changes to `gpui` itself. If a spike in WP0 finds a blocker in `gpui`, that becomes its own proposal.
- Code editor, terminal-like output panes and media views beyond making them cached regions.

## Decisions

1. **Split state into entities instead of adding typed events to one Store.** GPUI invalidates per entity, so entity granularity is invalidation granularity. With one Store, every view that reads it is woken by every change and must filter events by hand; correctness depends on each handler. With separate models, a view that observes only what it shows is correct by construction, and GPUI's access tracking does the rest.
2. **`Store` becomes `Hub`, a router and command facade.** `Hub` owns the daemon clients, routes incoming events to the model they belong to, holds the handles to those models, and keeps the command methods (`send`, `fork`, `open_tab`, …). It holds no state that views read and never calls `cx.notify()`. The rename makes that role visible: a type called `Store` invites new state. `Session` was not chosen because the protocol layer already uses it (`ProtocolClientSession`). `StoreEvent` becomes `HubEvent`, and `store.rs` becomes `hub.rs` with the models in their own modules.
3. **`notify` means "my state changed"; events mean "something happened once".** A model notifies only after a real change and compares before notifying. `StoreEvent`s that describe a state change (`AsyncBashChanged`, `ConversationDefaultsChanged`) are replaced by observing the model that holds that state. Events remain for one-off happenings (`DraftSent`, `FileOpened`, `CloseGuard`, local notices).
4. **Every screen region is a cached view, and Workspace only lays them out.** Regions are given a definite size by the layout (panels, status bar, title bar, tab bar, transcript area). Workspace's render reads layout state only.
5. **Transcript rows become cached row views with measured heights.** A row is rendered uncached once per (row version, width, theme) to measure its height, then embedded cached at that height. This gives per-row invalidation inside GPUI's `list`, which needs heights anyway. WP0 proves this before WP3 depends on it.
6. **Derived layout lives next to the data, keyed by what it depends on.** Parsed Markdown, table column widths, shaped text and highlights are computed when the data or width changes and stored with their key; `render()` reads them.
7. **Animations use scene animations where GPUI has them** (`TimedTransformation`, as the streaming caret does) and otherwise run in the smallest view that shows them.

## Design

### Models

Each model is an `Entity<T>`; the table names the state and where it moves from. What stays in `Hub` is what views do not read: the daemon clients (`client`, `workbench`), `daemon`, the event tasks, the handles to the models below (including one `Conversation` and one `TranscriptModel` per open conversation, replacing `threads`), and `forked_clear`.

| Model                            | Holds (moved from `Store` unless noted)                                                                                     | Changes when                                     |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| `ConnectionState`                | `connection`, `ever_connected`, `lifecycle`, `daemon_status`, `supervisor`                                                  | connect/disconnect, status poll                  |
| `ProjectIndex`                   | `projects`, `selected_project`, `memory`, `home`                                                                            | project list or selection changes                |
| `ConversationList` (per project) | that project's `ConversationSummary` list, `unseen` for it                                                                  | `conversation.changed` / deleted for the project |
| `Tabs`                           | `tabs`, `pending_tabs`, `dirty_files`, `pending_close_focus`, `agent_views`, `file_readout`                                 | tab opened, closed, moved, activated, dirtied    |
| `Conversation` (per open id)     | from `Thread`: summary, `queue`, `async_bash`, `children`, `compaction`, `stopping`, `working_directory`, `loaded`, `error` | summary, queue, children, commands change        |
| `TranscriptModel` (per open id)  | from `Thread`: `transcript`, `processed_seq`, live drafts, row versions, activity ticks                                     | stream events, live deltas, ticks                |
| `SendState`                      | `sending`, `forking`, `forked`, `error` (the last command error, shown by the composer)                                     | send/fork in flight                              |
| `BackgroundCommands`             | `async_bash` (every known command by id, for command output tabs)                                                           | `asyncBash` notices, snapshots                   |
| existing                         | `GitWorkspace`, `PrModel`, `LaunchModel`, `FilesModel`                                                                      | unchanged                                        |

`Thread` is split in two because its parts change at very different rates: a live delta must not wake the tab bar, sidebar status or sub-agent list, and a status change must not rebuild transcript rows.

Every setter goes through one helper that compares and reports change, so "notify only on change" is the default rather than something each call site remembers:

```rust
/// Assigns and returns whether the value changed.
fn assign<T: PartialEq>(slot: &mut T, value: T) -> bool
```

A model method that changes several fields notifies once at the end if any changed.

### Event routing

```mermaid
flowchart LR
  WS[daemon events] --> S[Hub: route by type and id]
  S -->|conversation.live, stream| TM["TranscriptModel(id)"]
  S -->|conversation.changed| CL["ConversationList(project)"] & CV["Conversation(id), if open"]
  S -->|asyncBash, queue, children| CV
  S -->|connection| CS[ConnectionState]
  S -->|git, launches, PRs, files| EX[existing models]
  S -->|one-off happenings| EV[HubEvent]
```

- `Hub::handle` dispatches and returns; it neither notifies nor touches models other than the target.
- A notice for a conversation that is not open updates `ConversationList` only if the summary changed, and is otherwise dropped.
- `sync_thread_views` runs when `Tabs` changes (the set of open conversations), not on any other change.

### Views

Each view holds the handles of the models it shows, observes exactly those, and notifies itself. The table is the target mapping; WP2 confirms it against each view's `render`.

| View (cached region)                                                     | Observes                                                                      |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| `Workspace` (root, layout only)                                          | `Tabs` (active tab, layout), panel visibility                                 |
| title bar, tab strip (new views; drawn inside `Workspace::render` today) | `Tabs`, `Conversation` of each open tab (title, status)                       |
| `StatusBar`                                                              | `ConnectionState`, `GitWorkspace`, `LaunchModel`, `Tabs` (readout)            |
| `ConversationsPanel`                                                     | `ProjectIndex`, `ConversationList` of visible projects                        |
| `GitPanel`, `FilesPanel`, `LaunchesPanel`, `PullRequestsPanel`           | their existing models, `ProjectIndex` (current project)                       |
| `Notifications`                                                          | its own list, fed by `HubEvent` local notices                                 |
| `Composer`                                                               | `SendState`, its draft state (`composer/state.rs`), the target `Conversation` |
| `PromptEditor` (cached inside `Composer`)                                | its own text buffer; publishes its content height to the composer layout      |
| `TranscriptView`                                                         | `TranscriptModel`, `Conversation` (status for the tail)                       |
| row views                                                                | their row in `TranscriptModel` (by version)                                   |

Embedding: a region is embedded with `.cached(style)` where the layout gives it a definite size. A region sized by its content (the composer as it grows, a toast) gets its height from its model (measured once per content change, as rows are) or stays uncached if its render is trivially cheap and it has no expensive children. The composer and its prompt editor are separate cached views: typing is the most frequent event in the app, so a keystroke re-renders only the editor, and the editor publishes its content height so the composer can size itself without re-rendering. Other text areas inside a cached region are covered by that region; a `TextArea` only re-renders when it or an ancestor up to the nearest cached view is notified.

### Transcript

- `TranscriptModel` produces a list of rows, each with a stable key and a version that increases when its content changes. Live deltas and ticks change only the affected row's version and notify only if a version changed. The empty-changes notify in `TranscriptView::sync` goes away.
- `TranscriptView` keeps a row view entity per realized row (the visible rows plus overdraw), created on demand and dropped when the row leaves the realized range or the conversation closes. The `list` item closure embeds `row.cached(style)` with the height measured for (version, width, theme).
- Measuring: when a row's key is new or its version, width or theme changed, the row renders uncached once and its height is stored; the next draw uses the cached path. Heights live with `ListState`'s item sizes where it allows; if `ListState` re-measures items every frame, a thin wrapper in `nerve-ui` (`components/cached_list.rs`) feeds it the stored heights, and every row stays cached. A custom virtual list and a `gpui` patch were rejected: the first is the most code to maintain, the second ties us to `gpui` releases.
- A row animates uncached while its animation runs, and returns to cached when it settles, as the activity row does now.
- Streaming text uses the existing per-frame coalescing (`notify_once_per_frame`) and re-renders only the streaming row.

### Derived layout

- Markdown documents are parsed when a row's text changes (already true, `RowCache`). While streaming, a table that is not complete yet stays in the live tail and is re-parsed at most once per frame, not once per delta.
- Table column widths (natural and minimum per column) are computed once per (row version, font size) and stored with the parsed document. `table::render` reads them.
- Large documents parse on the background executor; the row shows the previous parse until the new one is ready.

### Animations and timers

- Spinners and breathing indicators use scene animations (`TimedTransformation`), which cost no re-render.
- Animations that need re-renders run in the smallest view that shows them, ideally a row or a leaf component inside a cached region.
- Timers (activity elapsed time, polls) notify the model that owns the value, and only when the displayed value changes (for example, once per displayed second).

## Rules for new code

These become `packages/desktop-gpui/AGENTS.md` in WP5, so agents and people follow them without reading this proposal.

1. **State that changes independently lives in its own entity.** If two things change at different rates or are shown by different views, they are separate models.
2. **Notify only after a real change.** Use the compare-and-assign helper; a method notifies at most once.
3. **A view observes exactly the models it reads in `render`.** It does not read a model it does not observe; under caching that shows stale data.
4. **Embed a region view with `.cached(style)`.** Use an uncached `.child(entity)` only for a leaf whose render is cheap and whose parent rarely re-renders, and say why in a comment.
5. **`render()` builds elements from ready data.** Parsing, measuring, sorting and filtering happen when the data changes.
6. **Use events for one-off happenings, not for state.** If a view needs to show it, it is state in a model.
7. **A global that changes appearance calls `cx.refresh_windows()` when it changes.** Cached views do not observe globals.
8. **A new view or model gets a render-count test** for the event it must not react to (see [Guardrails](#guardrails)).

## Guardrails

- **Render-count tests.** Add `gpui` with `test-support` as a dev-dependency of `nerve-app` and a small harness that opens the Workspace on fixture data and counts renders per view type. It reuses the `perf_rendered!` hook, which compiles to nothing without `nerve-ui/perf`, so `nerve-app`'s dev-dependencies enable a counting-only feature (`nerve-ui/render-count`, without the profiler and file output) that `perf` then builds on. Initial tests:
  - a live notice for a conversation that is not open: no view renders;
  - a live notice for the shown conversation: only `TranscriptView` and the affected row render;
  - a git status change: only `GitPanel` and `StatusBar` render;
  - a keystroke in the composer: only the composer region renders.
- **Perf scenario in the gpui-qa skill.** The load used for the [Problem](#problem) measurements (3 sub-agents and 2 background commands in TestApp) becomes a documented scenario with its expected report, so a regression shows up as numbers.
- **`perf idle`** with the composer focused passes (no draws for 3 s, or only the caret's own view if the caret needs one).

## Work breakdown

```mermaid
flowchart LR
  WP0 --> WP1 --> WP2
  WP0 --> WP3
  WP1 --> WP3
  WP0 --> WP4
  WP2 --> WP5
  WP3 --> WP5
  WP4 --> WP5
```

### WP0: Spikes, harness, baseline

- Render-count test harness ([Guardrails](#guardrails)); the first tests are written against the current code and fail where the [Problem](#problem) says they should.
- Spike: a cached view keeps its accessibility nodes, focus, hit testing and tooltips when replayed (the gpui-qa driver reads the accessibility tree). Test on the activity row and on one panel.
- Spike: cached row views with measured heights inside `list`: whether `ListState` reuses a stored height or needs the `nerve-ui` wrapper, correctness while scrolling, resizing and streaming, and the cost of the extra measure render.
- Find what notifies at 1.2/s in an idle window with the composer focused (add `perf_count!` at the candidate notify sites) and why `TextArea` renders about twice per draw.
- Record the baseline with the perf scenario.

### WP1: Models and routing

- Introduce `ConnectionState`, `ProjectIndex`, `ConversationList`, `Tabs`, `Conversation`, `TranscriptModel`; move fields and methods from `Store` and `Thread`.
- Rename `Store` to `Hub` (`store.rs` → `hub.rs`, `StoreEvent` → `HubEvent`) once it holds no observable state, as its own commit so each step's diff stays readable.
- `Store::handle` routes and never notifies; remove its own `cx.notify()` calls.
- Add the compare-and-assign helper and use it in every setter.
- Replace state-carrying events with model observation.

### WP2: Views and cached regions

- Each region view takes the handles it needs, observes them, and drops its whole-Store observer.
- Workspace becomes layout only; regions are embedded cached; `sync_thread_views` runs on `Tabs` changes.
- Composer and prompt editor as separate cached views; the editor publishes its content height.

### WP3: Transcript rows

- Row versions in `TranscriptModel`; notify only on version changes.
- Row view entities, measured heights (with the `ListState` wrapper if WP0 shows it is needed), cached embedding, uncached while animating.
- Activity ticks notify only when the displayed value changes.

### WP4: Derived layout

- Cache table column widths per (row version, font size).
- Re-parse an incomplete streaming table at most once per frame.
- Background parsing for large documents.

### WP5: Rules, tests, docs

- `packages/desktop-gpui/AGENTS.md` with [Rules for new code](#rules-for-new-code).
- Remaining render-count tests; the perf scenario and its expected report in the gpui-qa skill.
- Update `packages/desktop-gpui/README.md` (state section) and remove this proposal.

## Acceptance

Measured with the perf scenario on the `profiling` build, on the development machine, compared with the WP0 baseline.

| Scenario                                                     | Target                                                                                            |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| 3 sub-agents and 2 background commands, parent open and idle | Workspace, StatusBar and side panels render ≤ 1/s; rows built only for rows whose content changed |
| Live notices for conversations that are not open             | no draws                                                                                          |
| Streaming into the shown conversation                        | ≤ 1 row view rendered per draw, plus the activity row                                             |
| Assistant message with a 20-row Markdown table arrives       | no frame over 16.7 ms                                                                             |
| Idle window, composer focused                                | `perf idle 3` passes, or only the caret's own view renders                                        |
| Git status change                                            | only `GitPanel` and `StatusBar` render                                                            |
| All render-count tests                                       | pass                                                                                              |
| gpui-qa sweep                                                | same screenshots and accessibility tree as before                                                 |

## Risks

- **Stale UI.** A cached view that reads a model it does not observe shows old data. Mitigation: rule 3, render-count tests per view, and the gpui-qa sweep before and after each WP.
- **Accessibility and input on replayed views.** If `gpui` does not carry accessibility nodes or focus through a cached replay, the driver and screen readers break. WP0 checks this first; a blocker becomes a `gpui` issue or proposal before WP2.
- **Row measuring cost.** Measuring every changed row twice (uncached, then cached) could cost more than it saves for short rows. WP0 measures it. All rows stay cached by decision; if measuring short rows is costly, make their measure render cheaper rather than exempting them.
- **Conflicts with work in flight.** WP1 and WP2 touch `store.rs`, `shell/workspace.rs` and every panel constructor. Land WP1 in small steps, one model at a time, each leaving the app working.

## Resolved questions

- **Row heights for cached rows:** if `ListState` cannot reuse a stored height, wrap it in `nerve-ui` and keep every row cached (not: cache only expensive rows, a custom virtual list, or a `gpui` patch).
- **Conversation summaries:** one `ConversationList` entity per project, matching the sidebar's per-project sections (not: one shared entity, or one entity per summary).
- **Prompt editor:** its own cached view inside the composer.
- **Daemon-side coalescing of `conversation.live`:** out of scope; revisit after WP3.
- **`Store`'s name:** renamed to `Hub` once it holds no observable state.
