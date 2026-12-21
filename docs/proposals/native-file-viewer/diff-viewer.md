# Diff viewer

Part of [Native file viewer, editor and previews](README.md). Controls follow [Floating chrome](floating-chrome.md).

## Current state

`nerve-app/src/diff_view/` (`DiffView`) is a read-only diff of two texts. Git Changes (`git.file.diff.get` → `GitDiffPane` in a center tab) and the PR Files tab (`github.pr.file.diff.get`) feed it. It already does:

- line diffs (`similar`);
- unified and split layouts, remembered;
- folded unchanged stretches that expand on click;
- previous and next change.

What it lacks against the new editor:

- **Highlighting:** colours come from the transcript highlighter, with its 8,000-character and 160-line budget, so most real files show no syntax colours.
- **Chrome:** its toolbar is a full-width bordered row.
- **Rows:** they don't share the editor's gutter, font, line height or selection.
- **Missing features:** word-level change highlights, text selection, find, and a way to edit.

## Design

One diff viewer, the upgraded `DiffView`, serves three places:

| Source                                                                   | Original                                        | Modified                |
| ------------------------------------------------------------------------ | ----------------------------------------------- | ----------------------- |
| Git Changes panel (`GitDiffPane`)                                        | Git `HEAD` (or index)                           | working tree            |
| PR Files tab                                                             | PR base                                         | PR head                 |
| File tab, **Changes** (More menu)                                        | Git `HEAD` or index (the existing Git diff tab) | working tree on disk    |
| File tab, conflict **Compare** (`Tab::Compare`, not restored on restart) | the file on disk                                | the current draft, live |

### Changes

- **Highlighting:** both sides use the editor's incremental highlighter (`code_syntax.rs`), parsed once per text and with no budget. Spans map onto diff rows by line.
- **Look:**
  - the editor's mono font, line height and gutter style;
  - old and new line numbers;
  - status tints from the theme (`success`/`destructive` at the diff alpha);
  - the active row highlight.
- **Word diffs:** changed lines paired by `similar` get inline character-range tints (`similar::TextDiff::from_chars` per pair, limited to lines under 1,000 characters).
- **Chrome:** the full-width toolbar goes. `top_end` holds previous and next change, Unified/Split, Open file, Find, and a More menu (Expand all unchanged). The same actions are in the right-click menu, with Copy for the selected text. There is no top-start bar: the path is in the tab tooltip and the diff stats are gone. Rows have a fixed height in a `uniform_list`, so there is no wrap; long lines scroll horizontally in a later change.
- **Selection and copy:** rows register with `nerve_ui::selection`, one row per diff row. Copy gives the selected lines of the side under the pointer, without +/− markers.
- **Find:** the find `FloatingPanel` from the editor, searching the modified side (or both, as an option).
- **Open file:** opens the file tab at the line of the change under the cursor.
- **Live:**
  - `GitDiffPane` keeps reloading on `filesystem.project.changed`.
  - The Compare tab follows the draft as you type. Changes shows saved content, which auto save keeps current.

### Editing

Editing inside the diff (CodeMirror's merge view) is not in this round. Aligning two `gpui-base` editors row by row needs padding blocks that the engine doesn't expose. "Open file" and the file tab's Changes toggle cover editing. If users ask for it, an editable modified side is the follow-up: the engine's display map and the row alignment from `model.rs`.

## Work

This is part of WP1. The floating chrome migration and the highlighting switch land together, then word diffs, selection, find, Open file and the file tab's Changes view.
