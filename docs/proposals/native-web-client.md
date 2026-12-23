# GPUI client in the browser

**Status:** In progress (milestones 1 and 2 done, 3 being measured) · **Labels:** feature, web, architecture, native, nerve-gpui

> Runs the GPUI client (`packages/nerve-gpui`) in a browser through WebAssembly, from the same views as the desktop app. The desktop app stays the primary target. The Svelte app stays until the GPUI web app can replace it. The daemon gains a static route; its protocol and database do not change.

## Problem

Nerve has two UIs: the GPUI desktop client and the Svelte app. Each feature is built twice. The GPUI client cannot replace the Svelte app because it only runs on the desktop: `nerve-app` is a binary that assumes sockets, threads, processes and a local Nerve home.

## Decisions so far

- The desktop app is the primary focus. Web work must not make it slower or remove features.
- Download size does not decide whether the web app is built.
- The Svelte app stays for now and may be removed once the GPUI web app is ready.
- Mobile comes after the web app.
- The code lives in `packages/nerve-gpui`, which builds the clients for Linux, macOS and Windows and `nerve-web-serve`.

## Current state

An experiment outside the repository built `nerve-ui` with the tree preview (`nerve-app/src/dev/tree_preview.rs`) for `wasm32-unknown-unknown` and ran it in headless Chrome.

**Works**

- GPUI 0.3 has a web platform (`gpui_platform_web`). Its single-threaded mode builds on our pinned stable Rust with `gpui_platform`'s default features off.
- Layout, bundled fonts, icons, theme, clicks, keyboard navigation and delayed loading. Chrome had no usable WebGPU adapter, so GPUI fell back to WebGL2.
- Size: 19.6 MB, 5.9 MB gzipped, for `nerve-ui` and the preview, in a plain release build.

**WebGPU, tested later:** on Linux with an NVIDIA GPU, Chrome 159 can lose the WebGPU device at the first frame, even on a small page without GPUI, and the canvas stays black. The page therefore uses WebGL2 on Linux, and elsewhere reloads into WebGL2 when WebGPU is lost. `?renderer=webgpu|webgl` overrides the choice.

**Not tested:** Firefox, Safari, touch, IME, clipboard, long sessions, frame times.

**Blocks the full app**

| Where                                                   | Problem                                                                                                                                                                 |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `nerve-ui`, `nerve-app`                                 | `std::time::Instant::now()` and `SystemTime::now()` compile but panic in the browser. GPUI's own `Instant` is `web_time` there, so mixing the two is also a type error. |
| `nerve-client/connection.rs`                            | A thread per channel, a Tokio runtime, `tokio-tungstenite`. Tokio's `net` feature does not build for this target.                                                       |
| `nerve-client/http.rs`                                  | Blocking `ureq` calls, made from background tasks in about 40 places in `nerve-app`.                                                                                    |
| `nerve-client/discovery.rs`                             | The address and token come from files in the Nerve home.                                                                                                                |
| `nerve-client/{daemon,supervisor}.rs`                   | Start and watch a daemon process. Desktop only by nature.                                                                                                               |
| `code_syntax.rs`                                        | The tree-sitter grammars are C and need a libc for wasm (`stdlib.h` not found). Parsing also starts threads.                                                            |
| `media/`, `voice.rs`, `attention/sounds.rs`             | ffmpeg processes, `cpal`/`rodio`, threads, a loopback relay.                                                                                                            |
| `pdf/hayro_engine.rs`                                   | Worker threads.                                                                                                                                                         |
| `local_storage.rs`, `files/local.rs`, `files/import.rs` | The local file system.                                                                                                                                                  |

**Already helps**

- `files/local.rs` is the one place for actions on the client's own machine, and `daemon_is_local()` turns them off. `NERVE_GPUI_FORCE_REMOTE=1` exercises that on the desktop. A browser is the same case.
- `Client`'s public API uses `futures` channels, not Tokio types.
- `SettingsApi` and `ResourceLoader` are already traits.

## Goals

1. One set of models and views for desktop and web.
2. The desktop app behaves the same after every step.
3. A first web version that signs in, lists conversations, shows and streams a transcript, and sends a message.
4. Differences between platforms live in a few modules, not in the views.

## Non-goals

- Mobile layouts and native mobile apps.
- Removing the Svelte app. That is a later decision; see [Replacing the Svelte app](#replacing-the-svelte-app).
- Web Push, installing as a PWA, or offline use of the GPUI web app.
- Web workers in the first version.

## Design

### Crates

```text
nerve-contracts, nerve-codegen   unchanged
nerve-ui                         unchanged role; builds for both targets
nerve-client                     protocol and API; native and web transports
nerve-app                        library: models, views, shell
nerve-desktop                    binary `nerve-gpui`: arguments, window, daemon
                                 supervisor, native services, dev previews
nerve-web                        wasm entry point and its HTML page
```

The binary keeps the name `nerve-gpui`, so packaging, the launcher and the `gpui-qa` driver keep working; build commands that name `-p nerve-app` change.

### Platform services

`nerve-app` reaches platform features through these, provided by the entry point:

| Service                     | Desktop                     | Web, first version                        |
| --------------------------- | --------------------------- | ----------------------------------------- |
| Client transport            | Tokio WebSocket, `ureq`     | Browser `WebSocket`, `fetch`              |
| Local storage               | JSON file in the Nerve home | `localStorage`                            |
| Syntax highlighting         | tree-sitter                 | None: plain text                          |
| Audio, video, voice, sounds | As today                    | Unavailable                               |
| PDF                         | `hayro` on threads          | Unavailable                               |
| System notifications        | As today                    | Unavailable                               |
| Daemon ownership            | Supervisor                  | None: the daemon is always someone else's |

- **Two mechanisms.** Code that cannot compile for the web is excluded by Cargo target dependencies and a module-level `cfg`, with a small stand-in of the same API. Behaviour that varies while running goes through a `Capabilities` global that views read.
- **No `cfg` in views.** A view asks whether a capability exists and leaves the control out if it does not.
- **`daemon_is_local()`** becomes a capability and is false on the web.

### Client

- **Session logic stays shared.** The handshake, request matching, heartbeat, subscriptions and backoff are the same on both targets. Tokio's `sync` and `macros` features do not need its runtime, so the actor's channels and `select!` can stay. What moves behind a small internal interface is opening a socket, sending and receiving text frames, sleeping, and spawning the actor.
- **Address and credentials** become part of the target: `Home(path)` reads `daemon.json` and the token on every connect, as now; `SameOrigin` uses the page's origin and sends no token, because the browser sends the session cookie.
- **HTTP becomes async.** Each function returns a future that can be awaited anywhere. On the desktop the blocking `ureq` call runs on a worker thread; on the web it runs `fetch` on the main thread and passes the result through a channel, because browser futures are not `Send`. Callers then no longer need a background task for the request itself.
- **Media range reads stay blocking and desktop only.** They are called from the media threads.
- **Errors:** a browser does not reveal why a WebSocket failed. When a connection fails, the web client asks `/api/lifecycle` over HTTP to tell "starting", "signed out" and "unreachable" apart.

### Serving and sign-in

- **`nerve-web-serve`** is one Rust program with the browser build embedded. It only serves files and is not tied to a daemon.
- **Connecting** is plain HTML on the page, shown before the client is downloaded. The user names a server and types a pairing code; `#server=…&pair=…` links fill in the form but never connect by themselves. The browser then talks to the server directly with a device credential of its own, kept in `localStorage` per server.
- **On the daemon**, [access rules](../architecture/access.md) let such pages in from any address, but only with a paired device's own credential, never with cookies or the local token.
- **Files:** everything but `index.html` is in a directory named after its contents and cached for good. Release builds are embedded Brotli-compressed only.
- **`npx @nervekit/web`** (Linux only for now) starts `nerve-web-serve` and, unless the home has one, the server. `--no-daemon` serves only the page, and `pair` prints a code. The bundled server ships no web app.
- **From other devices** both programs are reached through Tailscale: the server with its private access setting, the page with `nerve-web-serve --tailscale`. The launcher's `--tailscale` does both. Tailscale's certificates give both HTTPS, which the page needs for the clipboard, with nothing to install on the device. Other networks are not a goal. The daemon will not serve the web client; it keeps only its API and pages such as OAuth callbacks once Svelte is gone.
- **Deferred:** pairing links and QR codes that open the page. The user types the server's address and a pairing code.

### Threads

The first version is single-threaded: GPUI's multithreaded web mode needs nightly Rust, and shared memory needs cross-origin isolation headers. "Background" tasks therefore run on the UI thread and can stall it. Markdown, diffs and large transcripts are measured in milestone 3. If they stall, work is split into slices first, and moved to a web worker only if that is not enough.

### Development

`pnpm gpui:web --slot N` builds the wasm and serves it with `nerve-web-serve` for the slot's daemon. The `wasm-bindgen` tool must match the version in `Cargo.lock`, so the script installs that version under `target/`.

CI gains a wasm `cargo check` from milestone 1, so shared code cannot drift back to desktop-only APIs.

## Work breakdown

Each milestone ends with a working desktop app and can be merged alone.

1. **Portable client and UI.** Swap the clock types in `nerve-ui`; split transport from session logic; make HTTP async and update its callers; add the CI check for `nerve-ui` and `nerve-client`. The riskiest step for the desktop, because it touches every HTTP caller.
2. **Split the app.** `nerve-app` becomes a library and `nerve-desktop` the binary. Add `Capabilities`, move platform code behind the services above, and extend the CI check to `nerve-app`. No visible change.
3. **First web version.** `nerve-web`, the dev script, then list, read, stream and send. Measure (see Acceptance) and decide whether to go on.
4. **Ship it as a preview.** Access from other devices (see above) and `@nervekit/web` in the release workflow. Done, not released yet.
5. **Rename the package** to `packages/nerve-gpui`. Done.
6. **Fill in features**, each on its own: syntax highlighting, files and diffs, settings, PDF, audio and video, voice, notifications.

## Acceptance

**Milestones 1 and 2**

- `cargo test` passes and a `gpui-qa` pass over the main screens shows no difference.
- Reconnecting after a daemon restart, starting an owned daemon, uploads, file saving and provider sign-in work as before.
- Streaming frame times on the `profiling` build are not worse.

**Milestone 3**

- In Chrome, Firefox and Safari: open a conversation, send a message, see the answer stream, reload, and see the same transcript.
- Restarting the daemon reconnects without a reload.
- Recorded for a long conversation: download size, time to first frame, draw time while streaming, longest stall, and memory after an hour.
- Typing with an IME, copy and paste, and text selection work, or each failure is listed.

## Replacing the Svelte app

Decided 2026-12-23: the Svelte app and the Electron app stay until the GPUI clients have no rough edges. New features go to GPUI only.

**Before Svelte is removed**

- Opening a project from a browser, with a picker for the server's folders.
- HTTPS and access from other devices, with pairing links and the Tailscale tunnel leading to the web client.
- The storage upgrade report, and recovery from a failed upgrade.
- Syntax highlighting on the web.
- Draft saving that is safe with several tabs open.
- The desktop client run on real macOS and Windows machines.

**Later:** a phone layout, Scratch Notes, push notifications, search in files, go to file, conversation history, application logs, compaction settings, and PDF, audio, video and dictation on the web.

**Dropped:** extension UI and themes, Discover and the guided tour, HTML preview, installing the web app and its offline mode, and passkeys. Nerve is meant for this machine, a trusted network or Tailscale, where pairing codes are enough.

**Unsolved:** accessibility. GPUI draws to a canvas: in the experiment the browser's accessibility tree held one canvas and one text box. Screen readers, find in page and browser translation do not work. Fixing this probably depends on GPUI.

## Risks

- **GPUI's web platform is young.** Exact versions stay pinned, and milestone 3 is the point to stop. Milestones 1 and 2 remain useful without it: they also prepare the desktop client for remote daemons.
- **The HTTP change could break a desktop flow quietly.** It is done one group of routes at a time, with the existing tests.
- **Conflicts with ongoing work.** Milestone 2 moves code in `nerve-app`, so it should start from a committed tree.

## Open questions

1. **How is highlighting done on the web?** Compile the C grammars against a small libc, load prebuilt grammar modules, or ask the daemon. **Recommendation:** try the C build first, in milestone 6; it keeps one highlighter.
2. **How is `nerve-web-serve` shipped?** **Recommendation:** in the platform packages beside `nerve-gpui`, decided with the size measured in milestone 3.
