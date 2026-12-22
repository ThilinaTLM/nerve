# Native Files panel: undo, agent marks and compact folders (GPUI client)

**Status:** Proposed · **Labels:** feature, files, native, desktop-gpui

> Three additions to the Files panel of the GPUI client (`packages/desktop-gpui`): undo for file operations, marks on files the agent is working on, and one row for chains of single-child folders. Nothing here changes the daemon or the database.

## Problem

A wrong drag or rename has to be reversed by hand. While an agent works, the tree does not show which files it is touching. Deep package layouts (`src/main/java/...`) take one row and one click per level.

## Current state

- **Web undo** (`workbench-app/src/lib/features/filesystem/state/file-explorer-operations.svelte.ts`): only moves and renames offer Undo, once, from the Activity entry, as the inverse moves. Copy, duplicate and **move to trash have no undo**. The web app has no agent marks and no folder folding (none found in its filesystem feature).
- **Daemon** (`workbench-server/src/domains/filesystem/`):
  - `project-entry-mutations.ts`: move and copy refuse an existing target (409 `PROJECT_ENTRY_EXISTS`). They take no "unchanged since" condition. Listings carry name, path, kind and symlink flag only, so a client cannot tell whether a file was replaced.
  - `os-trash.ts`: `gio trash` (or the freedesktop trash folder) on Linux, Finder on macOS, the Recycle Bin on Windows. The reply lists only the removed paths. There is no restore operation.
- **GPUI client** (`nerve-app/src/panels/files/`):
  - `ops.rs` `run_pairs` sees every completed move and copy.
  - `nerve-ui/src/components/tree/model.rs` already folds chains (`set_fold_single_children`) and `row.rs` draws them as `a / b / c`. The panel never turns it on.
  - The open conversation's transcript has each tool call's arguments, including `path` (`views/transcript/tools/presentation/arguments.rs`).

## Goals

1. Ctrl/Cmd+Z in the tree reverses the last move, rename, copy or duplicate.
2. **Undo never overwrites or permanently deletes anything.**
3. The user sees which files the open conversation is reading or has changed.
4. A chain of single-child folders is one row and opens with one click.

## Non-goals

- Redo, and undo after restarting the app.
- Undoing a move to trash, as on the web: the daemon has no restore operation, and the user decided against adding one. The file can be restored from the system trash.
- Undoing new files or folders, files copied in from outside the project, or changes made by agents or other programs.
- Git-based file recovery (the Git panel has discard).

## Design

### Undo

- A panel-local stack per project, at most 20 steps, kept in memory. One user action is one step, however many files it moved.
- Ctrl/Cmd+Z works when the tree has focus; while renaming it undoes text as usual. The message after an operation also offers an **Undo** button. There is no toast and no Activity record.

| Operation                                | Undo                   |
| ---------------------------------------- | ---------------------- |
| Move, rename, cut and paste, drag        | Move back              |
| Copy, duplicate, paste a copy, drag-copy | Move the copy to trash |

- **Checks before undoing:** each source must still exist with the same kind, and each destination of a move back must be free. Otherwise nothing happens, the step is dropped and the message says why.
- **Newer work:** moving back carries later edits with the file. Undoing a copy uses the trash, so edits made to the copy stay recoverable; if the daemon cannot trash, the undo fails rather than deleting. A copy with unsaved changes in an open tab asks first, as trash does now.
- **Limits:** a file that was deleted and recreated under the same name looks unchanged and is moved, not lost. The daemon checks the target and then renames, so a file created in that instant could be replaced; this is the same as for any move today.
- A partly failed undo stops and keeps the rest of the step.

### Agent marks

- Built in the client from the open conversation's `read`, `edit` and `write` calls; paths outside the project are ignored.
  - **Working:** a call on the file is running.
  - **Changed:** an `edit` or `write` succeeded in this conversation.
- A small icon at the row's end, next to the Git letter, with a tooltip and an accessible label. A collapsed folder shows that something below it is marked.
- Files changed by `bash` or `python_exec` are not marked; Git status still shows them.
- Marks update only the affected rows.

### Compact folders

- Turn folding on. Expanding a folder whose only child is a folder expands that child too, loading it, up to 16 levels.
- Menus, drops and rename act on the innermost folder.
- **Compact folders** in the panel's More menu turns it off, which is how to reach an outer folder.

## Contract additions

None.

## Work breakdown

1. **Undo of moves and copies:** the stack and checks as a pure module with tests, then the key and button.
2. **Compact folders:** auto-expansion, the preference, tests in the tree model.
3. **Agent marks:** collecting paths from the transcript (tested), then row marks.

## Acceptance

- Undo after a multi-file drag puts every file back.
- With a new file at the old path, undo refuses and both files are intact.
- Undo after duplicate leaves the duplicate in the system trash.
- While the agent edits a file, its row shows it; the folder shows it when collapsed.
- `a/b/c` with single children appears and opens as one row; turning the preference off restores three rows.

## Open questions

1. **Marks for other conversations too?** Only the open conversation streams to the client, so other agents working in the same project are not shown (sub-agent calls: not checked). Showing all of them needs the daemon to publish touched paths. **Recommendation:** open conversation only.
2. **Compact folders on by default?** The web app does not fold. **Recommendation:** on, as most code editors do.
