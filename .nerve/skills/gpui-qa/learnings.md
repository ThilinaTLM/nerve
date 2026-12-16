# gpui-qa learnings

Confirmed quirks of the driver and of specific views. Read "Driver" and the
section for the view you check before you start a session. What belongs here,
and the size budget, is in `SKILL.md` under "Improve this skill".

Entry format: one bullet under the view it concerns (start a section if
needed): **what happens**, then what to do, then `(confirmed YYYY-MM-DD)`.
Update the date when you confirm an entry again, and fix or delete an entry
that no longer matches what you see.

## Driver

- **Every button and list item is flagged `not-focusable`**: the client does
  not make them keyboard-focusable yet; only the composer takes focus. This
  is a known gap, not a regression from your change. (confirmed 2026-12-16)

## Sidebar

- **Off-screen rows are in the tree, marked `hidden`**: the sidebar renders
  every project and its first conversations, so `tree` is long. Use
  `tree -i | grep -v hidden`, or `find 'list item:words'`, and `scroll e1 --dy N`
  before clicking a hidden row. (confirmed 2026-12-16)
- **Conversation names are full titles**, while the row shows a truncated
  title. Match with a substring: `click 'list item:Check why'` (add `--nth`
  when titles repeat). (confirmed 2026-12-16)

## Composer

- **`audit` reports `small-target` on the composer `entry`** (734×22): the
  text area is one line tall when empty, although the whole bordered box
  looks clickable. Expected until the composer grows its hit area.
  (confirmed 2026-12-16)
