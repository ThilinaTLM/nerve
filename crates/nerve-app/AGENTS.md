Rust client on `gpui`. Cost must follow what changed on screen, so state is split into small models and each screen region is a cached view. How it fits together: [State and rendering](README.md#state-and-rendering).

**State** (`crates/nerve-app/src`)

- `Hub` (`hub.rs`) routes daemon events and has the commands views call. It holds model handles and never calls `cx.notify()`. State that a view shows goes in a model (`Entity<T>`).
- Give things that change at different rates, or that different views show, separate models. Example: `TranscriptModel` changes many times a second while streaming, `Conversation` (status, queue, sub-agents) rarely; only the transcript observes the former.
- Notify only after a real change, once per method. `model::assign` compares, assigns and returns whether the value changed.
- Emit an event for something that happens once (`HubEvent::DraftSent`). If a view needs to show it later, it is state in a model.

**Views**

- Observe every model `render` reads, and only those. A cached view that reads a model it does not observe shows stale data; one that observes too much re-renders for nothing.
- Embed a screen region with `nerve_ui::components::cached_view`, or `FitHeight` when its height comes from its content. Calling `.cached(..)` directly loses its accessibility nodes. Use `Region` to cache a part of a view that has no state of its own.
- Never put a cached view inside another: notifying the inner one also re-renders the outer one, and everything in it. The transcript is one region, so its rows are not cached.
- The root element of a cached view needs `size_full` (or `w_full` in `FitHeight`), because it is not stretched and otherwise shrinks to its content.
- `Workspace`, `Composer` and other containers of cached views render on every draw. Keep them to layout.
- `render` builds elements from ready data. Parse, measure, sort and filter when the data changes, and keep the result with its key.
- Labels of actions (buttons, menu entries) never end with an ellipsis, also when a dialog follows: "Add server". Only text about something in progress does: "Loading…".
- A global that changes appearance calls `cx.refresh_windows()` when it changes, because cached views do not observe globals.

**Designing**

- Wireframes and layout options are mocks in `crates/nerve-lab/mocks/` (gitignored), not HTML or product code. Use the `gpui-mock` skill. Mocks import the app's components through `crates/nerve-app/src/lab.rs`.

**Browser build**

- `nerve-client`, `nerve-ui`, `nerve-app`, `nerve-web` and the crates they use must also build for `wasm32-unknown-unknown`. Take clocks from `web_time`, not `std::time` (std's compile there but panic). After changing Rust code, run `cargo xtask check web`.
- Threads, files, processes, sockets and C libraries go in a module of their own, with a stand-in of the same API in `crates/nerve-app/src/unavailable/` and its dependency behind `cfg(not(target_family = "wasm"))`.
- Views contain no `cfg`. A view that offers something a browser lacks asks `capabilities()` and leaves the control out.

**Checking**

- Unit tests: `cargo test -p nerve-app -p nerve-ui` at the repository root.
- A new region or model gets a render-count test for an event it must ignore (`crates/nerve-app/src/shell/tests/render_counts.rs`). Start every `impl Render` with `nerve_ui::perf_rendered!();`, or it is not counted.
- Look at a changed region with the `nerve-qa` skill in a `--no-a11y` session. Caching is off while accessibility is on, so a normal session hides stale content and wrong sizes.
- Measure speed with `.nerve/skills/nerve-qa/performance.md`, on the `profiling` build.
