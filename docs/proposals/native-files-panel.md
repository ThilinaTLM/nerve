# Native tree view, Files panel and Git Changes panel (GPUI client)

**Status:** In progress (WP0–WP5 done) · **Labels:** feature, native, desktop-gpui, ui

> A reusable tree view for the GPUI client (`packages/desktop-gpui`), a Files panel built on it that matches the web app's and goes further, and a Git Changes panel on the same tree. Launches and other panels adopt the tree later. Nothing here changes the database. The daemon already has every operation the panels need, except restoring from trash (see Open questions).

## Problem

The GPUI client has one working side panel, Conversations. Files (left dock) and Git (right dock) are placeholders (`crates/nerve-app/src/panels/placeholders.rs`), and these two are the panels users reach for most after Conversations. The client also has no tree component, so every hierarchical panel (files, git changes, launches, repositories) would otherwise build its own.

## Current state

- **Web Files panel:** `workbench-app/src/lib/features/filesystem/`.
  - Tree and toolbar: `views/FilesPanel.svelte`.
  - Menus: `views/file-explorer-menu.ts`.
  - Loading and refresh: `state/file-explorer-actions.svelte.ts`, with 500-entry pages and "Load more…" rows.
  - Interaction: `state/files-tree-drag.svelte.ts` (drag and drop), `state/files-tree-keyboard.ts` (keys), `state/file-git-status.ts` (git decorations).
  - Live updates: `state/file-panel-refresh-queue.ts`.
- **Web Git Changes:** `workbench-app/src/lib/features/git/views/GitChangesArea.svelte`, with Staged and Unstaged groups, each a tree. It can stage, unstage and discard. It has no commit action and no flat (list) mode.
- **Web tree:** `ui-kit/src/lib/components/composites/panel/panel-tree.svelte` over pure, tested functions in `panel-tree.ts`: `buildPanelTree`, `visiblePanelTreeRows`, `adjacentPanelTreeRowId`, `typeaheadPanelTreeRowId`. Multi-select comes from `panel-selection.ts`.
- **Web limitations:**
  - The name filter only searches folders that are already loaded.
  - Long folders page behind "Load more…" rows.
  - The clipboard is in-app only.
  - Dropping a file on the composer inserts text, not a mention chip.
  - There is no undo.
  - "Open with default app" and "Show in file manager" exist only in the desktop shell.
- **Daemon:**
  - Filesystem: `filesystem.project.entries.list`, `.create`, `.move`, `.copy` and `.delete` (trash or delete); `filesystem.project.monitor.sync` and `.clear`; `filesystem.project.refresh`; `filesystem.project.paths.search`; and the notice `filesystem.project.changed`.
  - Git: `git.project.files.status.get`, `git.file.diff.get`, `git.file.stage`, `git.file.unstage`, `git.file.discard`, `git.workspace.refresh`.
  - Handlers live in `workbench-server/src/adapters/protocol/handlers/platform-method-handlers.ts` and `git-method-handlers.ts`.
- **GPUI client:**
  - **Panels:** a panel implements `Panel` (`shell/panel.rs`) and is registered in `Workspace::new` (`shell/workspace.rs`). `panels/conversations.rs` is the reference: `PanelHeader`, a search field, a virtualized `list`, and a `ContextMenu`.
  - **Native schema:** only `git.workspace.watch.sync`, `.clear`, `.snapshot.get` and the notice `git.workspace.changed` are exported to the native client (`packages/contracts/scripts/export-native-client-schema.ts`). No `filesystem.*` operations are exported.
  - **Git snapshot:** private to `shell/status_bar.rs`.
  - **Composer:** accepts dropped OS paths (`TextAreaEvent::DropPaths` → `Composer::insert_paths`). It has no public "mention this path" call; `composer::completion::path_reference` does the quoting.
  - **gpui 0.3.0 provides:**
    - `uniform_list`, with `ScrollStrategy`, `scroll_to_item_strict` and the `with_decoration` hook.
    - Drag and drop within the app: `on_drag`, `on_drag_move`, `on_drop`, `can_drop` and `drag_over`.
    - Drops of OS files (`ExternalPaths`), and file entries read from the clipboard (`ClipboardEntry::ExternalPaths`).
  - **gpui lacks:** sticky headers, indent guides, and a tree item. Zed implements these in its own `ui` crate. gpui also cannot drag files out to the OS.
- **Zed reference:**
  - `crates/project_panel/src/project_panel.rs`:
    - Visible rows are flattened per worktree (`update_visible_entries`, with single-child folder folding).
    - Selection is `selection` plus `marked_entries`.
    - Drags carry a `DraggedSelection`, and hovering a closed folder expands it after 500 ms.
    - Scrolling a row into view accounts for sticky rows.
  - `crates/git_ui/src/git_panel.rs`: `GitPanelViewMode::{Flat, Tree}`, with `logical_indices` mapping visible rows to entries.
  - `crates/ui/src/components/indent_guides.rs` and `sticky_items.rs`: indent guides and sticky headers.

## Goals

1. A tree view in `nerve-ui` that Files, Git Changes and Launches all use, with no panel-specific code inside it.
2. A Files panel that does everything in the web panel. The details are in the parity checklist below.
3. Additions the web panel lacks, phased in (WP5 and WP6):
   1. A global filter that finds files in unloaded folders.
   2. Sticky ancestor rows and indent guides.
   3. Next pages load as you scroll, with no "Load more…" rows.
   4. Chains of single-child folders fold into one row.
   5. Dropping on the composer or a conversation inserts a mention chip.
   6. An overlay of files the open conversation read or edited, and a filter for them.
   7. Copy and paste through the OS clipboard.
   8. Every action is a rebindable gpui action.
   9. Undo for create, rename, move and trash.
4. A Git Changes panel with Staged and Unstaged sections, tree and flat modes, and stage, unstage and discard.
5. File icons from the Material icon theme, the same as the web app.

## Non-goals

- A commit flow. Neither the web panel nor the daemon can commit; commits stay with the agent and the terminal.
- Branches, stashes, worktrees, sync and pull requests in the Git panel. They follow later, as in the web `GitPanel.svelte`.
- Dragging files out to the OS file manager. gpui 0.3.0 has no API for it.
- The file viewer and diff view. Opening files and diffs depends on [Native file viewer](native-file-viewer/README.md); until it lands, both open in the system's default app.
- Database changes.

## Design

```mermaid
flowchart LR
  subgraph nerve-ui
    M["tree::model (pure, no GPUI)<br/>flatten · expand · selection · typeahead · folder folding"]
    V["TreeView element<br/>uniform_list · indent guides · sticky ancestors<br/>key actions · drag and drop hooks · inline edit row"]
    M --> V
  end
  subgraph nerve-app
    F["FilesSource<br/>directory cache · monitor · fs operations · git decorations"]
    G["GitChangesSource<br/>Staged/Unstaged · tree or flat"]
    L["LaunchesSource (later)"]
  end
  F --> V
  G --> V
  L --> V
  S[("Store: git snapshot, directory cache")] --> F
  S --> G
```

### Tree model (`nerve-ui/src/components/tree/model.rs`)

The model is pure Rust with no GPUI dependency and is unit-tested, like `nerve-app/src/conversation_list.rs`. It ports the tested behaviour in `panel-tree.ts`.

- **Nodes:** the consumer supplies nodes keyed by an id `K: Clone + Eq + Hash`. Each node is a branch or a leaf, has an optional parent, and has ordered children. A branch can be marked _unloaded_; expanding it emits a `LoadChildren(K)` request and does not error.
- **Visible rows:** `visible_rows()` flattens the expanded nodes into a `Vec<TreeRow<K>>`. Each row has the id, depth, branch/leaf kind, expanded state, its position among siblings (for indent guides), and `folded: Vec<K>` for a folded chain of single-child folders. Rows are rebuilt only when the tree changes, as `conversation_list` does with its fingerprint.
- **Synthetic rows:** a node may be a section header (Git's Staged and Unstaged), a placeholder (loading, error with retry, empty), or an inline-edit row. All share the row height.
- **Selection:**
  - The state is a cursor, an anchor and a set of marked ids.
  - Click selects one row; Ctrl/Cmd+click toggles a row; Shift+click selects a range from the anchor; Ctrl+A selects all; Escape clears.
  - Collapsing a folder moves any marked descendants to that folder.
- **Navigation:** next, previous, page, first and last. Left collapses or jumps to the parent; Right expands or moves to the first child. `*` expands siblings, and Alt with expand or collapse acts recursively. Typeahead matches visible rows by name prefix and resets after 700 ms.
- **Expansion:** the set of expanded ids belongs to the consumer, which can persist it. Git Changes persists it per project and repository, as the web does.

### Tree view (`nerve-ui/src/components/tree/view.rs`)

- **List:** `uniform_list` with one fixed row height from the theme's density. Scrolling to a row is exact and never measures rows, and large trees stay cheap.
- **Scrollbar:** our `Scrollbar` gets a `ScrollableHandle` implementation for `UniformListScrollHandle`.
- **Decoration:** one `with_decoration` layer draws indent guides, highlighting the current folder's guide, and sticky ancestor rows, ported from Zed's `indent_guides.rs` and `sticky_items.rs`. Scroll-into-view leaves room for the sticky rows, as Zed's project panel does.
- **Row content:** the consumer renders it through `render_row(&TreeRow<K>, RowState, &mut Window, &mut App) -> AnyElement`. `RowState` carries selected, marked, focused, drop-target, dimmed and editing. The tree draws the indent, the disclosure, the selection and focus surfaces, and the drop highlight, using the existing `surface.*` and `element.*` tokens.
- **Events** go to the consumer: `Activate(K)`, `Secondary(K)` for double-click or Enter variants, `ContextMenu(selection, anchor)`, `LoadChildren(K)`, `SelectionChanged`, `EditCommitted(K, String)`, `EditCancelled`.
- **Drag and drop:**
  - The payload is `DraggedTreeItems<K>`: the dragged row, or the whole marked set when the dragged row is part of it, plus the tree's id. The preview shows the first row and a count.
  - The consumer answers `can_drop(target, payload) -> DropEffect` (none, move, copy or link); Alt forces copy.
  - Hovering a closed branch for 500 ms expands it. Dragging near the top or bottom edge auto-scrolls.
  - `ExternalPaths` drops are forwarded to the consumer.
- **Inline edit row:** a single-line `TextArea` placed in a row. The consumer validates it (for example, a sibling with that name already exists). Rename selects the stem without the extension.
- **Actions:** every key action is a gpui action under the `TreeView` key context, bound in `actions.rs`, so it can be rebound. Consumers add their own actions in their own context, such as `FilesPanel`.
- **Focus:** the tree is one focus stop. Arrow keys move the cursor, which is reported to assistive technology as the active row. This fixes the README gap where Tab only reaches rows that are on screen.

### Files panel (`nerve-app/src/panels/files/`)

- **Source:**
  - A directory cache keyed by project-relative path. Folders load on expand through `filesystem.project.entries.list`.
  - When the user scrolls within one screen of a folder's last loaded row, the next page loads automatically, with no "Load more…" row. Pages hold 500 entries, as on the web.
  - Collapsing a folder marks its descendants stale.
  - The cache lives in `Store`, so it survives a panel being hidden.
- **Live updates:**
  - `filesystem.project.monitor.sync` watches the root plus the expanded folders, up to the daemon's 512-folder cap.
  - `filesystem.project.changed` refreshes the listed folders; a full refresh when the notice requires one.
  - Refreshes are coalesced, and older generations are dropped, as `file-panel-refresh-queue.ts` does.
  - A degraded monitor shows a warning button with retry.
- **Rows:**
  - A Material icon, with a symlink badge where relevant.
  - Ignored, cut and pending entries are dimmed.
  - Git badges (M, A, U, D, R, `!`) come from `git.project.files.status.get`. Folders show a dot in the colour of their most important child status. The rules are ported from `file-git-status.ts`.
- **Toolbar:**
  - Go to file and filter.
  - Collapse all.
  - Refresh, with a spinner while busy.
  - A More menu with Hide ignored, Show dotfiles and Auto-reveal active file. These preferences persist in the client's settings.
- **Context menu:** matches `file-explorer-menu.ts` for a file, the project root, and a multi-selection:
  - Open, New file and New folder.
  - Rename (F2), Duplicate (Ctrl+D), Cut (Ctrl+X), Copy (Ctrl+C) and Paste (Ctrl+V).
  - Mention in conversation.
  - Open with default app and Show in file manager, which are always available here.
  - Copy path and Copy relative path.
  - Move to trash (Del), with a confirmation when several items are selected.
- **Drag and drop:**
  - Rows move or copy within the tree through `filesystem.project.entries.move` and `.copy`. Dropping on empty space targets the project root.
  - OS files dropped on a folder are copied in, keeping their folder structure, within the web's upload limits.
  - Rows can be dropped on the composer, and on a conversation row in the Conversations panel (see Mentions).
- **Mentions:** `Composer::insert_mention(path, kind)` inserts `@path ` through `path_reference`, which the existing recognizer turns into a chip. The Mention menu item, drops on the composer, and drops on a conversation (which opens it first) all use it.
- **Clipboard:**
  - Cut and Copy put the selected paths on the OS clipboard as file entries, and as text for other apps.
  - Paste accepts our own entries and file paths from the system file manager (`ClipboardEntry::ExternalPaths`).
  - Cut is a move when pasted inside the project.
- **Global filter:** typing in the filter queries `filesystem.project.paths.search` (debounced, as the composer's completion search is). The tree shows matches with their ancestors, loading folders as needed, and highlights the matched characters. Clearing the filter restores the previous expansion.
- **Agent overlay:**
  - A marker on files the open conversation read or edited, and a "Touched in this conversation" filter.
  - Built in the client from the transcript's tool-call arguments that carry paths (read, edit, write, and patch-style tools). No daemon change.
- **Undo (Ctrl+Z, panel-local):**
  - Each step is the inverse of a completed create, rename, move or copy, sent as the matching `entries.*` call.
  - A step is dropped if its target has changed since.
  - Undoing a trash depends on Open question 1.
- **Reveal:** follows the active file once the file viewer exists, and can be triggered from a transcript path link's context menu.

### Git Changes panel (`nerve-app/src/panels/git/`)

- **Data:** the git snapshot moves from `status_bar.rs` into `Store`; the status bar and the panel both read it. Per-file status comes from `git.project.files.status.get` and refreshes on `git.workspace.changed`.
- **Tree:** Staged and Unstaged are sticky section rows, each with a count and an empty state ("Working tree clean"). A header toggle switches between tree and flat modes; the flat mode shows the folder dimmed after the file name.
- **Actions:**
  - Stage, unstage and discard on a file, a folder, a section or the selection. Discard asks for confirmation.
  - Dragging from Unstaged to Staged stages, and the reverse unstages.
  - The same mention, copy-path and reveal actions as Files.
- **Open:** a file opens its diff once [Native file viewer](native-file-viewer/README.md) has a diff tab, and opens in the default app until then.

### Icons

- **Generation:** a build step in `nerve-ui` (or a checked-in generator script) reads the `material-icon-theme` npm package the web app already depends on (`workbench-app/vite-material-icon-theme.ts`). It emits a Rust table of file names, extensions and folder names mapped to icon ids, and copies the SVGs into the asset bundle.
- **Lookup:** `file_icon(name, is_dir, expanded) -> SharedString` uses the same precedence as `material-file-icon-resolver.ts`. Icons are drawn with gpui's `svg()` and keep their own colours.
- **Size:** the full set is about 1,000 SVGs. WP3 measures the binary-size cost and, if it is too large, drops icons that are never referenced.

## Contract additions

Add these to `packages/contracts/scripts/export-native-client-schema.ts`, then regenerate `nerve-contracts`:

- **Filesystem operations:** `filesystem.project.entries.list`, `.create`, `.move`, `.copy` and `.delete`; `filesystem.project.monitor.sync` and `.clear`; `filesystem.project.refresh`; `filesystem.project.paths.search`.
- **Filesystem notice:** `filesystem.project.changed`.
- **Git:** `git.project.files.status.get`, `git.workspace.refresh`, `git.file.stage`, `git.file.unstage`, `git.file.discard`, `git.file.diff.get` (for the later diff tab).

No daemon or database changes, except possibly Open question 1.

## Work breakdown

1. **WP0 Plumbing:** the contract exports above; typed calls in `Store`; the git snapshot moves into `Store`.
2. **WP1 Tree model:** `tree::model` with unit tests for flattening, folder folding, selection (click, toggle and range), navigation and typeahead.
3. **WP2 Tree view:**
   - `uniform_list` rendering, the `Scrollbar` handle, key actions and focus.
   - The context-menu hook and the inline edit row.
   - A dev preview with 100,000 rows.
4. **WP3 Files panel, read-only:**
   - The source, live updates, icons, git decorations, the toolbar and preferences.
   - Menu actions that don't change files: Mention, Copy path, Open with default app, Show in file manager.
   - Next pages loading on scroll.
5. **WP4 Files panel, changing files:**
   - Inline create and rename; cut, copy, paste and duplicate; trash and delete with confirmation.
   - Drag and drop within the tree; drops of OS files; drops on the composer and on conversations; the OS clipboard.
6. **WP5 Git Changes panel:** sections, tree and flat modes, stage, unstage and discard, drag to stage.
7. **WP6 Additions:**
   - Indent guides and sticky ancestor rows (decoration).
   - Global filter, folder folding, agent overlay, undo.
8. **WP7 Launches:** move the launches list onto the tree, with launches as branches and their processes and logs as children.

WP3 to WP5 build on WP1 and WP2. WP5 can run in parallel with WP4 once WP2 is done. Opening files and diffs in tabs comes with [Native file viewer](native-file-viewer/README.md).

## Acceptance

- The Files panel offers every item in the web panel's menus and toolbar, as listed in Design.
- A folder with 50,000 entries opens, and scrolling it holds p95 frame time at or below 16.7 ms.
- Ctrl/Shift multi-select, keyboard navigation and typeahead work without a mouse, and all their actions can be rebound.
- Files created, renamed or deleted outside Nerve appear in an expanded folder within the monitor's latency.
- Dragging rows onto the composer inserts mention chips. OS files dropped on a folder are copied in.
- Cut and Copy in the panel paste into the system file manager, and files copied there paste into the panel.
- The filter finds a file in a folder that was never expanded.
- Git Changes shows Staged and Unstaged in tree and flat modes; stage, unstage and discard work on a file, a folder and a selection.
- Files, Git Changes and Launches use the tree, and the tree contains no code specific to any of them.

## Open questions

1. **Undoing a trash.** Restoring from the OS trash needs a daemon operation that doesn't exist yet. Options: add `filesystem.project.entries.restore` (a contract and daemon addition, no database change), or leave trash out of undo.
2. **Clipboard file entries on Linux.** gpui reads `ClipboardEntry::ExternalPaths`, but it is unverified whether gpui 0.3.0 _writes_ file entries (`text/uri-list` / `x-special/gnome-copied-files`) on X11 and Wayland. WP4 starts with a proof of concept; if writing is not supported, Copy writes paths as text only.
3. **Icon set size.** Whether the full Material set is acceptable in the binary (WP3 measures it).
4. **Where the agent overlay's data comes from.** Deriving touched files from tool-call arguments covers built-in tools. Extension tools that edit files may need to declare their path arguments.
