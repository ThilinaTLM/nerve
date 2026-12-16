# gpui-qa learnings

Confirmed quirks of the driver and of specific views. Read "Driver" and the
section for the view you check before you start a session. What belongs here,
and the size budget, is in `SKILL.md` under "Improve this skill".

Entry format: one bullet under the view it concerns (start a section if
needed): **what happens**, then what to do, then `(confirmed YYYY-MM-DD)`.
Update the date when you confirm an entry again, and fix or delete an entry
that no longer matches what you see.

## Driver

- **No window controls (minimize, maximize, close) in screenshots:** Xvfb has
  no window manager, so GPUI falls back to server-side decorations and the
  title bar omits them. They need a real compositor to check.
  (confirmed 2026-12-17)
- **Disabled buttons and menu items show `not-focusable`**: that is correct;
  enabled controls take focus. (confirmed 2026-12-17)

## Docks and panels

- **Rail tabs are `page tab` named after the panel** (`page tab=Activity`);
  right-click one (`click … --button 3`) for the move/hide menu. Dropping a
  tab with `drag` onto another rail tab inserts before it; onto a closed
  dock's edge (e.g. `1265,300` at 1280 wide) opens that dock.
  (confirmed 2026-12-17)
- **Dock resize handles are not in the tree**: drag from the dock's inner
  edge as `X,Y`, e.g. `drag 277,400 360,400` for the default left dock.
  (confirmed 2026-12-17)

## Conversations panel

- **Conversation names are full titles**, while the row shows a truncated
  title. Match with a substring: `click 'list item:Check why'` (add `--nth`
  when titles repeat). The list is virtualised, so only rows near the
  viewport are in the tree. (confirmed 2026-12-17)

## Composer

- **`audit` reports `small-target` on the composer and Filter `entry`**
  (22 and 18px tall): the text area is one line tall when empty. The
  composer's surrounding box also focuses it on click; the Filter field does
  not yet. (confirmed 2026-12-17)
