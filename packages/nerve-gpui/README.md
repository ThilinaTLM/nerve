# nerve-gpui

An experimental native Nerve client built with Rust and [GPUI](https://gpui.rs), the UI framework behind Zed. It talks to the daemon over the same Nerve Protocol v1 the web app uses, so the daemon needs no changes. Like the Electron shell, it uses the home's running daemon or starts its own: `node packages/workbench-server/dist/main.js` in a delegated systemd scope on Linux, with `NERVE_SHUTDOWN_ON_STDIN_CLOSE=1`, so the daemon shuts down when the client exits.

Scope so far: a workspace like the Electron app's (left and right docks of movable, resizable panels around conversation tabs; below 1024px the docks open as drawers), the native transcript (a virtual list with scroll control and an auto-hiding scrollbar, streamed Markdown with highlighted code and Mermaid diagrams (rendered in Rust by [merman](https://github.com/Latias94/merman), shown in the shared pan/zoom view `nerve_ui::media::ZoomableMedia` with full screen and an "Open diagram in tab" centre tab), every tool view with details dialogs, tool folds, thoughts, notices, run activity, inline approvals, questions and plan reviews, and a context menu with Copy, Quote, Fork, Edit and Rewind; keyboard and screen-reader accessible), and the web app's prompt composer: agent profile, model and reasoning level, permissions, skills and sub-agent pickers; `/` commands and `@` mention completion; attachments (paths, pasted images); dictation; queued prompts; prompt suggestions; the Agents / Commands activity chips; and context usage with compaction. The layout and design system are described in [docs/design-system.md](docs/design-system.md); `docs/design-system-demo.html` is the HTML mock it was approved from.

```sh
pnpm gpui:dev --slot 3                      # build, prepare data/storage-3, run (like `pnpm desktop:dev`)
pnpm gpui:dev --slot 3 --theme graphite     # other arguments go to nerve-gpui
pnpm gpui:dev --slot 3 --release            # release build instead of the debug one
pnpm gpui:dev --slot 3 --perf               # performance build + trace (.nerve/skills/gpui-qa/performance.md)
pnpm gpui:lab [mock]                        # a UI mock (crates/nerve-lab/mocks), rebuilt on save; no daemon

cd packages/nerve-gpui
cargo run -p nerve-desktop -- --slot 3          # data/storage-3 on the slot's ports
cargo run -p nerve-desktop -- --home ~/.nerve   # any Nerve home ($NERVE_HOME by default)
cargo run -p nerve-desktop -- --attach          # only connect; never start a daemon
cargo run -p nerve-desktop -- --theme graphite  # nerve-light, nerve-dark, melange-*, graphite, indigo
```

Code editor proof of concept (no daemon; [`nerve_ui::code_editor`](crates/nerve-ui/src/code_editor/mod.rs) on gpui-base): `NERVE_GPUI_EDITOR_PREVIEW=<file> cargo run --release -p nerve-desktop -- --theme nerve-dark --size 1100x700`. Ctrl/Cmd+S writes the file directly.

A started daemon needs a built `workbench-server` (`pnpm gpui:dev` builds it; `--server <main.js>` picks another) and `node` on `PATH` (`NERVE_NODE` overrides). The client only uses a daemon of its own Nerve version, the one in the root `package.json` when it was built; `NERVE_GPUI_ANY_VERSION=1` turns that check off for development.

Every staging release also publishes it as `npx @nervekit/desktop@next-gpui`: a Node launcher without Electron (`packages/desktop-shell/src/gpui/bin.ts`) runs the platform's `nerve-gpui` from `@nervekit/gpui-<triple>` with the bundled daemon (`--server dist/daemon.js`, `NERVE_NODE` set to the launcher's Node). See [the release runbook](../../docs/runbooks/release.md#packages). Linux needs the X11/Wayland, xkbcommon, fontconfig, Vulkan and ALSA runtime libraries.

It is a separate Cargo workspace because GPUI tracks the newest stable Rust (`rust-toolchain.toml`), which can move ahead of the toolchain pinned for `packages/native`.

## Crates

| Crate             | Responsibility                                                                                                                                                                                                                                                                                                                                    |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `nerve-contracts` | Rust types for the wire and domain contracts, generated at build time from `packages/contracts` (`build.rs`).                                                                                                                                                                                                                                     |
| `nerve-codegen`   | Library used by that build script: turns the exported JSON Schema into Rust types with typify.                                                                                                                                                                                                                                                    |
| `nerve-client`    | Daemon discovery (`daemon.json`, `secrets/daemon-token`), starting an owned daemon when none is healthy, the `/ws/conversations` session (handshake, heartbeat, reconnect), typed RPC and stream/notice delivery. No GPUI; the API is executor-agnostic. Sockets, timers and HTTP are in `connection/{native,web}.rs` and `http/{native,web}.rs`. |
| `nerve-ui`        | The design system (docs/design-system.md): semantic colour tokens derived from the ui-kit themes, rem-based sizes and type roles, Lucide icons, Outfit, `ButtonLike` and the components on it, `ContextMenu`, a multi-line `TextArea`.                                                                                                            |
| `nerve-desktop`   | The `nerve-gpui` binary: arguments and the daemon it owns.                                                                                                                                                                                                                                                                                        |
| `nerve-lab`       | Development-only window that shows UI mocks on `nerve-ui`, without a daemon. Not in any release.                                                                                                                                                                                                                                                  |
| `nerve-web`       | The browser entry point and its page.                                                                                                                                                                                                                                                                                                             |
| `nerve-web-serve` | One program that serves the embedded browser build. It does not talk to a daemon.                                                                                                                                                                                                                                                                 |
| `nerve-app`       | The app as a library for both: app state, transcript model, Markdown, the shell (title bar, docks of movable panels, centre tabs, status bar), the panels and the thread and composer views.                                                                                                                                                      |

The client also runs in a browser. `pnpm gpui:web --slot 3` builds it, serves it at port 5272 + N with that dev slot's daemon and prints a sign-in link (`--release` for a small, fast build). It runs the launcher of `npx @nervekit/web` (`packages/workbench-server/src/cli/web.ts`), and passes on its arguments: `--tailscale`, `--no-daemon`, or `pair` for another code. `pnpm gpui:web-serve` builds `target/release/nerve-web-serve`, a single program with the browser client embedded: `nerve-web-serve [--port 3750] [--tailscale]`.

`nerve-web-serve` only hands out files and listens on this machine. `--tailscale` also publishes it to your tailnet, at `https://<machine>.<tailnet>.ts.net:8443` (`--tailscale-port` picks another), while it runs. The launcher's `--tailscale` does the same and turns on the server's private access. On the page (`crates/nerve-web/boot.js`) the user names a Nerve server and pairs with it; the browser then talks to that server directly and keeps one credential, and one set of UI state, per server. Tabs of one browser share that state: each writes only what it changed (`nerve-app/src/local_storage/browser.rs`). A server accepts pages from any address, given a paired credential; see [access](../../docs/architecture/access.md). Sign-in is by pairing code.

On a phone (a window narrower than 640px, or a browser window lower than 480px) the client has a layout of its own: Inbox and Projects, one page at a time, menus and dialogs as bottom sheets, and requests answered in the composer's place. It can be installed from the browser's menu, which needs HTTPS (`--tailscale`). The design it was built from is `docs/mobile-wireframe.html`.

What a browser build lacks is listed in `nerve-app/src/capabilities.rs`, with stand-ins in `nerve-app/src/unavailable/`. It ships in `@nervekit/web`, Linux only for now; see [what is left for the web client](../../docs/proposals/native-web-remaining.md). `pnpm gpui:check-web` checks the browser build (once: `rustup target add wasm32-unknown-unknown` in this directory), and CI runs it. It also needs `clang`: the tree-sitter grammars are C, compiled through `wasm-cc/`.

## Contracts

The Rust types are generated from the zod schemas at build time, never
written by hand or checked in. `nerve-contracts`' build script runs
`packages/contracts/scripts/export-native-client-schema.ts` with the repo's
`tsx` (zod → JSON Schema in `OUT_DIR`), then `nerve-codegen` (JSON Schema →
Rust), and reruns when `packages/contracts/src` changes. So **Node and
`pnpm install` at the repository root are prerequisites** for building the
client.

To use another operation or notification, add it to the lists in `packages/contracts/scripts/export-native-client-schema.ts`; the next `cargo build` picks it up. Operations get a marker type (`operations::ConversationList`) for `Client::request`, and their method is advertised as a capability automatically.

Codegen relaxes the schema on purpose: it drops patterns, lengths and `additionalProperties: false`, so a newer daemon can add fields and the daemon stays the validator. It also hoists inline properties of tagged-union variants into named types, because typify otherwise gives every variant's `payload` the same name. Smoke-test the types against real data with:

```sh
cargo run --release -p nerve-client --example smoke -- <nerve-home> --all
```

## State and rendering

Each change re-renders only the views that show it. The rules for new code are in [AGENTS.md](AGENTS.md); this section explains them.

**Models.** `Hub` (`crates/nerve-app/src/hub.rs`) owns the daemon clients, routes each event to one model and holds the commands views call. It never notifies. The state is in these entities, plus one each for git, pull requests, launches and files:

| Model                            | State                                                                    |
| -------------------------------- | ------------------------------------------------------------------------ |
| `ConnectionState`                | Connection and daemon health                                             |
| `ProjectIndex`                   | Projects and the selected one                                            |
| `ConversationList` (per project) | Conversation summaries and unseen results                                |
| `OpenTabs`                       | Tabs, the sub-agents they show, unsaved files                            |
| `Conversation` (per open tab)    | Status, queue, sub-agents, commands, compaction                          |
| `TranscriptModel` (per open tab) | Transcript, streaming drafts, activity time; changes many times a second |
| `SendState`                      | Sends and forks in flight, the last failed command                       |
| `Attention`                      | Configuration that waits for review or does not work                     |
| `Inbox`                          | Daemon activities and local notices                                      |
| `IslandModel`                    | The attention island's phase and rows                                    |
| `GeneralState` (per tab)         | General's values and pending saves, in its own scope                     |
| `SettingsStore`                  | User settings draft and autosave                                         |
| `BackgroundCommands`             | Commands by id, for their output tabs                                    |
| `NotesModel`                     | Scratch notes per project, their drafts and saves                        |

**Views.** `Workspace` only lays out regions: title bar, tab strip, side panels, transcript, status bar, and the composer's header, editor and toolbar. Each is a cached view that observes the models it shows. The file, diff, pull request and log panes in the centre are not cached: they animate, and caching them gains little.

**Scratch notes** (`notes/`, `panels/notes.rs`) differ from the web app on purpose. Cards show only the text; a title set on the web stays stored and is never changed here. The newest note is first by `createdAt`, because the daemon's order (last changed first) would move a card while the user types in it. Drafts live in `NotesModel`, so they survive a project switch. When a note with a draft changes or is deleted elsewhere, its saving pauses until the user picks a version.

**What GPUI does** (0.3; `crates/nerve-ui/src/tests/gpui_caching.rs` pins the last three, so an upgrade that changes them fails a test):

- Notifying an entity redraws every window that read it. Each draw renders the root view and every uncached view below it. A cached view is replayed unless it was notified or its bounds, content mask, text style or opacity changed.
- A cached view is sized by the style it is given, not by its content.
- Notifying a view marks its ancestors dirty, and a cached ancestor then renders its whole subtree. Nested cached views therefore isolate nothing.
- A replayed view loses its accessibility nodes, so `cached_view` does not cache while accessibility is active.
- `list` calls its item closure for every visible row on each draw, and a cached row that moved renders again.

**Why transcript rows are not cached.** A growing answer is one row and carries the cost, and it moves the rows above it with every new line, so caching them would save little. Text selection also needs each text to paint in every frame. In a long streaming answer a draw took 5.3 ms at the median and 6.6 ms at p95, with about two rows built per draw (profiling build, Xvfb). If very long answers become slow, cut work inside the row, for example per Markdown block.

## Local storage

UI state that is fine to lose lives in `crates/nerve-app/src/local_storage.rs`, the client's `localStorage`: one JSON object per Nerve home in `$NERVE_HOME/gpui/local-storage.json` (`NERVE_GPUI_STORAGE` overrides the path). It holds the dock layout and UI size (`layout`), project visit times (`projects`), the theme (`theme`, set by `--theme`) and unsent composer text per conversation or project (`composer.drafts`, the newest 50). Values are typed with serde; a missing file, a file that is not JSON or a value that no longer deserialises reads as empty, and the next write replaces it. Writes are batched, atomic and flushed on quit. Keep anything critical in the daemon instead.

## Design system

Tokens mirror [docs/ui/styling.md](../../docs/ui/styling.md): the surface ladder (`panel < background < card < popover`, `well` inset), `muted`/`border`/`input` as foreground mixes, tone colours with `subtle` (8%) and `strong` (40%) recipes, selection as a 12% brand tint, 13–16px type roles, and 28/24px controls. When a theme changes in `theme.css`, update `crates/nerve-ui/src/theme.rs`.

Assets: Outfit (OFL, latin subset converted from `@fontsource/outfit`) and Lucide icons (ISC). Outfit has no italic design, so `scripts/slant-outfit.py` (`uv run packages/nerve-gpui/scripts/slant-outfit.py`) generates the `*Italic.ttf` faces from the upright ones with the web's synthetic 14° oblique; the license declares no Reserved Font Name, so they keep the family name under the same OFL. `Iosevka-Italic.ttf` is the same kind of slanted copy (same script) for italic code comments. Iosevka (OFL) is subset from `@fontsource/iosevka` by `scripts/bundle-iosevka.py`, which also writes "Iosevka Inline", the same glyphs at 0.9 of the font size for inline code (GPUI shapes a line at one size; the web uses `0.9em`).

PDF rendering (`hayro`, in `crates/nerve-app/src/pdf/`) bundles third-party data whose licences live in `assets/licenses/`: the Foxit/PDFium substitute fonts (`hayro-foxit-fonts-LICENSE.txt`), the CGATS ICC profile (`hayro-cgats-icc-LICENSE.txt`) and Adobe's CMaps (`hayro-adobe-cmaps-LICENSE.txt`). Include them in the third-party notices of every release build.

## Known gaps

Designs for most of these are the `native-*.md` files in [`docs/proposals/`](../../docs/proposals/).

- Transcript text selects across messages, tool cards and notices, also inside folds. Card headers, one-line rows (SDK calls, sub-agent names) and buttons do not select, nor do the details dialogs. Read aloud speaks assistant messages and Markdown previews ([Voice](../../docs/architecture/voice.md#read-aloud-text-to-speech)); it does not highlight a read selection. PDF previews select and copy text and find across the document; scanned pages without a text layer have nothing to select (no OCR), and vertical CJK text set with horizontal fonts reads one character per line.
- Tab reaches only the transcript rows on screen (the list is virtual) and does not scroll a partly hidden control into view; Page Up/Down from the transcript move to the rest. A file path in a tool header is a mouse target only (gpui text has no inline focusable ranges); the card's details dialog shows it. Approvals and questions are not announced to screen readers as they arrive. See [Transcript keyboard access](../../docs/proposals/native-transcript-keyboard.md).
- Scratch notes: the daemon keeps the last write and `scratchNote.update` takes no revision, so a change from another client that lands while a save is on its way is replaced without asking.
- Not built: the conversation [History view](../../docs/proposals/native-history.md); and push notifications in the web client.
- Left out on purpose: extension pages, panels, previews and themes; Discover and the guided tour; an offline mode; passkeys; and a preview of HTML files inside the app (Open in browser opens the file in its default app). There are no toasts: results show on the page or in the status bar.
- Also missing: the application logs tab, per-conversation compaction and instructions, and Open in VS Code, Zed or a terminal ([logs, conversation settings and external editors](../../docs/proposals/native-logs-and-conversation-settings.md)).
- Settings: resource limits cannot be saved, in the web app either, because the daemon does not store them; both clients show the controls disabled.
- Smaller gaps: a folder dropped on the window does not open as a project; the transcript menu has no "Quote and dictate"; storage cleanup progress shows only on its settings page, not in the status bar; after Create PR the daemon is not told to expect the pull request, as the web does; Settings › About offers `npx @nervekit/desktop@latest`, which starts the Electron app, not this client.
- Keyboard: About › Shortcuts lists the keys; they cannot be rebound. On Linux, German and French layouts cannot type Ctrl+[ and Ctrl+] (switch tabs with Ctrl+PageUp/Down), and French layouts need Shift for Ctrl+1–9. The macOS and Windows bindings are unit-tested only.
- Search in files: the daemon cannot cancel a search, so a new query waits for the running one (at most 10 s). On Linux, fcitx5 takes Ctrl+Shift+F while a Chinese input method is active; the rail tab still opens the panel.
- Files panel: the filter covers loaded folders only, as on the web; Go to file (Ctrl/Cmd+P) finds a file anywhere in the project. Undo (Ctrl/Cmd+Z in the tree) reverses moves, renames and copies only, for as long as the app runs: a file moved to the trash is restored from the system trash. With Compact folders on, a row acts on its innermost folder. On Linux, Copy puts the paths on the clipboard as text only; files copied in a file manager paste into the panel. Dropped OS files are copied in without the web's upload limits and keep both files when a name is taken.
- Conversations panel: unseen results ("Finished") are tracked per session from live changes only, as on the web. The current repository for reference tags comes from the project folder's `origin` in `.git/config`.
- Composer: quoted lines are tinted but keep their `>` marker. Dictation needs the ALSA dev headers to build (`libasound2-dev`).
- The open conversation is the only subscribed stream. Other conversations update through `conversation.changed` notices.
- Alerts stop when the window closes, which quits the app and stops the daemon it started; it asks first when that would stop a running agent, background command or launch (on macOS not when quitting from the Dock or at shutdown, by reading the code). A tray icon and background mode are left out on purpose; the Electron app has them. On Wayland, clicking a system notification may only mark the window as wanting attention instead of raising it (not verified): GPUI cannot activate a window with the activation token the notification service sends. Two desktop clients open at once can both alert. The count of waiting conversations on the app icon is Linux only (`Unity.LauncherEntry`, which plain GNOME shows only with a dock extension); macOS and Windows have none, because their code could not be type-checked for those targets from the Linux development machine. A dock that restarts gets the count again at its next change.
- macOS and Windows are built only by the release workflow (pull requests check only the browser build, with Clippy; no Rust tests) and the client has not been run on them. By reading GPUI's code, system notifications do not post there: the macOS binary is not an app bundle and Windows gets no app identity. See [macOS and Windows](../../docs/proposals/native-platforms.md).

Accepted differences from the web (GPUI-native on purpose): controls are 22px (Small) and chips 18px, below the 24px target size, as the design system's density (the audit's `small-target`); the activity island marks a failed agent or command with a dot; the Read aloud controls also show before read aloud is set up and then open its settings page; the model trigger shows a generic icon when no model is selected; the context menu also opens from the keyboard (Shift+F10, Menu key); docks become drawers below 1024px rather than the web's slide-over panels with their own header; the plan card has no "Choose model & implement" action (change the model in the composer, then Accept & Implement); zoom steps by 1px of UI size (the status bar's layout popover shows it as a percentage and a level from 16px) rather than the web's 10% zoom levels.
