# Native scratch notes (GPUI client)

**Status:** Accepted · **Labels:** feature, notes, native, nerve-gpui

> The Scratch Notes panel in the GPUI client (`packages/nerve-gpui`): the web app's per-project notes, with saving as you type and no silent loss when two clients edit one note. No daemon or database change.

## Problem

The Scratch Notes dock slot says "Coming soon", so notes taken in the web app cannot be read or written here.

## Current state

- **Storage:** the daemon's SQLite table `scratch_note` (`conversation-core/src/storage/scratch-note.repository.ts`), newest change first per project.
- **Operations:** `scratchNote.list`, `.create`, `.update` and `.delete`, and the event `scratchNote.changed`, which carries only the project id (`contracts/src/domains/scratch-notes/`, service `workbench-server/src/core-host/scratch-note.service.ts`). New notes are "Untitled note"; titles are at most 200 characters.
- **Concurrent edits: last write wins.** `update` takes a title or content and no revision, so the later save replaces the earlier one without notice.
- **Web** (`workbench-app/src/lib/features/scratch-notes/`):
  - `state/scratch-notes-state.svelte.ts`: 700 ms save debounce, one save at a time per note (`keyed-serial-queue.ts`), reload on the event and on reconnect. An unsaved draft survives a reload and is then saved **over** the other client's change.
  - `views/NotesPanel.svelte` and `ScratchNoteCard.svelte`: cards with an auto-growing text area, rename by double click, "Saving…" and "Save failed", confirmation before deleting a note with content, loading, error and empty states.
- **GPUI client:** `NotesPanel` is a placeholder in the right dock (`panels/placeholders.rs`). The operations and event are not exported. `TextArea` handles multi-line editing. There is no existing state module for notes.

## Goals

1. List, add, edit and delete the selected project's notes, as on the web.
2. Text is saved without a Save button and is not lost on project switch, hiding the dock or quitting.
3. A change from another client never overwrites, and is never overwritten by, unsaved typing without the user choosing.

## Non-goals

- Markdown rendering, search, reordering or notes outside a project.
- Merging two versions of a note.
- Agents reading or writing notes.
- Showing or editing titles. The web app keeps them.

## Design

- **Notes model:** one entity per window, keyed by project, outside the panel. It owns the list, drafts, the debounce and one save at a time per note (`nerve-ui` / `nerve-client` helpers where they fit). It reloads on `scratchNote.changed` and on reconnect.
- **Panel:** a "Notes" header with a count and an add button, then scrolling cards (see Layout). Only the text area of a changed note re-renders. Spell checking is not offered.
- **Editing conflicts** (different from the web): when a reload shows that a note's stored text changed while it has an unsaved draft, autosave for that note stops and the card says "Changed elsewhere" with **Keep mine** (save the draft) and **Use theirs** (drop it). A note without a draft just updates. A note deleted elsewhere with a draft offers **Save as new note**.
- **Remaining window:** a change that lands while a save is already on its way is still replaced. See Open question 1.
- **Saving:** also on focus loss. Quitting or closing the window flushes drafts first; if the daemon is unreachable or a conflict is open, it asks before discarding, like unsaved files (`shell/workspace.rs`).
- **Failures:** the draft stays in the card, "Save failed" shows, and it is retried after reconnect.

### Layout

Chosen by the user from clickable mocks: cards without titles. A note is only its text, and its first line does the job of a title.

- **Card:** bordered, on the card surface, 8px apart, as high as its text; an empty note is one line high with the placeholder "Jot down notes for this project…". A click anywhere on the card puts the cursor in the text.
- **Adding:** the new note goes to the top, empty and focused.
- **Order:** newest note first, by `createdAt`, sorted in the client. The daemon's order (most recently changed first) would move a card to the top while the user types in it. Rearranging is left out: it needs a stored position.
- **Corner of the card**, beside the first line: the delete button, shown on hover or keyboard focus and always on a phone. While the note saves, a small spinner takes its place. A saved note shows nothing.
- **Deleting:** a note with text asks "Delete this note?" and quotes its first non-empty line; an empty one is deleted at once.
- **Notices** are a callout above the text, with their buttons below the message because the dock is narrow: "Not saved" (Try again), "This note changed elsewhere" (Keep mine, Use theirs), "This note was deleted elsewhere" (Save as new note, Discard).
- **No notes:** a centred "No notes yet" with a New note button.
- **Selecting text:** two, three and four clicks select the word, sentence and paragraph, and dragging on extends by the same unit. This is built, in the shared `TextArea`.
- **Titles stay stored and are not shown**, including names given in the web app. A note created here gets the daemon's default, "Untitled note", and saving here never changes a title.

Rejected: cards with a title (a row per note for a label the first line already gives), a list that opens one note at full height (an extra click, and one note at a time) and an accordion (hides the other notes).

## Contract additions

Export the four `scratchNote.*` operations and `scratchNote.changed` in `packages/contracts/scripts/export-native-client-schema.ts`, then regenerate `nerve-contracts`.

## Work breakdown

1. **Model:** exports, state and save queue with tests (debounce, reload with a draft, conflict, delete). Confirm here that the client receives the project event without subscribing to anything (not checked).
2. **Panel:** replace the placeholder; all states and the delete confirmation.
3. **Lifecycle:** flush on focus loss, project switch and quit; retry after reconnect.

## Acceptance

- A note typed here appears in the web app, and the other way round.
- Editing the same note in both while the native draft is unsaved shows the choice; neither text disappears before the user picks.
- Quitting right after typing keeps the text.
- With the daemon stopped, typing stays on screen and saves once it is back.

## Open questions

1. **Should the daemon reject stale saves?** An optional "expected last-changed time" on `scratchNote.update` would close the remaining window and could protect the web app too. It changes the daemon and contract, not the database. **Alternative:** the client-side choice above only. **Recommendation:** ship without it; two people editing one scratch note within the same second is unlikely.
