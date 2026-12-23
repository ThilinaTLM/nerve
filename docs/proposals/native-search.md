# Native search in files and go to file (GPUI client)

**Status:** Proposed · **Labels:** feature, search, native, desktop-gpui

> The Search panel and a "Go to file" dialog in the GPUI client (`packages/desktop-gpui`), matching the web app. Both use searches the daemon already has. Nothing here changes the daemon or the database.

## Problem

The Search dock slot says "Coming soon", and there is no way to open a file by name. To find code, the user expands folders one by one; the Files filter only sees folders already loaded.

## Current state

- **Web search in files** (`workbench-app/src/lib/features/filesystem/search/`, host `app/composition/panels/SearchWorkbenchPanel.svelte`):
  - `ContentSearchPanel.svelte`: query field; toggles for regex, match case, whole word and ignored files; include and exclude globs; results grouped by file in a tree.
  - `content-search-controller.svelte.ts`: 300 ms debounce, Enter searches at once, at most 1000 results, late responses are discarded.
  - `content-search-results.ts` (row building, preview trimming, glob list) and `content-search-error.ts` (invalid pattern and column), both with tests.
  - Ctrl/Cmd+Shift+F opens the panel, prefilled with the selected text if it is one line of at most 200 characters (`app/providers/WorkbenchProvider.svelte`).
- **Web go to file** (`features/filesystem/quick-open/`, host `app/composition/dialogs/QuickOpenHost.svelte`):
  - `quick-open-controller.svelte.ts`: 90 ms debounce, 50 files, retries every 900 ms (up to 20 times) while the index is still building.
  - `quick-open-query.ts` (with tests): `path:line` suffix, matched-character highlighting, recent files.
  - `QuickOpenDialog.svelte`: open files as "Recent files" when the query is empty; Enter opens, Alt+Enter shows the file in Files.
- **Daemon:** `filesystem.project.paths.search` (`workbench-server/src/domains/filesystem/project-path-index.ts`) and `filesystem.project.content.search` (same file; engine in `packages/native/native/src/files/content.rs`). Content search stops after 10 s and reports `truncated`, and skips files over 10 MiB. A client cannot cancel a running search.
- **GPUI client:**
  - `filesystem.project.paths.search` is exported, and `FilesModel::search_paths` (`nerve-app/src/files/mod.rs`) wraps it; nothing calls it yet.
  - `filesystem.project.content.search` is **not** exported.
  - `SearchPanel` is a placeholder (`panels/placeholders.rs`), already in the left dock.
  - `Hub::open_file(path, line)` opens a tab at a line. `TreeView` and `Picker` (`nerve-ui`) exist; `Picker` filters its own rows from the query.
- **Project-wide Files filter:** the web app does not have one. Its filter says "Filter loaded files" and behaves like the native one.

## Goals

1. Search in files with the web's options, limits and result layout.
2. Go to file from the keyboard, with recent files, `:line` and reveal in Files.
3. Typing stays responsive in a large project.

## Non-goals

- Replace in files.
- Searching conversations (the Conversations panel does that).
- Saved searches or search history.
- Daemon changes, including cancelling a search.

## Design

- **Search model:** one entity per window holding the query, options, request number and response, owned outside the panel so it survives hiding the dock. Switching project reruns the query. Ports of the two web helper modules are pure Rust with their tests.
- **Panel:** header with the include/exclude and clear buttons, query field with the four toggles, then a `TreeView`: file rows (icon, name, dimmed folder, match count) and match rows (highlighted monospace text, line number). A status line shows the counts, "searching" and "results limited". Enter or a click opens the file at the line as a preview tab; a double click keeps it.
  - `Hub::open_file_preview` takes no line today; it gains one.
- **One search in flight:** because a search cannot be cancelled, the model waits for the running one before sending the newest query. This is a deliberate difference from the web: it avoids stacking 10 s searches on the daemon.
- **Invalid pattern:** shown under the field, with the column, and the old results are cleared.
- **Go to file:** a centred modal with a `Picker` over server results. `Picker` gains an option to show the rows it is given without filtering them again (the daemon's fuzzy matches would otherwise be dropped).
- **Keys:** Ctrl/Cmd+P opens go to file; Ctrl/Cmd+Shift+F opens the panel with the selection as the query. Both work from text fields and the file editor. On Linux, fcitx5 uses Ctrl+Shift+F to switch Simplified and Traditional Chinese while a Chinese input method is active and takes the key first; the rail tab still opens the panel.
- **No project selected:** the panel and the dialog say "Select a project".

## Contract additions

Export `filesystem.project.content.search` in `packages/contracts/scripts/export-native-client-schema.ts`, then regenerate `nerve-contracts`.

## Work breakdown

1. **Go to file:** the query helpers with tests, the `Picker` option, the dialog, the shortcut, and About › Shortcuts.
2. **Search panel:** the export, the model and helpers with tests, the tree, preview opening at a line.
3. **Project-wide Files filter** (only if Open question 1 is accepted).

## Acceptance

- `abc:42` in go to file opens the matching file at line 42; Alt+Enter reveals it in Files.
- A query with regex, case and glob options returns the same files and counts as the web app on the same project.
- An invalid regex shows its message and column.
- Results from an older query or another project never replace newer ones.
- The panel keeps its query and results when the dock is hidden and shown.

## Open questions

1. **Should the Files filter search the whole project?** It would be better than the web app: matches from unopened folders appear in the tree with their parents. It needs folders loaded on demand and the old expansion restored afterwards. **Recommendation:** not now. Go to file covers finding by name; revisit if the filter is still missed.
