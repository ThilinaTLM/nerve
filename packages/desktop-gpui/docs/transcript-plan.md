# Transcript milestone plan

Goal: the GPUI transcript matches the Svelte transcript (`packages/workbench-app/src/lib/presentation/transcript/`, `…/tools/`, ui-kit `renderers/markdown`, `scheduling/`): virtual scrolling with follow, jump-to-latest and restore; overlay scrollbars; every item and tool-call view; streaming with paced reveal; motion. Research notes: Svelte inventory and Zed/gpui study (summaries below, file references inline).

## Decisions

- Scrollbar: our own in nerve-ui, porting the core of Zed's `ui::Scrollbar`. No gpui-base dependency.
- Highlighting: tree-sitter for a fixed language set (the web's Shiki set: bash, css, diff, html, javascript, json, markdown, python, rust, typescript/tsx, xml, yaml), within the web's budget.
- Height motion: spring from the start, built as reusable layout-transition primitives in `nerve-ui/src/motion/` (height/size transitions, presence enter/exit), not transcript-specific code.
- Scope: all phases on `feat/desktop-gpui-improvements`, one commit per finished work package. Proofs of concept (FPS under load, load times) where a design is uncertain.
- Work that doesn't depend on the row model (scrollbar, motion, Markdown) starts alongside phase 0.

## Where we are

- `views/thread_view.rs` (238 lines): gpui `list` + `FollowMode::Tail`, five item kinds, one-line tool rows, no scrollbar.
- `transcript.rs`: `items()` rebuilds every row from all events on every delta; `ThreadView::sync` diffs whole vectors.
- `markdown.rs`: pulldown-cmark parsed on every render of every visible row; code blocks unhighlighted; tables flattened.
- No scrollbar exists anywhere in the app.

## What gpui gives us (0.3.0) and what we build

| Need                                      | gpui 0.3.0                                                                                                            | We build                                                                             |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| Variable-height virtual list              | `list` + `ListState` (sum-tree height cache, overdraw, `splice`, `remeasure_items`, `FollowMode::Tail`, `ListOffset`) | stable row keys, minimal splices                                                     |
| Follow tail, stop on scroll-up, re-engage | built in (`layout_items`, `scroll`)                                                                                   | jump-to-latest button, per-conversation restore                                      |
| Scrollbar                                 | only hooks on `ListState` (`scrollbar_drag_started`, `set_offset_from_scrollbar`, `max_offset_for_scrollbar`, …)      | overlay auto-hide `Scrollbar` in nerve-ui (port of Zed `ui::Scrollbar` core, ~400 l) |
| Animation                                 | `with_animation`, easings, `repeat_synced`, `with_steps`, `App::reduce_motion`                                        | motion tokens, entrance ledger, shimmer, caret, reveal pacer, height spring          |
| Caching                                   | `Entity::cached` (needs definite size, unused by Zed), two-frame line-layout cache                                    | per-row state cache keyed by row key (parsed markdown, highlights, expansion)        |
| Highlighting                              | none                                                                                                                  | syntect (or tree-sitter) behind the Svelte budget: 8000 code units / 160 lines       |

Gotchas found: animation state is keyed by element id (row ids must come from stable keys, not list indexes); `request_animation_frame` notifies the enclosing view, so a spinner in a row may re-render all visible rows each frame (Zed wraps spinners in their own view; verify in phase 0); list scroll handlers run inside the list borrow (defer before reading `ListState`); a width change drops all cached heights.

## Architecture

```mermaid
flowchart LR
  subgraph Model["transcript/ (pure, tested)"]
    E[events + live deltas] --> R[Reducer: rows with stable RowKey + version]
    R --> F[Folder: tool folds, thinking groups, activity row]
  end
  F -->|RowsChanged first_dirty..| TV[TranscriptView]
  subgraph View["views/transcript/"]
    TV --> L[gpui list + ListState per conversation]
    TV --> SC[ScrollController: follow intent, jump, restore]
    TV --> RC[RowCache: RowKey → RowState]
    L --> RR[row renderers: message, thinking, notices, activity]
    L --> TC[ToolCard + ToolView registry]
    RC --> MD[Markdown: stable-prefix blocks + tail, highlight cache]
  end
  subgraph UI["nerve-ui"]
    SB[Scrollbar]
    MO[motion: tokens, FadeIn, Shimmer, Caret, HeightSpring, RevealPacer]
    CB[CodeBlock / OutputBlock]
  end
  TV --> SB
  RR --> MO
  TC --> CB
```

1. **Rows with stable keys.** `RowKey` = event id + content index, tool call id, draft key (turn, content index), or a synthetic key (activity, fold id). The reducer updates incrementally: appending an event or applying a delta touches only the affected rows and reports `first_dirty`; `ThreadView` splices from there, or calls `remeasure_items` for an in-place change. Drafts keep their key when the stored message replaces them (tool call id / turn+index), so rows don't flash or lose state.
2. **Row state cache.** `HashMap<RowKey, RowState>` holds what is expensive or user-owned: parsed markdown blocks, highlighted code, expansion, reveal pacer, entrance played. Bounded per conversation; dropped with the conversation.
3. **ListState per conversation** in a small LRU (12, as the web's height cache), so returning to a conversation keeps measured heights and scroll position without remeasuring.
4. **Live delta coalescing.** Deltas update the model immediately but the view notifies at most once per frame (`on_next_frame`), as the web's `LiveDeltaBuffer`.
5. **Markdown streaming** (web parity): split the source into a stable prefix (blank line outside fences) and a tail. Prefix blocks are parsed once and cached; only the tail reparses. Finished messages parse once. Code blocks highlight lazily, after streaming ends, within the budget.
6. **Tool views:** a `ToolCard` shell (header with status glyph, mono title, chips, actions, body) plus a `ToolView` per tool resolved by name: bash, read, edit/diff, write, grep, find, ls, web_fetch, ask_user, subagent, plan_present, quick_script, python, extension, generic. Bodies come from `user_projection.result_preview` / `args_preview`, partial args while drafting, and `LiveDelta::ToolProgress` for live output.

## Motion (tokens from ui-kit `theme.css`, `animation.css`)

| Motion                       | Spec                                                                                                                          | Phase |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ----- |
| Row entrance (live only)     | opacity 0→1 + translateY 4px→0, 180 ms `cubic-bezier(0.2,0.8,0.2,1)`; budget: compact 120 ms at ≥4 rows in 160 ms, none at ≥9 | 1     |
| Streaming reveal             | pacer: min 45 cps, target lag 0.25 s, done flush 0.15 s, backlog cap 1200 chars                                               | 1     |
| Chunk fade                   | new text 220 ms opacity                                                                                                       | 2     |
| Caret                        | breathe 1.1 s scale 0.8↔1, opacity 0.35↔1                                                                                     | 1     |
| Shimmer (activity label)     | 2.6 s sweep                                                                                                                   | 1     |
| Spinners                     | 0.9 s, `repeat_synced`, own view                                                                                              | 1     |
| Expand/collapse, fold absorb | critically damped height spring, 280 ms response, clipped wrapper, remeasure on settle                                        | 2     |
| Scrollbar                    | show 80 ms, linger 1000 ms, fade 200 ms; shows on wheel/keys/edge hover (16 px), not on streamed growth                       | 1     |
| Jump-to-latest               | appears 120 ms after leaving the end; smooth scroll ≤ 2400 px, else jump                                                      | 1     |
| Reduced motion               | `App::reduce_motion()` snaps everything                                                                                       | 1     |

## Phases and owners

Shared files are split first so parallel developers own disjoint files.

**Phase 0: foundation (one developer, sequential, blocks the rest).**

- Split `thread_view.rs` into `views/transcript/{mod.rs, scroll.rs, rows.rs, messages.rs, notices.rs, activity.rs, tools/{mod.rs, card.rs, …}}` and `transcript.rs` into `transcript/{mod.rs, reducer.rs, rows.rs, fold.rs}`.
- `RowKey`, incremental reducer with `first_dirty`, the full `Row` enum (with placeholder renderers), RowCache, ListState LRU, per-frame notify.
- A perf fixture: a generated 2000-row conversation and a streaming simulator (`NERVE_GPUI_FIXTURE`), plus a frame-time log, so every later phase can measure.
- Spike: confirm whether a row animation re-renders the whole view; pick the spinner/animation containment pattern.

**Phase 1: parallel.**

| Dev | Scope                                                                                                                                                       | Files                                                            |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| A   | `Scrollbar` primitive (ListState, ScrollHandle, UniformListScrollHandle), adopt it app-wide; ScrollController (intent, jump-to-latest, restore, edge fades) | `nerve-ui/components/scrollbar.rs`, `views/transcript/scroll.rs` |
| B   | Markdown: stable-prefix streaming cache, real tables, links (files open in app, URLs in browser), code blocks with copy + highlighting + budget             | `markdown/`, `nerve-ui/components/code_block.rs`                 |
| C   | Motion: tokens, entrance ledger + budget, Caret, Shimmer, contained Spinner, RevealPacer (pure, tested)                                                     | `nerve-ui/motion/`                                               |
| D   | ToolCard shell + status glyph + OutputBlock (tail 6 lines, ANSI, diff colouring); views: bash, read, write, edit/diff, grep, find, ls, web_fetch, generic   | `views/transcript/tools/`                                        |

**Phase 2: parallel.**

| Dev | Scope                                                                                                                                                                                                                           |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| E   | Interactive tools: approvals, ask_user, plan_present, subagent rows, quick_script, python, extension sections                                                                                                                   |
| F   | Messages and notices: user bubble (queued skins/actions), message actions (copy, quote), thinking groups, compaction / run status / task / system / tool-error notices, activity row (comet, rolling label, timers, retry ring) |
| G   | Folding (`RECENT_TOOL_CALLS=3`, live absorb pacing) + HeightSpring for expand/collapse and folds                                                                                                                                |

**Phase 3:** transcript context menu (copy, quote, edit, fork, rewind, copy ID), selection toolbar, details dialog, Mermaid (likely a placeholder), accessibility pass, full QA against slot 4.

Each phase ends with fmt/clippy/tests, a perf run on the fixture (target: steady 60 fps while streaming into a 2000-row conversation; no full re-parse per frame), and gpui-qa screenshots beside the web app.
