# Floating chrome

Part of [Native file viewer, editor and previews](README.md).

## Rule

Previews and output panes have **no full-width header, toolbar or footer rows**. Their controls float over the content in a `FloatingLayer` (`nerve-ui/src/components/floating.rs`), the native twin of ui-kit's floating toolbar described in [Floating toolbars](../../ui/floating-toolbars.md).

- **Applies to:** file tabs (every kind), Mermaid tabs, launch output, background command output, the Git diff tab, and any later preview or output pane.
- **Content:** fills the pane edge to edge, and the layer sits on top of it.
- **Building blocks:** `FloatingToolbar`, `FloatingToolbarGroup`, `FloatingToolbarButton`, `FloatingToolbarText`, `FloatingPanel` and `FloatingNotice`. No other bars.
- **Button indicator:** `FloatingToolbarButton::indicator(tone)` draws a small dot on the button's top-end corner, for state such as unsaved changes. Its accessible name gets the state too ("Save, unsaved changes").
- **Cursor and language readouts:** these go in the shell status bar (`shell/status_bar.rs`), the way Zed does it. They don't go in a pane footer.

  The web's `CodeStatusBar` is a full-width footer row under the editor, so this is a deliberate difference. Moving the web app to the same pattern is a separate follow-up.

The same rule goes into `packages/desktop-gpui/docs/design-system.md`, which links to `docs/ui/floating-toolbars.md`. That way, later panes follow it without needing this proposal.

## Anchors

These are the meanings from [Floating toolbars](../../ui/floating-toolbars.md#anchors):

| Anchor       | Holds                                                                                                                                                              |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Top start    | What the pane shows: format and size readout (the Rendered/Source switch is on the tab icon and in both views' context menus)                                      |
| Top end      | Actions on the content (find, copy, save, open, more menu). Panels opened from it (find, go to line, ffmpeg location) stack under it.                              |
| Bottom start | `FloatingNotice`s: changed on disk, read-only reason, truncated. Unsaved changes are a dot in the tab's glyph slot (and on a preview's Save button), not a notice. |
| Bottom end   | Spatial navigation, a vertical icon bar (zoom in, zoom out, fit, 100%). The zoom level goes in a small bar beside it.                                              |
| Bottom       | Temporal navigation, a full-width `fill` media transport (audio, video). This is a floating bar, not a pane row.                                                   |

## Per view

| View                      | Top start                     | Top end                                                                                                                   | Bottom start                                | Bottom end                            | Bottom                                             |
| ------------------------- | ----------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- | ------------------------------------- | -------------------------------------------------- |
| Code (editable)           | —                             | — (actions are in the right-click menu: Cut/Copy/Paste, Find, Go to line, Save, Reload, Wrap, Changes, Auto save, File)   | Notices                                     | —                                     | —                                                  |
| Markdown                  | —                             | Find (source), Copy, reading width (Narrow/Normal/Full), Save (dot when dirty), More                                      | Notices, read-aloud                         | —                                     | —                                                  |
| Mermaid                   | —                             | Copy SVG, Save, Full screen, More                                                                                         | Parse error, notices                        | Zoom                                  | —                                                  |
| SVG                       | `W×H`                         | Copy, Save, More                                                                                                          | Notices                                     | Zoom                                  | —                                                  |
| Image                     | `W×H · PNG · 1.2 MB`          | Copy image, Open…, More                                                                                                   | —                                           | Zoom                                  | —                                                  |
| PDF                       | `Page 3 / 12` (click to jump) | Find (when text lands), Open…, More                                                                                       | Font or damaged-file notices                | Zoom, fit width                       | —                                                  |
| Audio                     | Format readout                | Open…, More                                                                                                               | —                                           | —                                     | Transport (never auto-hidden)                      |
| Video                     | `W×H · codec`                 | Open…, More                                                                                                               | —                                           | —                                     | Transport (`idle` fades after 2.5 s of inactivity) |
| Video without ffmpeg      | —                             | Set ffmpeg location, Retry                                                                                                | —                                           | —                                     | —                                                  |
| Launch output             | —                             | Run time and status (history menu when there are several runs), Restart, Stop or Force kill                               | Load-earlier notices (already in `LogView`) | Jump to latest (already in `LogView`) | —                                                  |
| Background command output | —                             | Working directory, Stop                                                                                                   | as Launch output                            | as Launch output                      | —                                                  |
| Git diff                  | —                             | Previous and Next change, Unified/Split, Find, Open file, More (Expand all); the same actions are in the right-click menu | —                                           | —                                     | —                                                  |

"Open…" is Open in default app, or Open a copy when the daemon is remote ([File tab: remote daemon](file-tab.md#remote-daemon)).

## Migrating existing panes (WP1)

- **Launch output** (`launch_output/mod.rs`): `header()` is a bordered full-width row with the status, start time, command, Restart, Stop and Force kill.
  - Replace it with a `top_end` `FloatingToolbar` that matches the web's `LaunchRunDock.svelte`.
  - Group 1 holds the status glyph and start time, as `FloatingToolbarText`, or as a history menu button when there are several runs.
  - Group 2 holds Restart, and Stop or Force kill (`tone` destructive).
  - The command moves to the tab tooltip, as on the web.
  - The error line becomes a `FloatingNotice` (warning).
- **Git diff** (`diff_view/mod.rs` `toolbar()`): a bordered `h(2rem)` row.
  - Path and stats go to `top_start` as `FloatingToolbarText`.
  - Previous and Next change, and the layout segmented control, go to `top_end`.
  - The inner `border_t_1` separators of split rows stay. They are content, not chrome.
- **Audit:** grep panes for `border_b_1`/`border_t_1` rows above or below scrolling content, and add any other preview or output pane to this list. Pull request pages are documents with headers, not previews, so they are out of scope.
- **Scrollbar lane:** toolbars at the end edge leave room for the scrollbar, as ui-kit does with `pr-5`.
