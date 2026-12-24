# Conversation History (GPUI client)

**Status:** Implemented · **Labels:** feature, conversations, native, nerve-gpui

> A conversation's branches as a graph in a centre tab: one card per message with its reply, read from the top down. From a card the user goes to a message, returns to another branch, continues from an earlier point, edits and resends, or forks.

## Problem

Rewind, Fork from here and Edit message already create branches in the native client, but it could not show them. After a rewind the later messages left the transcript, and only the web app led back to them.

Branches are few: of 558 top-level conversations measured, 81 had any, and 62 of those had one fork. The design therefore shows the shape of the branches first and keeps long unbranched stretches folded. It is not a port of the web's History list.

## Design

### Where it opens

A tab of its own, next to the conversation's tab, titled `History: <conversation>`. There is one per conversation; opening it again focuses it. It closes with the conversation and is not restored after a restart. Ways in:

- the History button in the composer, with the number of branches when there are several;
- Ctrl+Shift+H (⇧⌘H), which also goes back to the conversation;
- "2 other branches" under a message that has other versions;
- "Show graph" in the strip after a rewind to a point with several branches.

Going to a message, switching, continuing and editing return to the conversation tab. The History tab stays open.

### The graph

- A card is one message of the user with the last reply before their next message. Tool calls and notices in between belong to the card.
- The longest branch runs straight down. What splits off takes the nearest free column on either side. The layout depends only on the tree, so switching moves nothing.
- The current branch is highlighted, and the card the conversation is at stands out. While the agent works it says so.
- Three or more messages in a row without a fork fold into "7 more"; a click opens them.
- If the first message was edited, the versions stand side by side at the top.
- The graph opens fitted when the text stays readable, or else at 100% around the current card.

### Cards

A click opens a card with a height animation and pushes the rows below it down, so nothing is covered. An open card shows more text at a readable size, its age, the number of tool calls and the actions as buttons. A right-click or long press offers the same actions as a menu.

| Action                                | Lands on                                                 | Locked while anything runs |
| ------------------------------------- | -------------------------------------------------------- | -------------------------- |
| Go to message / Switch to this branch | the message, at the end the branch was left at           | only switching             |
| Continue from here                    | the last reply or tool result of the card                | yes                        |
| Edit and resend                       | the composer; sending starts a branch before the message | yes                        |
| Fork into a new conversation          | the same point as Continue                               | yes                        |

The menu also has Expand/Collapse and Copy message.

### Moving around

Drag or scroll pans, Ctrl+scroll zooms, and the floating zoom bar is the one of the image previews. Arrows select, Space opens a card, Enter goes to the message, Shift+F10 opens the menu, Escape closes; `+`, `-`, `0` and `1` zoom.

### In the conversation

A strip above the composer gives the way back, until the next message is sent:

- after a rewind, "3 messages set aside" with **Restore**, or "2 branches continue from here" with **Show graph**;
- after a switch, "Switched branch · Project files did not change" with **Switch back**.

### Not included

- Message search.
- Comparing, naming or deleting branches.
- History of a sub-agent's conversation.

## Data

`conversation.getTree` returns every branch in one response. Its nodes carry `text` (the user's message as written, or the agent's text without thinking) and `toolCalls` instead of the former 120-character `preview`, which nothing displayed. The fields are read in SQL, so tool output is never parsed. There is no database change.

Measured on the same conversations: text is 7 KB at the median, 123 KB at p99 and 377 KB at most; the largest conversation (4,546 events) takes about 40 ms.

The client loads the tree with the conversation, again when the user sends a message, and at most once a second while the tab is on screen and a run writes new events.

## Code

- `nerve-app/src/branches.rs`: events to cards, and where each action lands (pure, tested).
- `nerve-app/src/views/history/`: `layout.rs` (pure, tested), `camera.rs`, `graph.rs`, and the pane in `mod.rs`.
- `nerve-app/src/views/composer/branches.rs`: the button and the strip.
- `conversation-core/src/storage/conversation-event.repository.ts`: `treeNodes`.
