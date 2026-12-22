# Native scratch notes (GPUI client)

**Status:** Proposed · **Labels:** feature, notes, native, desktop-gpui

> The Scratch Notes panel in the GPUI client (`packages/desktop-gpui`): the web app's per-project notes, with saving as you type and no silent loss when two clients edit one note. No daemon or database change.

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

1. List, add, rename, edit and delete the selected project's notes, as on the web.
2. Text is saved without a Save button and is not lost on project switch, hiding the dock or quitting.
3. A change from another client never overwrites, and is never overwritten by, unsaved typing without the user choosing.

## Non-goals

- Markdown rendering, search, reordering or notes outside a project.
- Merging two versions of a note.
- Agents reading or writing notes.

## Design

- **Notes model:** one entity per window, keyed by project, outside the panel. It owns the list, drafts, the debounce and one save at a time per note (`nerve-ui` / `nerve-client` helpers where they fit). It reloads on `scratchNote.changed` and on reconnect.
- **Panel:** a "Notes" header with a count and an add button, then scrolling cards. Each card has the title, its save state, delete, and a `TextArea` that grows with its text. Only the text area of a changed note re-renders. Spell checking is not offered.
- **Editing conflicts** (different from the web): when a reload shows that a note's stored text changed while it has an unsaved draft, autosave for that note stops and the card says "Changed elsewhere" with **Keep mine** (save the draft) and **Use theirs** (drop it). A note without a draft just updates. A note deleted elsewhere with a draft offers **Save as new note**.
- **Remaining window:** a change that lands while a save is already on its way is still replaced. See Open question 1.
- **Saving:** also on focus loss. Quitting or closing the window flushes drafts first; if the daemon is unreachable or a conflict is open, it asks before discarding, like unsaved files (`shell/workspace.rs`).
- **Failures:** the draft stays in the card, "Save failed" shows, and it is retried after reconnect.

## Contract additions

Export the four `scratchNote.*` operations and `scratchNote.changed` in `packages/contracts/scripts/export-native-client-schema.ts`, then regenerate `nerve-contracts`.

## Work breakdown

1. **Model:** exports, state and save queue with tests (debounce, reload with a draft, conflict, delete). Confirm here that the client receives the project event without subscribing to anything (not checked).
2. **Panel:** replace the placeholder; all states, rename and delete confirmation.
3. **Lifecycle:** flush on focus loss, project switch and quit; retry after reconnect.

## Acceptance

- A note typed here appears in the web app, and the other way round.
- Editing the same note in both while the native draft is unsaved shows the choice; neither text disappears before the user picks.
- Quitting right after typing keeps the text.
- With the daemon stopped, typing stays on screen and saves once it is back.

## Open questions

1. **Should the daemon reject stale saves?** An optional "expected last-changed time" on `scratchNote.update` would close the remaining window and could protect the web app too. It changes the daemon and contract, not the database. **Alternative:** the client-side choice above only. **Recommendation:** ship without it; two people editing one scratch note within the same second is unlikely.
