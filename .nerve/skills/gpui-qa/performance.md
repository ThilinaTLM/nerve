# GPUI performance

Use this to find out why the native client feels slow (laggy typing, stutter while agents stream, jank when scrolling) and to show that a fix helped, with numbers instead of guesses. Driver commands assume `D="python3 .nerve/skills/gpui-qa/scripts/uidriver.py"` from the repository root.

GPUI draws a frame only when a view calls `cx.notify()`, input arrives or an animation asks for one, so frames per second is not the measure. Look at three things:

- **Draw time.** A frame should fit one display refresh: 16.7 ms at 60 Hz, 8.3 ms at 120 Hz.
- **Draws while nothing visible changes.** These are wasted work. An idle window draws nothing.
- **Which views re-render per draw.** Each draw re-renders `Workspace`, `Composer` and every other uncached view; a cached region (panels, status bar, title bar, tab strip, transcript, composer parts) renders only when notified. A region that renders on every draw while its content is unchanged is fan-out to remove. The design is in `packages/desktop-gpui/README.md`, "State and rendering".

## Build and start

The trace exists only in the perf build. Rebuild it after any Rust change, and never judge speed from a debug build, which renders several times slower:

```sh
cd packages/desktop-gpui && cargo build --profile profiling -p nerve-desktop --features perf
$D start --slot N --perf --no-a11y   # uses target/profiling/nerve-gpui; prints the trace file
```

Measure with `--no-a11y`. The app caches views only while accessibility is off, as it is for most users, so a session with the accessibility tree shows far more renders per draw. Without the tree, act on `X,Y` targets and check with `shot`; take the coordinates from a normal session first.

`--perf` sets `NERVE_GPUI_PERF=<file>`, and the app appends JSON lines to it every 250 ms. The file stays in `packages/desktop-gpui/target/ui-driver/perf/` after `stop`. The record format is documented in `crates/nerve-ui/src/perf.rs`.

## Commands

| Goal                                 | Command                                                                           |
| ------------------------------------ | --------------------------------------------------------------------------------- |
| Measure one interaction              | `perf mark`, then the actions, then `perf report [--top N] [--json]`              |
| Check that an idle window stays idle | `perf idle [SECONDS]` (default 3): parks the pointer; exit 1 if anything drew     |
| Find the slow stretch of a long run  | `perf report --timeline 5` (one line per 5 s since the mark)                      |
| Read a trace file, no session needed | `perf report --file F [--last S \| --from S --to S] [--timeline S]`               |
| See which functions take CPU time    | `perf cpu [SECONDS] [--top N] [--all-threads]`: samples the app with Linux `perf` |

`perf cpu` samples for SECONDS (default 10) while you act, so start it as a background command and send the actions while it runs. It prints the CPU share of each thread (`main` is where GPUI renders and the app's logic runs), then the functions with the most self time on the main thread. App code is shown bare, library code as `[library] function`, and library code without symbols as one `(no symbols)` row per library. Expect some noise that is not the app's own cost:

- **A busy second thread full of `zbus`, `zvariant` and `accesskit`.** That is the accessibility bridge answering the driver's tree queries; the user's app does little of it.
- **GPU driver libraries** (`libnvidia-*`, `libvulkan_*`) on the main thread. Those are frame submission, scaled by the number of draws.
- **`clock_gettime`.** Part of it is the perf build timing every view.

## Reading a report

An illustration (your numbers and names will differ):

```
6.02 s  draws 182 (30.2/s)  late 4  inv/draw 2.1  main busy 41%
draw ms  p50 1.90  p95 7.20  max 14.80  (layout 62% prepaint 25% paint 13%)
renders/draw  Workspace 1.00  StatusBar 1.00  ConversationsPanel 1.00  TranscriptView 1.00
counters/s  client.stream 30.1  workspace.sync_thread_views 30.1  transcript.row_built 4.2
slow views (ms)  TranscriptView request_layout 140x sum 294 max 6.0
slow work (ms)  task nerve-app/src/hub.rs:540 31x sum 120 max 9.0
```

- **Line 1.** `late` counts draws longer than the display refresh. `inv/draw` is how many `notify()` calls one draw absorbed. `main busy` is the share of wall time the main thread spent drawing or polling tasks. Near 100% it cannot answer input in time.
- **`draw ms`.** The phase split shows where draw time goes. Layout covers `render()` and taffy layout, prepaint is mostly text shaping and list measurement, paint is building the scene.
- **`renders/draw`.** Renders per view type divided by draws. 1.00 means the view re-rendered on every frame. In the example, the status bar and a panel re-render for each streamed batch even though only the transcript changed, which is a defect.
- **`counters/s`.** These are named events, there to tie draws to their cause. Existing names: `client.stream`, `client.notice.<type>` and `client.connection` are daemon events reaching the `Hub`; `workspace.sync_thread_views` counts the workspace reacting to a change of the open tabs; `transcript.row_built` and `transcript.animation_frame` come from the transcript.
- **`slow views`.** A view phase whose own work took at least 0.5 ms. **`slow work`**: task polls, actions and inputs of at least 1 ms, named by source location.

Xvfb renders in software and has no GPU submit, so draw times here are CPU-side and higher than on a desktop. Compare before and after a change in the same setup, not against absolute targets. Render counts and draw counts do not depend on the machine.

## From symptom to cause

| The report shows                                         | Likely cause                                                                                           | Next step                                                                                      |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| `perf idle` fails                                        | A timer, animation or daemon notice keeps notifying                                                    | The counters and the renders in its output name the source; find who calls `cx.notify()` there |
| Views unrelated to the change at about 1.00 renders/draw | A view observes a model it does not show, a model notifies without a change, or the view is not cached | Apply the rules in `packages/desktop-gpui/AGENTS.md`                                           |
| High p95 with one large `slow views` entry               | That view's `render()` or layout is expensive                                                          | `perf cpu` during the same interaction, then cut work in that view                             |
| `slow work` task with large sum                          | Main-thread work in a spawned task or observer, outside drawing                                        | Open the location; move parsing or diffing to `cx.background_spawn`                            |
| `main busy` high while draws are fast                    | Many small tasks or polls                                                                              | `perf cpu`; look at `small polls` in `--json`                                                  |

## Standard loads

Two loads make runs comparable across changes. Each creates a conversation on a dev slot and runs it on that slot's default model, so ask the user first unless they already allowed model runs:

```sh
pnpm --dir packages/protocol exec tsx "$PWD/.nerve/skills/gpui-qa/load/start.mts" sub-agents --slot N --project DIR
```

- **`sub-agents`**: three parallel sub-agents and two background commands, for about 3 minutes. It writes `DIR/perf-load`, which must not exist yet, so use a scratch project that is open on the slot.
- **`long-answer`**: one streamed answer of about 4000 words with code blocks and tables. It writes nothing.

Open the new conversation (the first in the list), move the pointer away, then `perf mark`. For `sub-agents`, report after 2 minutes; for `long-answer`, mark after about 25 s and report 20 s later.

Measured 2026-12-22 (Xvfb, 1280×800, `--no-a11y`, Hy4 Flash). Model output differs per run, so compare the figures per draw:

| Load          | Draw p50 | p95     | Max     | Late | Main busy |
| ------------- | -------- | ------- | ------- | ---- | --------- |
| `sub-agents`  | 1.26 ms  | 1.74 ms | 7.00 ms | 0    | 3%        |
| `long-answer` | 1.58 ms  | 1.96 ms | 2.60 ms | 0    | 5%        |

In both, `Workspace`, `Composer`, `TranscriptView` and `ActivityRow` render on every draw, and everything else in at most 1 draw in 20. The cost of a streaming answer grows with its length: near the end of a very long one, p50 was 5.3 ms and p95 6.6 ms.

## Measuring a user's session

Load that only shows with real data (many conversations, sub-agents, background commands) is easier to record on the user's machine than to reproduce. Ask the user to run the perf build with a trace, use the app until it lags, and note roughly when. On a dev slot, `pnpm gpui:dev --slot N --perf` builds and runs it and prints the trace path and the summary command. Against their real daemon:

```sh
cd packages/desktop-gpui && cargo build --profile profiling -p nerve-desktop --features perf
NERVE_GPUI_PERF=/tmp/nerve-perf.jsonl target/profiling/nerve-gpui --attach
```

Then run `perf report --file /tmp/nerve-perf.jsonl --timeline 5` to find the slow stretch, and `perf report --file … --from A --to B` to summarize it. Times count from the app's start. Read the file yourself only through these commands: it grows by thousands of lines a minute.

## Instrumentation in code

- Every `impl Render` starts with `nerve_ui::perf_rendered!();` (`crate::perf_rendered!();` inside `nerve-ui`). Add it to new views, or their renders go uncounted.
- `nerve_ui::perf_count!("area.event")` counts an event that might cause draws. Add one when a report cannot tell you why something renders.
- Both macros expand to nothing without the `perf` feature, so shipped builds carry no cost.
- A conversation load is recorded as one `load` line (`dev/load_timing.rs`): snapshot and history fetch, reduction and first paint.

## Done

- Report the same scenario before and after the change, using the lines that changed (draws, renders/draw, p95, late), plus the build and the window size.
- Say which figures come from Xvfb and which come from a user's trace.
