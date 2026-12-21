# Native transcript (GPUI client)

**Status:** Implemented · **Labels:** feature, native, desktop-gpui, ui, performance

> Brings the GPUI client's conversation transcript (`packages/desktop-gpui`) to parity with the Svelte transcript: virtual scrolling, scroll control and scrollbars, every transcript item and tool view, real-time streaming, and the motion that goes with it. Nothing here changes the daemon or the database.

## Problem

The GPUI transcript renders five item kinds as plain rows. It has no tool views, results, diffs, approvals or questions, no scrollbars, and no motion beyond spinners. It also does work in proportion to the whole conversation on every streamed delta: every row is rebuilt from every event, and Markdown is parsed again on every frame for every visible row. Long or busy conversations will stutter before they look right.

## Current state

- **List:** `views/thread_view.rs` (238 lines) renders gpui's `list` with `ListState` (`ListAlignment::Top`, `FollowMode::Tail`, 1000 px overdraw). Rows are `user`, `text`, `thinking` (clamped to 4 lines), a one-line `tool` row (glyph, name, argument summary, approval/input badge) and `notice`.
- **Model:** `transcript.rs` keeps the head-path events plus live drafts and builds `Vec<Item>` from scratch in `items()`. `ThreadView::sync` diffs the old and new vectors and splices from the first difference, so each delta costs O(events).
- **Markdown:** `markdown.rs` parses with pulldown-cmark on every render. Code blocks are unhighlighted, tables are flattened to text, and links don't open.
- **Loading:** `store.rs` `load_thread` fetches the snapshot and the whole history (500 events per request) before the first paint, as the web app does (`conversation-history.ts` `fetchCompleteHistory`).
- **Live data used:** `assistant_text`, `assistant_thinking`, `tool_call_arguments` and `execution_activity` deltas. `tool_progress` (live tool output) is dropped.
- **Contracts available to the client:** the stored tool response carries `user_projection` (`args_preview`, `result_preview`, `preview_overflow`), `started_at` and `outcome`. The snapshot carries `tool_calls` (state, `interaction`), `queue`, `children`, `async_bash` and `compaction`. `toolCall.getDetails`, `interaction.resolve` and `conversation.fork` exist in the daemon but are not exported to the native client yet (`packages/contracts/scripts/export-native-client-schema.ts`).
- **Scrollbars:** there are none anywhere in the app. gpui 0.3.0 has no scrollbar widget, only hooks on `ListState`.

### The web transcript (what parity means)

References are under `packages/workbench-app/src/lib/presentation/` unless stated otherwise.

- **List:** `transcript/TranscriptList.svelte` with TanStack Virtual: estimated row height 120, overscan 10, end anchor, per-conversation row height cache (LRU of 12 scopes, `ui-kit/…/virtual-list/row-height-cache.ts`).
- **Scroll control** (`transcript/conversation-scroll.svelte.ts`, `conversation-scroll-intent.ts`):
  - Follow the bottom within 32 px. Only explicit user intent stops following: wheel up, scroll keys, touch, scrollbar drag.
  - "Jump to latest" appears 120 ms after leaving the end. It scrolls smoothly within 2400 px and jumps beyond that.
  - Position is remembered per conversation (`{top, atEnd}`).
  - 24 px edge fades appear when the list can scroll further.
- **Rows:** user bubble (with queued-prompt actions), assistant Markdown (with Copy, Quote and Read aloud), thinking groups, tool cards, compaction, run status, task, system and tool-error notices, a trailing run-activity row, and tool folds that collapse runs of settled calls.
- **Tool views** (`tools/views/registry.ts`): read, bash, python, edit, write, grep, find, ls, ask_user, subagent, plan_present, extension, web_fetch, quick_script and generic. They share a card shell (`tools/cards/`), executing skeletons and an output block that shows the last 6 lines, with ANSI and diff colouring.
- **Streaming** (`ui-kit/src/lib/scheduling/`, `renderers/markdown/`):
  - Deltas are buffered per frame.
  - Markdown is split into a stable prefix (cut at the last blank line outside a fence) and a live tail.
  - A reveal pacer shows text at a minimum of 45 characters/s with a 0.25 s target lag, and new chunks fade in over 220 ms.
  - Highlighting (Shiki) is applied when streaming ends, within a budget of 8000 code units or 160 lines.
- **Motion:**
  - Row entrance: opacity plus a 4 px rise over 180 ms, easing `cubic-bezier(0.2,0.8,0.2,1)`.
  - Entrance budget: compact motion at 4 or more rows within 160 ms, none at 9 or more.
  - Height changes follow a critically damped spring (280 ms response).
  - Fold absorb animations, a 2.6 s shimmer on the activity label, and a 1.1 s breathing caret.
  - Scrollbars show only on user intent and linger for 1 s.
  - Under reduced motion, everything snaps.

## Goals

1. A transcript that looks and behaves like the web app's for every row kind and tool view listed above.
2. Steady frame rate while streaming into a 2000-row conversation and while scrolling it (targets in [Acceptance](#acceptance)).
3. Reusable primitives in `nerve-ui`: a scrollbar, layout transitions, presence (enter/exit) and motion. Other panels then get them for free.

## Non-goals

- Paginated or lazy history loading. The web app loads the full branch, so the native client will too, unless the PoC in [Work package 0](#wp0-foundation-and-measurement) shows that first paint is too slow.
- Mermaid diagrams (rendered as a code block with a "Diagram" label), math, and the history/branch tree overlay.
- Daemon, protocol or schema changes. Contract work is limited to exporting existing operations and types to the native client.
- Read aloud: [Native read aloud](native-read-aloud.md).
- The file viewer, and text selection in rendered text (so no "Copy selection" yet): [Native file viewer and text selection](native-file-viewer/README.md).

## Decisions

| Question              | Decision                                                                                                                                                                                                                           |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Virtual list          | gpui's `list` and `ListState`. They already provide variable heights, a height sum-tree, overdraw, tail follow that stops on scroll-up and re-engages at the bottom, `remeasure_items` and scrollbar hooks. No custom virtualizer. |
| Scrollbar             | Our own `Scrollbar` in `nerve-ui`, porting the core of Zed's `ui::Scrollbar` (thumb geometry, track click, thumb drag, keyed state, auto-hide). No `gpui-base` or `gpui-component` dependency.                                     |
| Syntax highlighting   | tree-sitter (`tree-sitter-highlight`) for a fixed language set, within the web's budget                                                                                                                                            |
| Height motion         | Spring-based from the start, built as general layout-transition primitives (`nerve-ui/src/motion/`), not transcript code                                                                                                           |
| Row identity          | Every row has a stable `RowKey`. A streamed draft keeps its key when the stored event replaces it, so its state, measured height and animations carry over.                                                                        |
| Incremental model     | Events and deltas update only the rows they touch and report what changed. The view splices or remeasures exactly those rows.                                                                                                      |
| Per-row state         | A view-side cache keyed by `RowKey` holds parsed Markdown, highlights, expansion, reveal pacers and "entered" flags                                                                                                                |
| Frame budget          | Model updates apply immediately; the view is notified at most once per frame                                                                                                                                                       |
| Markdown streaming    | Port the web's stable-prefix and tail split. Prefix blocks are parsed once; only the tail re-parses.                                                                                                                               |
| Animation containment | Anything that animates continuously (spinners, shimmer, caret) runs in its own small view, so a frame tick doesn't re-render the transcript. Zed does the same (`GeneratingSpinnerElement`).                                       |
| Transcript actions    | Full parity in this milestone: the tool call details dialog, and Fork, Edit message and Rewind in the transcript menu                                                                                                              |
| Read aloud            | A follow-up: [Native read aloud](native-read-aloud.md). The assistant message actions leave room for it.                                                                                                                           |
| Local file links      | Open with the system's default app until the follow-up file viewer ([Native file viewer](native-file-viewer/README.md)) takes them over.                                                                                           |
| Delivery              | All work packages on `feat/desktop-gpui-improvements`, one commit per finished package. PoCs come before uncertain designs.                                                                                                        |

## Design

### Module layout

```text
crates/nerve-app/src/
  transcript/            pure model, no GPUI, unit-tested
    mod.rs               Transcript (events, drafts, tool states), public API
    rows.rs              Row, RowKey, RowKind payloads
    reducer.rs           event/delta → row changes
    fold.rs              tool folds and thinking groups
    activity.rs          activity row state machine (timers as data)
  views/transcript/
    mod.rs               TranscriptView: list, ListState, sync, row cache
    scroll.rs            ScrollController
    rows.rs              dispatch by row kind; row chrome, ids, entrance
    messages.rs          user bubble, assistant text, thinking group
    notices.rs           compaction, run status, task, system, errors
    activity.rs          run-activity row
    fold.rs              tool fold row
    tools/
      mod.rs             registry: tool name → ToolView
      card.rs            ToolCard shell, status glyph, chips, actions slot
      output.rs          OutputBlock (tail lines, ANSI, diff colouring)
      bash.rs read.rs edit.rs write.rs grep.rs find.rs ls.rs web_fetch.rs
      ask_user.rs approval.rs plan.rs subagent.rs quick_script.rs python.rs
      extension.rs generic.rs
  markdown/              parse.rs, stream.rs, render.rs, highlight.rs, table.rs
crates/nerve-ui/src/
  components/scrollbar.rs
  components/code_block.rs     shared by Markdown and tool views
  motion/                      tokens, easing, spring, transition, presence,
                               budget, reveal, shimmer, caret, spinner
```

Each file under `views/transcript/tools/` depends only on `card.rs`, `output.rs`, `markdown/highlight.rs` and the row payload, so tool views can be built in parallel.

### Data flow

```mermaid
flowchart LR
  WS[stream events + live deltas] --> T[Transcript reducer]
  T -->|RowChanges| V[TranscriptView]
  V -->|splice / remeasure_items| LS[ListState]
  V --> C[RowCache: RowKey → RowState]
  LS -->|render visible ix| R[row renderers]
  R --> C
  R --> TV[ToolView registry]
  V --> S[ScrollController]
  S --> LS
  S --> SB[Scrollbar]
```

### Row model

```rust
pub enum RowKey {
    Event { event_id: String, index: u32 },   // stored user/notice/text block
    Block { turn_id: String, index: u32 },    // assistant text/thinking, draft or stored
    Tool(ToolKey),
    Fold { first: ToolKey },
    Queued { input_id: String },
    Activity,
}

pub enum ToolKey {
    Provider(String), // model-origin call: providerCallId (= the toolCall block's `id`)
    Record(String),   // user-origin call: daemon toolCallId; it has no provider id and no draft
}

pub struct Row { pub key: RowKey, pub version: u64, pub kind: RowKind }

pub enum RowKind {
    User { text: String, queued: Option<QueuedState> },
    Text { text: String, streaming: bool, error: Option<String> },
    ThinkingGroup { parts: Vec<String>, streaming: bool, redacted: bool },
    Tool(ToolRow),
    Fold(FoldSummary),
    Compaction(CompactionState),
    RunStatus(RunStatus),          // failed, interrupted, retry, retry_exhausted
    Task(TaskResult),
    System(SystemNotice),          // fork, branch summary, ...
    ToolError(String),
    Activity(ActivityState),
}

pub struct ToolRow {
    pub key: ToolKey, pub record_id: Option<String>, // daemon toolCallId, once known
    pub name: String,
    pub arguments: Map<String, Value>, pub partial_args: Option<String>,
    pub status: ToolStatus,               // Drafting … Cancelled, as today
    pub args_preview: Value, pub result_preview: Value,
    pub overflow: Option<PreviewOverflow>,
    pub live_output: LiveOutput,          // bounded ring of tool_progress chunks by stream
    pub interaction: Option<Interaction>, // approval / ask_user / plan review, from the snapshot
    pub started_at: Option<Timestamp>, pub finished_at: Option<Timestamp>,
}

pub enum RowChange { Splice { range: Range<usize>, count: usize }, Updated(usize) }
```

- **Keys:** assistant text and thinking blocks are keyed by `(turn_id, content index)`. Live deltas always carry a `turnId`. A stored event with a null `turnId` (it never had drafts) falls back to `Event { event_id, index }`. Notices and user messages use the event id.
- **Tool identity:** a call has up to three ids:
  - streamed drafts (`tool_call_arguments`) carry only `providerCallId`, `turnId` and `contentIndex`;
  - `tool_progress`, the snapshot's `tool_calls`, tool state changes and `interaction` use the daemon `toolCallId`;
  - responses carry both.

  The contract makes the split exact: a model-origin call always has `providerCallId`, `assistantEventId` and `contentIndex`, and a user-origin call has none of them. So the key is `ToolKey::Provider` for model calls and `ToolKey::Record` for user calls. Both survive the change from draft to stored. The reducer keeps `record_ids: toolCallId → ToolKey` (today's `Transcript::tool_ids`). It is filled from snapshot `tool_calls`, tool state changes and responses, alongside `index: ToolKey → row index`.

- **Reducer:** `append(event)` and `apply_live(delta)` return `Vec<RowChange>`. Appends and deltas touch the tail; tool responses, state changes and fold changes touch one row each, found through `record_ids` and `index`.
- **`version`:** bumped on every change, so view caches compare a `u64` instead of comparing contents.
- **Thinking groups:** consecutive thinking blocks become one row.
- **Folds:** follow `tool-fold.ts`. `RECENT_TOOL_CALLS = 3` stay expanded. Live absorb pacing is data: `min_dwell 2500 ms`, gaps of 700–2000 ms, burst gap 250 ms with a backlog of 3, end linger 1500 ms. The view drives it with timers.
- **Live output:** kept in a ring of the last 64 KB per stream, keyed by `toolCallId`, as the web does (`core-conversation-store` `toolOutput`). It attaches to the row once `record_ids` knows the call; progress that arrives before the mapping waits in the ring. The stored `result_preview` replaces it when the response arrives, and `clear_live` drops orphaned rings.

### View: caching, frames, entrance

- **ListState LRU:** `TranscriptView` keeps one `ListState` per conversation in an LRU of 12, so switching back keeps measured heights and the scroll position. Overdraw is 2048 px, as in Zed.
- **Applying changes:** `RowChange::Splice` → `ListState::splice`; `RowChange::Updated(ix)` → `remeasure_items(ix..ix + 1)`.
- **Batching:** deltas mark the view dirty, and `cx.on_next_frame` flushes the batch with a single `notify`.
- **Row cache:** `RowCache: HashMap<RowKey, RowState>` holds:
  - the `MarkdownDoc`
  - highlight results
  - expansion
  - the `RevealPacer`
  - chunk ages for the fade
  - the `entered` flag

  Entries are dropped when their row leaves the model, and the whole cache is dropped with the conversation.

- **Element ids:** each row element gets an id derived from `RowKey`, never from the list index, so animation state stays with the row.
- **Entrance:** only rows created live (not history, not rows scrolled into view) play the entrance, through `MotionBudget`. Rows from the initial load are marked `entered`.

### Scrolling

`ScrollController` (`views/transcript/scroll.rs`) owns follow intent on top of the list's own tail following:

- **Stop following:** on user intent only: wheel up, `ArrowUp`/`PageUp`/`Home`, or a scrollbar drag. It calls `pause_following_tail`. Content growth never stops following.
- **Resume:** within 32 px of the end, or through "Jump to latest".
- **"Jump to latest":** shows 120 ms after leaving the end, as a segment of the composer's activity island next to "Agents N" / "Commands N" (the island shows for it alone too), sliding in from the island's edge (the web's `transition:edge`). The controller owns the state; the view publishes it through a `LatestLink` entity, which the workspace hands to the composer for the active tab and which emits `JumpToLatest` back. It animates `scroll_to` within 2400 px; beyond that, it jumps to one viewport above the end and animates the rest. Under reduced motion it jumps.
- **Restore:** `{ListOffset, at_end}` is remembered per conversation (in memory, as the web does). A conversation opens at the end unless it was remembered.
- **Edge fades:** 24 px gradients at the top and bottom while more content lies in that direction (150 ms opacity).
- **Expanding a row** while not at the end pauses following first (Zed does this), so the viewport doesn't jump.
- **Scroll handler:** list scroll handlers run inside the list's borrow, so the controller defers its reads (`cx.defer`).

### Scrollbar (`nerve-ui/src/components/scrollbar.rs`)

- **API:** `trait ScrollableHandle` (`offset`, `max_offset`, `set_offset`, `viewport`, `drag_started`, `drag_ended`), implemented for `ListState` (using its `scrollbar_*` hooks), `ScrollHandle` and `UniformListScrollHandle`. It attaches with `.vertical_scrollbar(&handle)` on a scroll container, or as an absolute `Scrollbar::new(id, handle)` child.
- **Look:**
  - Overlay with no layout cost and an 8 px lane.
  - A 4 px thumb (2 px inset) that is fully rounded and at least 48 px long.
  - Colours come from the existing `scrollbar_thumb` / `scrollbar_thumb_hover` tokens.
- **Behaviour:**
  - Hidden by default.
  - Shows on user wheel or keys, within 16 px of the edge, while hovering the lane, and while dragging.
  - Lingers for 1000 ms, then fades out over 200 ms (shows in 80 ms).
  - Content growth does not show it.
  - A track click pages toward the click; a thumb drag scrolls proportionally.
  - Under reduced motion it shows and hides without fading.
- **Adoption:** the transcript, the conversation list, pickers, popovers, composer completions and text areas.

### Markdown and code

- **`MarkdownDoc`:**
  - API: `new(source, streaming)`, `update(source, streaming) -> bool` and `render(cx)`. It keeps the stable-prefix blocks, the tail blocks and the split offset.
  - Updates: appending re-parses only from the split. The split moves forward when a blank line outside a fence arrives.
  - Changing the source in any way other than appending re-parses everything.
- **Coverage:** GFM headings, paragraphs, nested ordered/unordered/task lists with hanging indents, nested quotes, rules, inline code, strong/emphasis/strikethrough, links and autolinks, hard breaks, images (alt text in a frame), and tables. Tables render as a real grid with a header row and zebra striping, and scroll horizontally when wide.
- **Links:** URLs open in the browser (`cx.open_url`). Local paths and `file://` links (recognised as the web does with `parseLocalFileHref`) open with the system's default app for now. The [file viewer follow-up](native-file-viewer/README.md) routes them to an in-app tab at the linked line.
- **`CodeBlock` (nerve-ui):**
  - A language label, and a Copy button that changes to a check and "Copied" for 1.5 s.
  - Long lines scroll horizontally.
  - Highlighted ranges come from `markdown::highlight`.
- **Highlighting:**
  - tree-sitter with bash, css, diff, html, javascript/jsx, json, markdown, python, rust, typescript/tsx, xml and yaml.
  - Budget: 8000 code units or 160 lines, otherwise plain text.
  - Cached by `(language, hash)` and computed on a background task.
  - The last, still-open block of a streaming doc is not highlighted.
  - Theme: a `syntax` section in `nerve-ui` `theme.rs`, mirroring `ui-kit/src/lib/highlighting/syntax-theme.ts`.
  - Helpers: `highlight(code, lang)` and `language_for_path(path)` are public, so tool views reuse them.
- **Selection:** text selection inside Markdown is part of the [file viewer follow-up](native-file-viewer/README.md). `MarkdownDoc` keeps source offsets on its blocks, so selection can be added later without a rewrite.

### Tool views

- **`ToolCard` shell** (`tools/card.rs`), mirroring `tools/cards/CardShell`, `CardHeader` and `StatusGlyph`:
  - Header: status glyph, a monospace title from the tool's presentation, chips (duration, `+N`/`−N`, counts) and actions.
  - Body: a collapsible, height-animated section.
  - Footer: chips.
- **Status glyph:** a spinner while drafting or running, a question mark while waiting, and check, x or muted x when settled.
- **Executing skeletons:** `list`, `text`, `image` and `links` variants, as `core-specs.ts` defines.
- **`ToolView` trait:**

  ```rust
  pub trait ToolView {
      fn title(&self, row: &ToolRow) -> SharedString;          // header text
      fn chips(&self, row: &ToolRow) -> Vec<Chip>;
      fn body(&self, row: &ToolRow, state: &mut ToolState, window: &mut Window, cx: &mut App) -> Option<AnyElement>;
      fn skeleton(&self) -> Skeleton;
  }
  ```

- **Registry:** resolved by tool name, with `generic` as the fallback.
- **Data sources:** `arguments` or `partial_args` while drafting, `live_output` while running, and `result_preview` with `overflow` once settled. "View details" fetches `toolCall.getDetails` into a dialog.
- **Presentation logic is ported, not re-derived.** `tool_presentation.rs` (beside the registry) ports the web's pure helpers under `tools/views/`, with their test cases:
  - `tool-result-parser.ts`: turns `resultPreview` (free-form JSON) into a per-tool result by decoding `resultPreview.details` with the typed schemas;
  - `tool-presentation.ts` and `tool-presentation-helpers.ts`: titles, chips and summaries;
  - `tool-draft-args-preview.ts` and `tool-argument-reveal.ts`: what to show from partial arguments;
  - `tool-activity-state.ts`: status and glyph state.

  Views call these and never read raw JSON themselves.

| View             | Body (web reference in `tools/tool-call/`)                                                                      |
| ---------------- | --------------------------------------------------------------------------------------------------------------- |
| bash             | Command section (multi-line or over 500 characters); OutputBlock tail of 6 lines, ANSI; "No output." when empty |
| read             | Highlighted file content by extension; images from `/api/assets/{id}`                                           |
| edit             | Per-operation diff (− / + lines, highlighted); `+N` / `−N` chips; dry-run chip                                  |
| write            | Highlighted argument content (tail while streaming)                                                             |
| grep / find / ls | Path groups with `[line │ text]` rows; staggered row entrance                                                   |
| web_fetch        | Markdown when converted, else "No content."                                                                     |
| ask_user         | Questions (Markdown), choices or free text, submit through `interaction.resolve`                                |
| approval         | Approve / Deny (plus rule options as on the web) through `interaction.resolve`                                  |
| plan_present     | Plan Markdown in a sheet; plan-review actions                                                                   |
| subagent         | Entity rows per sub-agent (status, context %); opens the child conversation                                     |
| quick_script     | SDK call rows, planned operations, artifacts, output                                                            |
| python           | stdout/stderr/combined streams, artifacts, timeout flag                                                         |
| extension        | Sections: Markdown or OutputBlock; artifacts                                                                    |
| generic          | Key/value rows for the result; recorded arguments when failed, denied or cancelled                              |

Per-tool result shapes come from `@nervekit/contracts/tools` (`bashResultDetailsSchema` and its siblings, plus `quickScriptResultDetailsSchema` and `extensionToolResultDetailsSchema` from `@nervekit/contracts/extensions`). They are added to the native schema export, so the ported parser decodes typed results instead of reading raw JSON. A preview that fails to decode falls back to the generic view, as on the web.

### Motion primitives (`nerve-ui/src/motion/`)

| Primitive      | Behaviour                                                                                                                                                                                                                                      |
| -------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tokens`       | Durations: standard 180, compact 120, minimal 90 ms. Easings: `ENTER = cubic_bezier(0.2,0.8,0.2,1)`, ease-out, linear.                                                                                                                         |
| `Spring`       | Pure critically damped integrator: response 280, 160 or 120 ms; settles at 99%; steps capped at 24 ms; retargets mid-flight keeping velocity                                                                                                   |
| `AnimatedSize` | Element wrapper that lays its child out at natural height and springs its own clipped height toward it. State is keyed by element id, and frames are requested only while moving. Reports `on_settled`, so list owners call `remeasure_items`. |
| `Presence`     | Enter (opacity and 4 px rise) and exit for keyed children. Exiting children stay rendered until they have faded or collapsed. Includes a crossfade for content swaps (180 ms).                                                                 |
| `MotionBudget` | Entrance ledger: burst window 160 ms, cooldown 240 ms, compact at 4 or more, minimal at 9 or more, stagger 12 ms capped at 60 ms, played set                                                                                                   |
| `RevealPacer`  | Pure port of `streaming-reveal.ts`: minimum 45 characters/s, target lag 0.25 s, done flush 0.15 s, backlog cap 1200 characters, smoothing 180 ms; char-boundary safe                                                                           |
| `ChunkFade`    | Highlight alphas for the 32 youngest streamed chunks (220 ms each)                                                                                                                                                                             |
| `Shimmer`      | 2.6 s sweep on a label, using per-segment colour via `StyledText` highlights (gpui has no background-clip text)                                                                                                                                |
| `Caret`        | 1.1 s breathe: scale 0.8↔1, opacity 0.35↔1                                                                                                                                                                                                     |
| `Spinner`      | Existing API, moved into its own view with `repeat_synced`                                                                                                                                                                                     |

All primitives read `App::reduce_motion()` and snap to the end state when it is set. Durations and easings are named tokens, never literals at call sites.

Growing a row inside gpui's `list` works because the list re-lays-out visible items every frame. `AnimatedSize` therefore needs no list support while the row is visible; after it settles, the owner remeasures the row so the cached height is correct.

## Contract additions

All of these are exports of existing operations and types in `packages/contracts/scripts/export-native-client-schema.ts`, followed by regenerating `nerve-contracts`. Nothing changes on the daemon.

- **Operations:**
  - `toolCall.getDetails` (details dialog)
  - `interaction.resolve` (approvals, ask_user, plan review)
  - `conversation.fork` and `conversation.selectHead` (Fork and Rewind, WP6)
- **Types:** the per-tool result detail schemas from `@nervekit/contracts/tools`.
- **Assets:** images load over HTTP from `/api/assets/{id}`, the endpoint the web uses. The client's HTTP module gains a `get_bytes` call if it doesn't have one.

## Work breakdown

Developers work in the same worktree with disjoint files. Each package ends with fmt, clippy and tests, the perf fixture run, and gpui-qa screenshots beside the web app, then one commit.

```mermaid
flowchart LR
  WP0[WP0 Foundation + measurement] --> WP4[WP4 Tool cards: core views]
  WP0 --> WP5[WP5 Messages, notices, activity]
  WP1[WP1 Scrollbar + scroll control] --> WP7
  WP2[WP2 Motion + layout transitions] --> WP4
  WP2 --> WP5
  WP2 --> WP6[WP6 Folds, interactive tools, menu]
  WP3[WP3 Markdown + highlighting] --> WP4
  WP4 --> WP6
  WP5 --> WP6
  WP6 --> WP7[WP7 Polish, a11y, QA]
```

WP1–WP3 don't depend on the row model and start together with WP0. WP1's transcript part (`scroll.rs`) waits for WP0's module split. The [read aloud](native-read-aloud.md) and [file viewer](native-file-viewer/README.md) follow-ups build on WP1, WP3 and WP5.

### WP0: Foundation and measurement

- **Scope:**
  - The module split above.
  - `RowKey`, `Row` and `RowKind` with all kinds (placeholder renderers for kinds owned by later packages).
  - The incremental reducer with `RowChange`, the row cache, the ListState LRU and per-frame notify.
  - Decoding `tool_progress` into `live_output`.
- **PoCs:**
  1. A perf fixture: `NERVE_GPUI_FIXTURE=<rows>` loads a generated mixed transcript (Markdown, code, tool calls with output) without a daemon, and `NERVE_GPUI_FIXTURE_STREAM=1` simulates a run (text at about 60 characters/s, tool arguments, tool output bursts).
  2. Frame statistics: `NERVE_GPUI_FRAME_STATS=1` logs p50, p95 and max frame time and renders per second every 2 s.
  3. Animation containment: count `TranscriptView` renders per second with one spinner visible, before and after moving the spinner into its own view.
  4. Load time: snapshot fetch, history fetch, reduction and first paint for the largest conversation on slot 4. If first paint takes more than 1 s, propose tail-first loading as a follow-up.
- **Tests:**
  - draft-to-stored key stability, including a stored message with a null `turnId`;
  - a user-origin tool call keyed by its record id;
  - `tool_progress` arriving before and after its `toolCallId` mapping;
  - tool status transitions;
  - deltas touching only the tail;
  - events on other branches ignored;
  - thinking grouping.
- **Done when:**
  - The transcript renders today's content through the new structure.
  - The fixture and statistics work.
  - Baseline numbers are recorded in this proposal.

### WP1: Scrollbar and scroll control

- **Scope:**
  - `nerve-ui` `Scrollbar`, adopted across the app.
  - `ScrollController`: intent, follow, jump to latest, restore and edge fades.
- **Tests:** thumb geometry (sizes, minimum, offset mapping) and the intent rules.
- **Done when:**
  - Wheeling up during streaming stops following, and returning to the end resumes.
  - Jump to latest appears and works.
  - Switching conversations restores the position.
  - The scrollbar stays hidden while content streams.

### WP2: Motion and layout transitions

- **Scope:** everything in [Motion primitives](#motion-primitives-nerve-uisrcmotion), plus a gallery behind `NERVE_GPUI_MOTION_DEMO=1` with a recording per primitive.
- **Tests:**
  - Spring: settles, retargets keeping velocity, caps steps.
  - `RevealPacer` against the web's numbers.
  - `MotionBudget` tiers.
  - The cubic-bezier easing.
- **Done when:**
  - `AnimatedSize` expands and collapses a row inside a `list` smoothly, and the cached height is correct afterwards.
  - The spinner no longer re-renders its parent view each frame.

### WP3: Markdown and highlighting

- **Scope:**
  - The `markdown/` module and the `MarkdownDoc` streaming cache.
  - Full GFM coverage, tables and links.
  - The `CodeBlock` component and the tree-sitter highlighter with the `syntax` theme tokens.
  - A sample behind `NERVE_GPUI_MARKDOWN_SAMPLE=1`.
- **Measure:** per-update cost of appending 10 characters to a 20 KB message (before and after), plus build time and binary size added by the grammars.
- **Done when:**
  - The sample matches the web's rendering of the same text.
  - Streaming updates cost O(tail).

### WP4: Tool cards, core views (depends on WP0, WP2, WP3)

- **Scope:** `card.rs`, `output.rs`, skeletons, `tool_presentation.rs` (the ported parser and presentation helpers, with their tests), and the bash, read, edit, write, grep, find, ls, web_fetch and generic views.
- **Contract work:** export the tool result detail types and `toolCall.getDetails`, plus the details dialog.
- **Parallelism:** after `card.rs` and `output.rs` land, views can be split across two developers.
- **Done when:** each view matches its web counterpart for drafting, running (live output), completed, failed and denied, on fixture rows and on real slot 4 conversations.

### WP5: Messages, notices, activity (depends on WP0, WP2)

- **Scope:**
  - User bubble: delivered and queued skins with a crossfade; queued actions for force push, edit and discard.
  - Assistant message actions: Copy and Quote. The [read aloud follow-up](native-read-aloud.md) adds its action here.
  - Thinking groups.
  - Compaction, run status, task, system and tool-error notices.
  - The activity row: comet spinner, rolling label with shimmer, elapsed timer after 3 s, retry countdown ring and pending chips, using the `run-activity.ts` timings.
  - Streaming text with `RevealPacer`, `ChunkFade` and `Caret`.
- **Done when:** a live run on slot 3 streams with paced reveal, a caret and entrance motion, and every notice kind renders from fixture rows.

### WP6: Folds, interactive tools, transcript menu (depends on WP4, WP5)

- **Scope:**
  - Tool folds: summary, tooltip, live absorb pacing, and the absorb animation built on `Presence` and `AnimatedSize`.
  - The approval, ask_user, plan_present, subagent, quick_script, python and extension views.
  - `interaction.resolve`.
  - The transcript context menu: Copy, Copy content, Quote, Expand/Collapse group, Copy ID, Fork, Edit message and Rewind to here. The last three are disabled while running, as on the web (`rewindLocked`).
  - The operations follow the web (`ConversationCenterHost.svelte`, `composer-session.svelte.ts`, `fork-conversation.svelte.ts`):
    - **Rewind to here:** `conversation.selectHead({ eventId })` with the row's event id, then focus the composer.
    - **Fork:** `conversation.fork({ eventId })`. It returns the new conversation's snapshot, which the client opens. A "Forking conversation…" notification shows meanwhile, and a second fork of the same source is ignored until the first finishes.
    - **Edit message:** the composer enters an edit mode holding the entry and its text. Sending calls `conversation.selectHead({ eventId })` with the edited event's `previousEventId` (null for the first message), then `input.submit`, which is already exported. Cancelling leaves edit mode and touches nothing. The normal prompt draft is kept aside and comes back afterwards.
- **Done when:**
  - The askuser conversation on slot 3 can be answered from the GPUI client.
  - Folds absorb at the web's pace during a run.
  - Fork, Rewind and Edit produce the same branches as the web on a slot copy (`pnpm storage:copy`).

### WP7: Polish, accessibility, QA (depends on all)

- **Scope:**
  - Accessibility roles and labels for rows, cards and actions.
  - Keyboard navigation and focus.
  - A full side-by-side QA pass on slot 4 at 1320×860 and at 720 px width.
  - Perf acceptance runs.
  - Update `packages/desktop-gpui/docs/design-system.md` with the new primitives.

## Acceptance

Measured with the WP0 fixture on a release build of `nerve-gpui`, on the development machine.

| Scenario                                                      | Target                                                     |
| ------------------------------------------------------------- | ---------------------------------------------------------- |
| Streaming at about 60 characters/s into a 2000-row transcript | p95 frame ≤ 16.7 ms, no frame over 50 ms                   |
| Scrolling a 2000-row transcript (wheel and scrollbar drag)    | p95 frame ≤ 16.7 ms                                        |
| Idle with one running spinner                                 | transcript view renders ≤ 1 per second                     |
| Appending to a 20 KB Markdown message                         | per-update parse proportional to the tail, not the message |
| Opening the largest slot 4 conversation                       | first paint recorded; over 1 s opens a follow-up           |
| Reduced motion                                                | no animation frames requested by the transcript            |

Every row kind and tool view has a gpui-qa screenshot next to the web app's, saved under `.nerve/tmp/transcript/`.

### Baseline (WP0)

Release build, 1320×860, software rendering in a private Xvfb (draw times are CPU-side layout and paint, without GPU submit). Fixture: `NERVE_GPUI_FIXTURE=2000 NERVE_GPUI_FIXTURE_STREAM=1 NERVE_GPUI_FRAME_STATS=1`, 2002 rows built from 1716 events in 17 ms. Filmstrip of streaming: `.nerve/tmp/transcript/wp0/stream.frames.png`.

| Metric (2 s windows, ~30 s)    | Value                                                       |
| ------------------------------ | ----------------------------------------------------------- |
| Draw time p50                  | 0.8–1.4 ms                                                  |
| Draw time p95                  | 1.1–3.8 ms (one window 6.3 ms)                              |
| Draw time max                  | ≤ 13 ms steady; 39–61 ms in the first window only           |
| Draws = TranscriptView renders | 7–40 per s while streaming (every draw re-renders the view) |
| Rows built per s               | 70–370 (about 14 visible rows per render)                   |

The first-window outlier is startup: first layout of the list and font/glyph warm-up, not streaming. Later windows stay under 13 ms.

Load time (`load-timing:` line), slot 4, on real data:

| Conversation (head path)                           | Snapshot      | History fetch | Reduction | First paint | Total  |
| -------------------------------------------------- | ------------- | ------------- | --------- | ----------- | ------ |
| "Which one is more calm…" (1388 events, 1041 rows) | 6 ms          | 116 ms        | 3.5 ms    | 43 ms       | 169 ms |
| "Review their output yourself" (476 events)        | 24 ms         | 35 ms         | 0.9 ms    | 42 ms       | 102 ms |
| "embedded MPV player…" (314 events)                | 451 ms (cold) | 175 ms        | 1.6 ms    | 77 ms       | 705 ms |

First paint stays far below 1 s, so no tail-first loading follow-up is needed; the cold-connection snapshot dominates the slowest case.

### Results (WP7)

Release build (`cargo build --release -p nerve-app`), 1320×860, software rendering in a private Xvfb, driven by gpui-qa; draw times are CPU-side layout and paint as in the baseline. Frame stats now also log the first draw and the animation frames the transcript requested per second. Raw logs: `.nerve/tmp/transcript/wp7-perf/`.

| Scenario                                                                                                                 | Target                                           | Measured                                                                                                                                                                                                                              | Result                    |
| ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| Streaming ~60 chars/s into 2000 rows (`NERVE_GPUI_FIXTURE=2000 …_STREAM=1`, 156 s, 78 windows)                           | p95 ≤ 16.7 ms, no frame over 50 ms               | Worst window p95 1.13 ms; max 5.7 ms after the first draw; first draw 42.9 ms (startup)                                                                                                                                               | Pass                      |
| Same with every tool kind, steady folds and streaming (`…_TOOLS=1 …_FOLDS=steady`, 75 s)                                 | same                                             | Worst window p95 2.26 ms; max 11.2 ms after the first draw                                                                                                                                                                            | Pass                      |
| Wheel scrolling 2000 rows (±400 steps at 16 ms)                                                                          | p95 ≤ 16.7 ms                                    | p95 1.3–1.8 ms, max 1.8 ms                                                                                                                                                                                                            | Pass                      |
| Scrollbar thumb drag, top to bottom and back                                                                             | p95 ≤ 16.7 ms                                    | p95 1.1–3.5 ms, max 3.7 ms (about 25 frames; xdotool paces the drag)                                                                                                                                                                  | Pass                      |
| Idle with running spinners (`NERVE_GPUI_FIXTURE=30 …_TOOLS=1`, 7 spinners)                                               | ≤ 1 transcript render/s                          | 0 renders/s, 0 draws/s; the spinners still turn (screenshot diff) because they animate in the scene, not in the view                                                                                                                  | Pass                      |
| Appending to a 20 KB Markdown message                                                                                    | parse proportional to the tail                   | Test `markdown::tests::appending_parses_only_the_tail`: a 20.7 KB message re-parses 4, then 14 bytes per append, and one paragraph at a block boundary                                                                                | Pass                      |
| Opening the largest slot 4 conversations                                                                                 | first paint recorded; over 1 s opens a follow-up | Largest by size (9.7 MB, 314-event head path): first paint 35.8 ms, total 74.6 ms. Most rows ("Which one is more calm…", 1388 events, 1041 rows): first paint 48.1 ms, total 244 ms. Two more large ones: 65 ms and 54 ms first paint | Pass; no follow-up needed |
| Reduced motion (`NERVE_GPUI_REDUCE_MOTION=1`, dev override of `cx.set_reduce_motion`; 2000 rows, tools, streaming, 74 s) | no animation frames requested                    | 0.0 animation frames/s in every window. The view still renders 20/s from streamed data                                                                                                                                                | Pass                      |

The unexplained 40 ms frame of the WP0 baseline is the very first draw (first layout of the list, glyph and font warm-up: 32–43 ms in every run, with or without streaming or tool bursts). Tool-output bursts never exceed 6 ms. Nothing needed fixing.

While streaming, the transcript renders 20–31 times per second; that is the data rate (each text chunk and the pacing frames), not an idle cost, and a draw takes under 1 ms.

## Risks

- **Height animation inside the virtual list.** Cached heights can go stale if `AnimatedSize` settles while its row is off-screen. Mitigation: remeasure on settle and on scroll-in, and pause following before expanding while away from the end. WP2 proves this in a `list` before WP4 and WP6 depend on it.
- **tree-sitter build cost.** About 12 grammar crates add compile time and binary size. WP3 reports both; if they are unacceptable, the language set shrinks before the highlighter changes.
- **Shimmer technique.** Per-segment highlight colours may look stepped. A WP2 prototype picks the technique; a pulsing opacity is the fallback.
- **The one-frame notify** may delay input echo if it is applied to user actions. Only live deltas are batched.
- **Typed tool results** depend on the exported schemas staying in step with the web. Generation from the same Zod schemas keeps them aligned.

## Open questions

- **Branching actions** (Edit, Rewind) move the conversation head while the transcript is open. The reducer must rebuild rows for the new head without losing the per-conversation height cache. A Splice from the branch point handles this.

## Resolved questions

- **Details dialog, Fork, Edit message and Rewind:** in this milestone (WP4, WP6).
- **Read aloud, the file viewer and text selection:** moved to follow-up proposals ([Native read aloud](native-read-aloud.md), [Native file viewer and text selection](native-file-viewer/README.md)). They need audio and selection groundwork of their own, and transcript parity doesn't depend on them.
