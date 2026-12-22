# Conversation History view (GPUI client)

**Status:** Proposed · **Labels:** feature, conversations, native, desktop-gpui

> The web's History view in the GPUI client: the conversation's branches as a list with a graph, where the user can find a message, return to an earlier branch, rewind, fork or edit and resend. No daemon or database change.

## Problem

Rewind, Fork from here and Edit message work from the transcript's message menu, so the native client can create branches. It cannot show them: after a rewind the later messages leave the transcript and there is no way back to them without the web app.

## Current state

- **Web** (`packages/workbench-app/src/lib/features/conversations/`):
  - `views/ConversationHistoryView.svelte`: the list, search, **Messages** / **All steps**, row actions and keys;
  - `views/history-tree.ts`: one node per message or reply, with tool calls and notices folded into the reply (tests in `history-tree.test.ts`);
  - `views/history-rows.ts`: rows, lanes, folded side branches, search (tests in `history-rows.test.ts`);
  - `views/history-graph.ts` and `history-icons.ts`: how each event reads;
  - `state/core-conversation-store.svelte.ts` (`loadHistoryTree`) and `app/composition/conversations/ConversationHistoryHost.svelte`: loads every branch when the view opens.
- **Opening it:** a composer toolbar button, **History** in the context menu, and Ctrl/Cmd+Shift+H (`application/commands/command-registry.ts`). It replaces the transcript of that tab.
- **Daemon:** `conversation.getEventsSince` returns every stored event, all branches, 100 per page with a size limit (`conversation-core/src/storage/conversation-event.repository.ts`). `conversation.selectHead` moves the current point, `conversation.fork` copies a path. `conversation.getTree` also exists but has only one-line previews; the web view does not build from it.
- **Native export:** `getEventsSince`, `selectHead` and `fork` are there.
- **GPUI client:**
  - `hub.rs`: `select_head`, `submit_edit`, `fork` and `rewind_locked`. Loading a conversation fetches only the current path (`conversation.getHistory`).
  - `views/transcript/menu.rs`: Rewind to here, Fork from here; `views/composer/edit.rs`: editing a sent message.
  - `views/transcript/scroll.rs`: the transcript's scroll control, which has no "show this message" call yet.
  - `transcript/` already turns events into rows, with tool names and icons in `views/transcript/tools/`.

## Goals

1. See every branch of a conversation, with the current path marked.
2. Return to any branch, rewind, fork or edit and resend from a row, with the web's rules about when each is allowed.
3. Search all messages, on the current path or not.
4. Work fully from the keyboard.

## Non-goals

- Comparing branches, naming them or deleting one.
- History or search across conversations.
- The web's mobile layout.

## Design

### Placement

History replaces the transcript inside the conversation tab, with the composer staying below, as on the web. It opens from a toolbar button, the context menu and Ctrl/Cmd+Shift+H, and closes with Escape, the same button, or after a rewind. Each tab remembers nothing: it opens at the current message, centred.

### Loading

On open, the client pages through `getEventsSince` from zero and keeps the events for as long as the view is open; events that arrive meanwhile are merged by id. The list shows "Loading history…" until the first page, then fills in. Building the tree happens off the UI thread for large conversations. A failed page leaves what loaded and offers Retry.

### Rows

A Rust port of `history-tree.ts`, `history-rows.ts` and the classification in `history-graph.ts`, with their tests; labels and icons reuse the native tool presentation so a tool reads the same in both views.

- The current path stays in the first lane; side branches sit beside it. Long side branches fold into "Side branch · n".
- The selected row grows to show more of the message and its actions.
- **Messages** (default) groups a turn; **All steps** lists each message.
- The list is virtual; the lanes are painted per row.

### Actions

| Action                                                | Offered on                                      | Key   |
| ----------------------------------------------------- | ----------------------------------------------- | ----- |
| Rewind here / Switch to this branch / Rewind to start | replies and the start, except the current point | Enter |
| Fork here                                             | replies                                         | —     |
| Edit & resend                                         | the user's messages                             | E     |
| Show in conversation                                  | rows on the current path                        | —     |

- Rewind, fork and edit are disabled while anything runs, with the reason shown; browsing stays possible.
- A sub-agent's History is read-only.
- The rewind tooltip says how many later messages stay as a side branch and that workspace files are not changed.
- Arrows, Home, End, C (current), Right (unfold), and Enter / Shift+Enter in the search field step through matches.

### Differences from the web

- Rows change height at once; no grow animation.
- The shortcut is bound here; [native-keyboard-and-composer.md](native-keyboard-and-composer.md) may own the list of bindings.
- Show in conversation needs a reveal call on the transcript's scroll control, which the port adds.

## Contract additions

None.

## Work breakdown

1. **Model:** the tree and row ports with tests, and loading all events.
2. **Browse:** the view with lanes, search, both detail levels, folding and keys, opened from the three places.
3. **Actions:** rewind, switch, fork, edit and resend on the existing commands, locking and read-only, then Show in conversation.

## Acceptance

- After rewinding and sending a new message, both branches show and switching back restores the earlier transcript.
- The same conversation gives the same rows and lanes as the web, checked with the ported tests and one real conversation side by side.
- While a run is active, actions are disabled and browsing works.
- A conversation with thousands of events opens without blocking input and scrolls smoothly.

## Open questions

- **Loading cost.** A very long conversation takes many 100-event pages with full tool output, as on the web. A lighter tree operation would need a daemon change. **Recommendation:** ship with paging, measure on a real long conversation, and change the daemon only if opening is slow.
