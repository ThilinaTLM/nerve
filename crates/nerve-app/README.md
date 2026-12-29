# nerve-app

Nerve's native client, built with Rust and [GPUI](https://gpui.rs), the UI framework behind Zed, for the desktop (`nerve-desktop`, program `nerve-gpui`) and the browser (`nerve-web`). It talks to the server over Nerve Protocol v1. The desktop program uses the home's running server or starts `nerve-server`, in a delegated systemd scope on Linux, with `NERVE_SHUTDOWN_ON_STDIN_CLOSE=1`, so the server shuts down when the client exits.

Scope: a workspace with (left and right docks of movable, resizable panels around conversation tabs; below 1024px the docks open as drawers), the native transcript (a virtual list with scroll control and an auto-hiding scrollbar, streamed Markdown with highlighted code and Mermaid diagrams (rendered in Rust by [merman](https://github.com/Latias94/merman), shown in the shared pan/zoom view `nerve_ui::media::ZoomableMedia` with full screen and an "Open diagram in tab" centre tab), every tool view with details dialogs, tool folds, thoughts, notices, run activity, inline approvals, questions and plan reviews, and a context menu with Copy, Quote, Fork, Edit and Rewind; keyboard and screen-reader accessible), and a prompt composer: agent profile, model and reasoning level, permissions, skills and sub-agent pickers; `/` commands and `@` mention completion; attachments (files and pasted images; a daemon on this machine gets the path, another one a copy); dictation; queued prompts; prompt suggestions; the Agents / Commands activity chips; and context usage with compaction. The layout and design system are described in [docs/ui/design-system.md](../../docs/ui/design-system.md); [the demo page](../../docs/ui/design-system-demo.html) is the HTML mock it was approved from.

```sh
cargo xtask dev --slot 3                      # build, prepare local/slots/3/home, run
cargo xtask dev --slot 3 --theme graphite     # other arguments go to nerve-gpui
cargo xtask dev --slot 3 --release            # release build instead of the debug one
cargo xtask dev --slot 3 --perf               # performance build + trace (.nerve/skills/nerve-qa/performance.md)
cargo xtask lab [mock]                        # a UI mock (crates/nerve-lab/mocks), rebuilt on save; no daemon

cargo run -p nerve-desktop -- --slot 3          # local/slots/3/home on the slot's ports
cargo run -p nerve-desktop -- --home ~/.nerve   # any Nerve home ($NERVE_HOME by default)
cargo run -p nerve-desktop -- --attach          # only connect; never start a daemon
cargo run -p nerve-desktop -- --theme graphite  # nerve-light, nerve-dark, melange-*, graphite, indigo
```

Code editor proof of concept (no daemon; [`nerve_ui::code_editor`](../nerve-ui/src/code_editor/mod.rs) on gpui-base): `NERVE_GPUI_EDITOR_PREVIEW=<file> cargo run --release -p nerve-desktop -- --theme nerve-dark --size 1100x700`. Ctrl/Cmd+S writes the file directly.

A started server is the `nerve-server` beside the client program (`--server` names another). The client only uses a server of its own Nerve version; `NERVE_GPUI_ANY_VERSION=1` turns that check off for development.

`npx @nervekit/desktop` runs `nerve-gpui` from `@nervekit/gpui-<triple>` with the server from `@nervekit/server-<triple>`. See [the release runbook](../../docs/runbooks/release.md#packages). Linux needs the X11/Wayland, xkbcommon, fontconfig, Vulkan and ALSA runtime libraries.

The crates are members of the root Cargo workspace; paths starting with `crates/` or `assets/` below are relative to the repository root.

## Crates

| Crate             | Responsibility                                                                                                                                                                                                                                                                                                                                    |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `nerve-contracts` | Rust types for the wire and domain contracts, the source of truth, shared with the server.                                                                                                                                                                                                                                                        |
| `nerve-client`    | Daemon discovery (`daemon.json`, `secrets/daemon-token`), starting an owned daemon when none is healthy, the `/ws/conversations` session (handshake, heartbeat, reconnect), typed RPC and stream/notice delivery. No GPUI; the API is executor-agnostic. Sockets, timers and HTTP are in `connection/{native,web}.rs` and `http/{native,web}.rs`. |
| `nerve-ui`        | The design system (docs/ui/design-system.md): semantic colour tokens derived from the ui-kit themes, rem-based sizes and type roles, Lucide icons, Outfit, `ButtonLike` and the components on it, `ContextMenu`, a multi-line `TextArea`.                                                                                                         |
| `nerve-desktop`   | The `nerve-gpui` binary: arguments and the daemon it owns.                                                                                                                                                                                                                                                                                        |
| `nerve-lab`       | Development-only window that shows UI mocks on `nerve-ui`, without a daemon. Not in any release.                                                                                                                                                                                                                                                  |
| `nerve-web`       | The browser entry point and its page.                                                                                                                                                                                                                                                                                                             |
| `nerve-android`   | The Android entry point and its Gradle project.                                                                                                                                                                                                                                                                                                   |
| `nerve-web-serve` | One program that serves the embedded browser build. It does not talk to a daemon.                                                                                                                                                                                                                                                                 |
| `nerve-app`       | The app as a library for both: app state, transcript model, Markdown, the shell (title bar, docks of movable panels, centre tabs, status bar), the panels and the thread and composer views.                                                                                                                                                      |

The client also runs in a browser. `cargo xtask web --slot 3` builds it, serves it at port 5272 + N with that dev slot's daemon and prints a sign-in link (`--release` for a small, fast build). It runs `nerve-server web`, the command behind `npx @nervekit/web`, and passes on its arguments: `--tailscale`, `--no-daemon`, or `pair` for another code. `cargo xtask web-build --release --serve` builds `target/release/nerve-web-serve`, a single program with the browser client embedded: `nerve-web-serve [--port 3750] [--tailscale]`.

`nerve-web-serve` only hands out files and listens on this machine. `--tailscale` also publishes it to your tailnet, at `https://<machine>.<tailnet>.ts.net:8443` (`--tailscale-port` picks another), while it runs. The launcher's `--tailscale` does the same and turns on the server's private access. On the page (`crates/nerve-web/boot.js`) the user names a Nerve server and pairs with it; the browser then talks to that server directly and keeps one credential, and one set of UI state, per server. Tabs of one browser share that state: each writes only what it changed (`nerve-app/src/local_storage/browser.rs`). A server accepts pages from any address, given a paired credential; see [access](../../docs/architecture/access.md). Sign-in is by pairing code.

On a phone (a window narrower than 640px, or a browser window lower than 480px) the client has a layout of its own: Inbox and Projects, one page at a time, menus and dialogs as bottom sheets, and requests answered in the composer's place. It can be installed from the browser's menu, which needs HTTPS (`--tailscale`). The design it was built from is `docs/ui/mobile-wireframe.html`.

The Android app (`crates/nerve-android`) is the same client on `gpui-mobile`, GPUI's community backend for phones. `cargo xtask android --install` builds it and starts it on the connected device or emulator (`--target x86_64` for an emulator). It connects to a server on another machine, by address and pairing code (`nerve-app/src/android/`); for a dev slot on this one, run `adb reverse tcp:PORT tcp:PORT` and connect to `http://127.0.0.1:PORT`. What is left is in [the plan](../../plans/android-app.md).

What a browser build lacks is listed in `nerve-app/src/capabilities.rs`, with stand-ins in `nerve-app/src/unavailable/`. It ships in `@nervekit/web`, Linux only for now; see [what is left for the web client](../../plans/native-web-remaining.md). `cargo xtask check web` checks the browser build (once: `rustup target add wasm32-unknown-unknown` in this directory), and CI runs it. It also needs `clang`: the tree-sitter grammars are C, compiled through `crates/nerve-web/wasm-cc/`.

## Contracts

The Rust types of the protocol are source code in `crates/nerve-contracts`, shared with the server; `crates/nerve-client` re-exports them. Clients decode with plain serde, which ignores unknown fields, so a newer server can add fields and the server stays the validator. Smoke-test the types against real data with:

```sh
cargo run --release -p nerve-client --example smoke -- <nerve-home> --all
```

## State and rendering

Each change re-renders only the views that show it. The rules for new code are in [AGENTS.md](AGENTS.md); this section explains them.

**Models.** `Hub` (`crates/nerve-app/src/hub.rs`) owns the daemon clients, routes each event to one model and holds the commands views call. It never notifies. The state is in these entities, plus one each for git, pull requests, issues, launches and files:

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

**Views.** `Workspace` only lays out regions: title bar, tab strip, side panels, transcript, status bar, and the composer's header, editor and toolbar. Each is a cached view that observes the models it shows. The file, diff, pull request, issue and log panes in the centre are not cached: they animate, and caching them gains little.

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

Colour, size and type tokens are described in [the design system](../../docs/ui/design-system.md); their values are in `crates/nerve-ui/src/theme.rs` and `style.rs`.

Assets: Outfit (OFL, latin subset converted from `@fontsource/outfit`) and Lucide icons (ISC). Outfit has no italic design, so `tools/slant-outfit.py` (`uv run tools/slant-outfit.py`) generates the `*Italic.ttf` faces from the upright ones with the web's synthetic 14° oblique; the license declares no Reserved Font Name, so they keep the family name under the same OFL. `Iosevka-Italic.ttf` is the same kind of slanted copy (same script) for italic code comments. Iosevka (OFL) is subset from `@fontsource/iosevka` by `tools/bundle-iosevka.py`, which also writes "Iosevka Inline", the same glyphs at 0.9 of the font size for inline code (GPUI shapes a line at one size; the web uses `0.9em`).

PDF rendering (`hayro`, in `crates/nerve-app/src/pdf/`) bundles third-party data whose licences live in `assets/licenses/`: the Foxit/PDFium substitute fonts (`hayro-foxit-fonts-LICENSE.txt`), the CGATS ICC profile (`hayro-cgats-icc-LICENSE.txt`) and Adobe's CMaps (`hayro-adobe-cmaps-LICENSE.txt`). Include them in the third-party notices of every release build.

## Known gaps

Some have a plan, a `native-*.md` file in [`plans/`](../../plans/).

- Transcript text selects across messages, tool cards and notices, also inside folds. Card headers, one-line rows (SDK calls, sub-agent names) and buttons do not select, nor do the details dialogs. Read aloud speaks assistant messages and Markdown previews ([Voice](../../docs/architecture/voice.md#read-aloud-text-to-speech)); it does not highlight a read selection. PDF previews select and copy text and find across the document; scanned pages without a text layer have nothing to select (no OCR), and vertical CJK text set with horizontal fonts reads one character per line.
- Tab reaches only the transcript rows on screen (the list is virtual) and does not scroll a partly hidden control into view; Page Up/Down from the transcript move to the rest. A file path in a tool header is a mouse target only (gpui text has no inline focusable ranges); the card's details dialog shows it. Approvals and questions are not announced to screen readers as they arrive.
- Scratch notes: the daemon keeps the last write and `scratchNote.update` takes no revision, so a change from another client that lands while a save is on its way is replaced without asking.
- Left out on purpose: extension pages, panels, previews and themes; Discover and the guided tour; an offline mode; passkeys; and a preview of HTML files inside the app (Open in browser opens the file in its default app). There are no toasts: results show on the page or in the status bar.
- Settings: resource limits cannot be saved, in the web app either, because the daemon does not store them; both clients show the controls disabled.
- Smaller gaps: a folder dropped on the window does not open as a project; storage cleanup progress shows only on its settings page, not in the status bar; after Create PR the daemon is not told to expect the pull request, as the web does.
- Keyboard: About › Shortcuts lists the keys; they cannot be rebound. On Linux, German and French layouts cannot type Ctrl+[ and Ctrl+] (switch tabs with Ctrl+PageUp/Down), and French layouts need Shift for Ctrl+1–9. The macOS and Windows bindings are unit-tested only.
- Search in files: the daemon cannot cancel a search, so a new query waits for the running one (at most 10 s). On Linux, fcitx5 takes Ctrl+Shift+F while a Chinese input method is active; the rail tab still opens the panel.
- Files panel: the filter covers loaded folders only, as on the web; Go to file (Ctrl/Cmd+P) finds a file anywhere in the project. Undo (Ctrl/Cmd+Z in the tree) reverses moves, renames and copies only, for as long as the app runs: a file moved to the trash is restored from the system trash. With Compact folders on, a row acts on its innermost folder. On Linux, Copy puts the paths on the clipboard as text only; files copied in a file manager paste into the panel. Dropped OS files are copied in without the web's upload limits and keep both files when a name is taken.
- Conversations panel: unseen results ("Finished") are tracked per session from live changes only, as on the web. The current repository for reference tags comes from the project folder's `origin` in `.git/config`.
- Composer: quoted lines are tinted but keep their `>` marker. Dictation needs the ALSA dev headers to build (`libasound2-dev`).
- The open conversation is the only subscribed stream. Other conversations update through `conversation.changed` notices.
- On Linux and Windows, closing the window quits the app and stops the daemon it started, and alerts stop with it; it asks first when that would stop a running agent, background command or launch. On macOS the close button, and Cmd+W with no tab left, only hide the app: Nerve keeps running, and the Dock icon, a later launch or a notification shows the window again. Quit (menu or Cmd+Q) asks as above; Quit from the Dock and shutdown cannot ask (GPUI has no hook), but still send unsaved scratch notes. Not seen on a real Mac. A tray icon and background mode are left out on purpose; left to a later release. On Wayland, clicking a system notification may only mark the window as wanting attention instead of raising it (not verified): GPUI cannot activate a window with the activation token the notification service sends. Two desktop clients open at once can both alert. The count of waiting conversations on the app icon uses `Unity.LauncherEntry` on Linux, which plain GNOME shows only with a dock extension; macOS shows it on the Dock icon, not seen on a real Mac; Windows has none. A dock that restarts gets the count again at its next change.
- macOS and Windows are built only by the release workflow (CI runs Clippy there, not the client's tests) and the client has not been run on them. By reading GPUI's code, system notifications do not post on macOS, because the binary is not an app bundle. See [macOS and Windows](../../plans/native-platforms.md).

Accepted differences from the web (GPUI-native on purpose): controls are 22px (Small) and chips 18px, below the 24px target size, as the design system's density (the audit's `small-target`); the activity island marks a failed agent or command with a dot; the Read aloud controls also show before read aloud is set up and then open its settings page; the model trigger shows a generic icon when no model is selected; the context menu also opens from the keyboard (Shift+F10, Menu key); docks become drawers below 1024px rather than the web's slide-over panels with their own header; zoom steps by 1px of UI size (the status bar's layout popover shows it as a percentage and a level from 16px) rather than the web's 10% zoom levels.
