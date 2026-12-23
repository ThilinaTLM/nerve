# Keyboard access in the native transcript (GPUI client)

**Status:** Proposed · **Labels:** feature, accessibility, keyboard, native, desktop-gpui

> Make every control of the transcript of the GPUI client (`packages/desktop-gpui`) reachable and visible from the keyboard. No daemon or database change.

## Problem

The transcript is a virtual list, so only painted rows have tab stops. Tab stops working at the edge of the screen, a control that is partly hidden stays hidden when it takes focus, and a file path in a tool header can only be clicked.

## Current state

Paths are under `packages/desktop-gpui/crates/nerve-app/src/views/transcript/`.

- `mod.rs` builds a `gpui::ListState` and updates it with `splice`, so the list knows no focus handles. The transcript itself is a tab stop; Page Up/Down, arrows, Home and End scroll it (`scroll.rs`).
- Tool headers (`tools/card.rs`), folds (`fold.rs`), thoughts (`messages.rs`) and card buttons have `tab_index(0)`. A path or URL in a header is an `OpenTarget` handled by a click on part of the text.
- GPUI 0.3.0 (checked in the crate source, 2026-12-23): `ListState::splice_focusable` keeps rendering a focused row that has scrolled away, and `scroll_to_reveal_item` scrolls to a whole row. Tab order comes from the elements of the last painted frame. No inline text range can take focus.
- The web app gets all of this from the browser.

## Goals

1. Tab and Shift+Tab walk every control of the transcript in reading order, scrolling as needed.
2. A focused control is fully visible, and stays focused when the user scrolls away.
3. Everything a click on a tool header opens can be opened from the keyboard.

## Non-goals

- Roving row selection (arrow keys moving between messages); Alt+Up/Down already steps through messages.
- Painting all rows, or giving up the virtual list.
- Screen-reader announcements of new approvals and questions (see Open question 2).

## Design

- **Rows hold focus:** each row gets a focus handle that is not a tab stop, registered with `splice_focusable`. A focused control then survives scrolling, and `contains_focused` names the focused row.
- **Reveal on focus:** after a Tab inside the transcript, scroll by the smallest amount that shows the focused control. A row's bounds are not enough, because a long tool card is taller than the view: focusable controls are wrapped in one small element that reports its bounds while focused.
- **Crossing the painted edge:** when focus is on the last painted stop and more rows follow (first and earlier rows for Shift+Tab), the transcript handles Tab itself: it reveals the next row that has a control and focuses that control after it is painted. Rows without controls are skipped. Only at the true ends does Tab leave the transcript.
- **Header paths:** a focused tool header gets Ctrl/Cmd+Enter for its open target, listed in its tooltip and in About › Shortcuts, and the header's context menu gets "Open file" or "Open link". Enter keeps meaning expand.

## Contract additions

None.

## Work breakdown

1. Row focus handles, reveal on focus, with tests in the headless GPUI context.
2. Edge crossing in both directions.
3. The header key and menu item.

## Acceptance

- From the composer, Shift+Tab reaches the oldest control of a long conversation, and Tab comes back, without the mouse.
- At every step the focus ring is on screen.
- A file named in a collapsed tool header opens from the keyboard.
- Scrolling a long streaming answer costs no more than before (`gpui-qa` performance recipe).

## Open questions

1. **What if the list cannot give the order?** Finding "the next row with a control" means knowing which rows have one. **Recommendation:** derive it from the row model; if that proves fragile, reveal row by row until focus moves.
2. **Announcements.** The web announces "1 approval required." (`workbench-app/src/lib/presentation/transcript/transcript-announcement.ts`). GPUI 0.3.0 exposes no live-region property (searched its source, 2026-12-23). **Recommendation:** ask for it upstream and do not work around it.
