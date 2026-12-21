# Native command tabs (GPUI client)

**Status:** Proposed · **Labels:** feature, native, desktop-gpui, ui

> Opens a background command's output in its own centre tab in the GPUI client (`packages/desktop-gpui`), as the web does. Follows [Native transcript](native-transcript.md). Nothing here changes the daemon or the database.

## Problem

Agents start background commands (`async_bash`). The web opens one in a centre tab with its full output, its status and a Stop button. The GPUI client lists them in the activity island's Commands list and on task notices, but a row only shows the command in a tooltip and a Stop button while running. Once a command has finished, its output can't be read, except through the agent.

## Current state

- **Web:**
  - `features/conversations/state/async-bash-tabs.svelte.ts` (`openAsyncBashTab`) adds an `async-bash` centre tab.
  - `adapters/AsyncBashCenterHost.svelte` renders it.
  - `views/AsyncBashOutputPane.svelte` shows the header: status icon, command, elapsed time, exit code and Stop.
  - The output is a `LogWindow` (`ui-kit/…/composites/log-view/`, at most 5,000 lines in memory) fed by `state/async-bash-log-source.ts`, which reads the output file by byte offset through `asyncBash.logs` in 64 KB pages.
  - The tab opens from the island's Commands list and from task notices (`ConversationCenterHost.svelte` `openCommand`, `openTaskFromNotice`).
- **Contracts:**
  - `asyncBash.logs` (`{conversationId, bashId, offset?, limit?}` → `{bash, page}`) exists but is not exported to the native client.
  - `asyncBash.cancel` and the `conversation.asyncBash` notice are already exported.
- **GPUI client:**
  - Centre tabs hold only conversations and the new-conversation draft (`store.rs` `threads`, `shell/workspace.rs` `centre_tab`).
  - The Commands rows are built in `views/composer/island.rs`.
  - Task notices come from `transcript/notice/task.rs`.
  - `OutputBlock` (ANSI colouring), `Scrollbar` and `uniform_list` exist.

## Goals

1. A Commands row and a task notice open the command in a centre tab, deduplicated by command id.
2. The tab shows the live and finished output with ANSI colours, follows the end while running, and pages older output in when scrolled up, as the web's log window does.
3. The tab header shows status, command, elapsed time and exit code. Stop works while the command runs.

## Non-goals

- Launches (the web's launch tabs). They are a separate panel milestone.
- Searching or filtering the output, and text selection; selection comes with [Native file viewer and text selection](native-file-viewer/README.md).
- Daemon, protocol or schema changes.

## Design

- **Centre tabs:** the store's tab list becomes a list of `CentreTab` values: `Conversation`, `Draft` and `Command { conversation_id, bash_id }`. The workspace renders a command tab with a terminal icon, the command as its title (the full command in a tooltip), and a status indicator: spinner while running, then success or failure. Tabs are kept per session, like conversation tabs.
- **Log source:** a Rust port of `async-bash-log-source.ts` and `log-window.ts`, with their tests:
  - byte-offset cursors, dropping a partial first line;
  - re-reading an unterminated last line;
  - a 5,000-line cap;
  - following the tail;
  - "load earlier" when scrolled to the top.
- **Refresh:** while the tab is open and the command runs, the tab refreshes on `conversation.asyncBash` changes for that command, as the web does with `requestAsyncBashRefresh`. Inactive tabs fetch nothing.
- **View:** a `uniform_list` of lines with ANSI runs from the existing `output.rs` parser, the shared `Scrollbar`, and the transcript's follow rules (stop on user scroll-up, resume at the end).
- **Header:** status glyph, command (monospace, truncated), elapsed time ticking in its own small view, exit code, and Stop through `asyncBash.cancel`. A failed Stop shows in the error area.
- **Opening:** Commands rows in the island and task notices call one `Store::open_command` action. A notice opens a launch tab on the web when the id isn't a command; here it does nothing until launches exist.

## Contract additions

Export `asyncBash.logs` with its request and response types in `packages/contracts/scripts/export-native-client-schema.ts`.

## Work breakdown

1. **Data:** the export, the ported log source and window with tests, and `Store::open_command`.
2. **Tabs:** generalise centre tabs to `CentreTab`, and wire the island's Commands rows and task notices to open them.
3. **View:** the header and the output list, checked side by side with the web on a running and a finished command (Scripted Bench on a copied slot).

## Acceptance

- A Commands row and a task notice open the same tab, and opening it twice doesn't duplicate it.
- A running command's output appears live and follows the end. Scrolling up stops following and loads earlier output.
- Stop ends a running command, and the header shows the exit code.
- A 100,000-line output scrolls with p95 frame ≤ 16.7 ms (release build, frame stats).
