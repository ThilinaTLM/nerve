# Design system: layout, tokens, primitives

Status: approved. Implemented: the colour, size and type tokens
(`nerve-ui/src/theme.rs`, `style.rs`), the primitives (`ButtonLike`, `Button`,
`IconButton`, `SplitButton`, `Disclosure`, `Divider`, `Label`,
`ContextMenu`, `Popover`, `Picker`, `PickerTrigger`, `ProgressRing`,
`SegmentedControl`, `Switch`, `Tooltip`, `ModalLayer` with `DialogShell` and
`ConfirmDialog`, `TextInput`, `RadioGroup`, `Select`, `Scrollbar`,
`CodeBlock`, and `TextArea` with completion hooks), the motion module
(`nerve-ui/src/motion`), the shell (`nerve-app/src/shell`: title bar, two
docks with movable panels, centre conversation tabs, status bar) and the
native transcript with inline approval and question cards. Not yet: pane
splits, the ⌘K palette, the gallery window.

The native client should feel like a desktop app, not a web page: flat chrome,
dense rows, panels instead of pages, keyboard first. It learns from Zed
(`~/Projects/zed`, `crates/ui`, `crates/theme`, `crates/workspace`) and keeps
Nerve's identity: the six OKLCH themes from `ui-kit/src/styles/theme.css` and
Outfit as the only sans face.

## 1. Layout

```
┌─[≡] ◆ nerve ▾ · feat/gpui-client ─────── ⌕ Search (⌘K) ──── 🔔2 ⚙ ─ □ ×┐  title bar
│ Conversations  + │ [● Fix login ×][Review PR ×][+]        │ Changes Agents│  tab bars
│ ⌕ filter         │                                         │──────────────│
│ NEEDS YOU        │   transcript (full width, inset)        │ right dock    │
│ RUNNING          │                                         │               │
│ TODAY …          │ ─ composer ──────────────────────────── │               │
├──────────────────┴─────────────────────────────────────────┴──────────────┤
│ ⎇ branch +3 │ ▶ 1 launch │ ⚠ 1 approval │ ● Connected │ usage            │  status bar
```

| Region       | Content                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Size                      |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| Title bar    | As in the Electron app: the Nerve mark, the projects popover (grid button: search, typed path, monogram rows with activity or path, Open folder), quick project tabs (the most recently visited plus any needing attention, alphabetical so they stay put), then a DEV badge on dev slots, the notifications bell and the window controls: native traffic lights on macOS, system-hit-tested caption buttons on Windows, and on Linux round buttons placed by the desktop's button layout. Empty area drags; double-click maximises; right-click opens the window menu (Linux). On Linux, client-side decorations add a transparent margin with the shadow (deeper while active) and resize handles, 8px rounded corners and a hairline border (`nerve-ui/src/window_frame.rs`); tiled or maximised sides stay square. | 48px                      |
| Left dock    | Panels: Conversations (as the web panel: search over titles, status words and `#123` references with highlighted hits; sections Pinned, Needs you, Today, Yesterday, Previous 7 days, Older; two-line rows with the rail glyph, age, and a second line for what needs the user and linked PRs/issues; tooltip; context menu; Hide completed; virtualised), Files, Search, Launches. `⌘B`.                                                                                                                                                                                                                                                                                                                                                                                                                              | 280px default, 200–512    |
| Centre       | Pane group: tab bar per pane; conversations now, later files, diffs, settings. Split right/down, zoom one pane. The tab carries the title and run status, so there is no conversation header.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | flexible                  |
| Conversation | Transcript and composer use the pane's full width with a side inset, as in the Electron app; flat tool cards, folded tool runs, collapsible thinking; inline approval and question cards; an activity strip (sub-agents, async commands) above the composer; composer flat with a top border, grows to 40% of the pane, toolbar with agent, model, permissions, attach, send/stop.                                                                                                                                                                                                                                                                                                                                                                                                                                     | full width, 1.25rem inset |
| Right dock   | Panels: Git Changes, Pull Requests, Scratch Notes. `⌥⌘B`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | 320px default, 224–640    |
| Status bar   | As the web's `StatusBar.svelte` (`shell/status_bar.rs`). Left: left dock toggle, project path, branch with changes and ahead/behind, running launches, waiting conversations, fork progress. Right, each a popover: subscription usage (meters per provider), layout (zoom, panel toggles), daemon (version, uptime, index, data dir); right dock toggle. Below 40rem: project name, worst quota, dot only.                                                                                                                                                                                                                                                                                                                                                                                                            | 22px                      |
| Overlays     | ⌘K palette (conversations, projects, commands), context menus, popovers, modals. Native notifications, no toasts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |                           |

### Tab strips

Dock rails and the centre tab bar share the Electron app's editor-tab
language: the strip is `surface.chrome_track` with a bottom hairline; the
active tab is the surface below it filling the track (dock: chrome with side
hairlines; centre: editor), marked by a 2px accent top rule and no bottom
line, so it joins its content. Inactive tabs are muted until hovered. Centre
tabs are a fixed 11.5rem: status glyph, title, and a full-height close button
dimmed until hovered (destructive tint). An unsaved file or draft puts an
accent dot in the glyph slot; the new-conversation tab closes too;
with every tab closed the centre shows the mark and the main shortcuts, and
no composer. Dock toggles live in the status bar.

### Docks and panels

Three columns, as in the Electron app: left dock, centre, right dock, with a
resize handle on each inner edge. There is no bottom dock. The panels and
their default docks follow the web app's `panel-registry.ts`; those not built
yet (`panels/placeholders.rs`) show "Coming soon". Every dock is the same
component:

- A **rail** of icon tabs (32px) at the top, one per panel; the active tab has a
  2px accent rule. A panel can show a badge dot (e.g. Agents waiting).
- Under the rail, the active panel's **header** (title, count, actions) and body.
- **Moving panels:** right-click a rail tab for _Move to left / right / bottom
  panel_, _Move left / right_ (order in the rail) and _Hide_. Or drag the icon:
  while dragging, every dock is a drop target, a hidden or empty dock opens as
  a 3rem strip, the hovered dock is tinted `drop_target`, and a 2px accent bar
  marks the insertion point. Hidden panels come back through the rail's `+`.
- A dock with no panels collapses. Toggling a dock (`⌘B`, `⌥⌘B`, `⌘J`, status
  bar buttons) keeps its panels and size.
- **Resize:** a 6px handle centred on the border, accent line on hover and drag,
  clamped to the dock's limits; double-click resets to the default.
- Panels are a trait (`Panel`: id, title, icon, badge, default dock, render),
  so a feature adds a panel without touching the shell.

Rules:

- Panel placement and order, dock sizes and open states, open tabs and splits persist per project. Double-clicking a
  resize handle resets it.
- Below 64rem (1024px at the default UI size, the web's compact tier) the
  docks leave the row: the dock toggles open one dock at a time as a drawer
  over the centre (elevated, closed by Escape, a click outside or the
  toggle). The stored layout is untouched, so widening the window brings the
  docks back as they were.
- Side panels show no error banners, strips or inline error lines. Operational
  errors go to the header notifications through `Store::notify` (level, title,
  detail; identical notices update one entry instead of stacking). Panel
  states that are not failures, such as "Not a Git repository", setup states
  with actions, and empty or loading screens, stay in the panel; centre tabs
  keep inline load errors with retry.
- "See Details" on a tool card opens the call in a centre tab
  (`views/tool_call`), never a dialog. It is one page that scrolls as a whole:
  a heading card, then sections that fold (the input, the output, the raw
  JSON). The output is what the agent got; where lines were cut, Show loads
  them in place. The next call opened takes the tab's place until a double
  click keeps it, as for files. The tab is not restored after a restart.
- Every interactive element is focusable, works from the keyboard, has an
  AccessKit role and name, and is reachable through an action with a binding.

## 2. Tokens

### Colour

Themes stay as today: a theme is only inputs (background, foreground, primary,
status colours, lightness steps, mixes), and every token is derived from them
in `nerve-ui/src/theme.rs`. What changes is the **output vocabulary**: today's
CSS names (`card`, `muted`, `hover`) become Zed-style roles that say where a
colour is used, `<role>[_<state>]`. Views use only these.

Derived from the existing values (`bg` background, `fg` foreground, `panel` =
bg + panel step, `popover` = bg + popover step, mixes as today):

| Token                                                                    | Derivation                                        | Used for                                    |
| ------------------------------------------------------------------------ | ------------------------------------------------- | ------------------------------------------- |
| **Surfaces**                                                             |                                                   |                                             |
| `surface.chrome`                                                         | `panel`                                           | title bar, status bar, tab bars, docks      |
| `surface.editor`                                                         | `bg`                                              | centre panes, transcript, composer          |
| `surface.card`                                                           | `bg` + card step                                  | the composer card                           |
| `surface.elevated`                                                       | `popover`                                         | menus, popovers, tooltips, palette, modals  |
| `surface.well`                                                           | `bg` + well step (on chrome: `panel` + well step) | code blocks and tool output on the editor   |
| `surface.field`                                                          | input mix at 30%                                  | text fields, tracks, code in dialogs        |
| `surface.chrome_track`                                                   | chrome + half a well step                         | track under tab strips (rails, centre tabs) |
| **Elements** (filled controls)                                           |                                                   |                                             |
| `element.background`                                                     | `fg` mix `muted`                                  | filled buttons, chips, inputs               |
| `element.hover`                                                          | `fg` mix `muted` + 0.04                           |                                             |
| `element.active`                                                         | `fg` mix `muted` + 0.08                           | pressed                                     |
| `element.selected`                                                       | `primary` α 0.14                                  | selected filled control                     |
| `element.disabled`                                                       | `element.background` α 0.5                        |                                             |
| **Ghost elements** (transparent until touched: rows, icon buttons, tabs) |                                                   |                                             |
| `ghost.background`                                                       | transparent                                       |                                             |
| `ghost.hover`                                                            | `fg` α 0.045 (today's `hover`)                    |                                             |
| `ghost.active`                                                           | `fg` α 0.08                                       |                                             |
| `ghost.selected`                                                         | `primary` α 0.12 (today's `selected`)             | selected row, active tab tint               |
| **Borders**                                                              |                                                   |                                             |
| `border.default`                                                         | `fg` mix `border`                                 | dock edges, card outlines                   |
| `border.variant`                                                         | `border.default` α 0.6                            | dividers inside a surface                   |
| `border.focused`                                                         | `primary` α 0.5 (today's `focus`)                 | focus ring                                  |
| `border.selected`                                                        | `primary` α 0.4                                   | selected outlined control                   |
| `border.input`                                                           | `fg` mix `input`                                  | text field outlines (picker search)         |
| **Text and icons**                                                       |                                                   |                                             |
| `text.default`                                                           | `fg`                                              |                                             |
| `text.muted`                                                             | `fg` mix `muted_foreground`                       | secondary text, timestamps                  |
| `text.placeholder`                                                       | `fg` mix 0.55                                     |                                             |
| `text.disabled`                                                          | `fg` mix 0.40                                     |                                             |
| `text.accent`                                                            | `primary`                                         | links, active indicators                    |
| `icon.default` / `icon.muted` / `icon.disabled` / `icon.accent`          | as the text tokens                                |                                             |
| **Solid fills** (one primary action per view)                            |                                                   |                                             |
| `solid.accent`, `solid.on_accent`                                        | `primary`, today's `primary_foreground`           | Send, primary buttons                       |
| `solid.destructive`, `solid.on_destructive`                              | today's values                                    | the window's close control on hover         |
| **Status** (`Tone`: neutral, brand, info, success, warning, destructive) |                                                   |                                             |
| `status(tone).fg`                                                        | the tone colour                                   | glyphs, status text                         |
| `status(tone).background`                                                | α 0.10                                            | callouts, tinted chips                      |
| `status(tone).border`                                                    | α 0.40                                            | callout and pending-approval outlines       |
| **Misc**                                                                 |                                                   |                                             |
| `text_selection`                                                         | `primary` α 0.22                                  |                                             |
| `scrollbar.thumb`, `scrollbar.thumb_hover`                               | `fg` α 0.20 / 0.32                                |                                             |
| `drop_target`                                                            | `primary` α 0.15                                  | tab and panel drag-and-drop                 |
| `shadow`, `scrim`                                                        | as today                                          | elevation, modal backdrop                   |

The chrome sits _below_ the editor surface (darker in dark themes, slightly
darker in light ones), which is what Zed and most native IDEs do; the content
is the brightest flat surface. `card` disappears: a tool card is
`surface.editor` with a `border.default` outline and a `surface.well` body.

### Size: everything in rem

One rem is the UI scale, 16px by default; a "UI size" setting and `⌘=` `⌘-`
`⌘0` change it with `window.set_rem_size`. GPUI's spacing and radius methods
(`p_1`, `gap_2`, `rounded_md`) are already rem-based, so they **are** the
spacing scale: `0.5` = 2px, `1` = 4px, `1.5` = 6px, `2` = 8px, `3` = 12px,
`4` = 16px. Views never write `px(..)` except for 1px borders, hairlines and
resize handles.

| Token                                          | rem                         | px at 16          |
| ---------------------------------------------- | --------------------------- | ----------------- |
| `TITLE_BAR_HEIGHT`                             | 3                           | 48                |
| `TAB_BAR_HEIGHT`                               | 2                           | 32                |
| `STATUS_BAR_HEIGHT`                            | 1.375                       | 22                |
| `ROW_HEIGHT`                                   | 1.25                        | 20                |
| `ControlSize::{Large, Medium, Small, Compact}` | 1.75 / 1.5 / 1.375 / 1.125  | 28 / 24 / 22 / 18 |
| `IconSize::{Large, Medium, Small, XSmall}`     | 1 / 0.875 / 0.8125 / 0.6875 | 16 / 14 / 13 / 11 |
| `CONTENT_INSET` (transcript, composer sides)   | 1.25                        | 20                |
| Radii `sm / md / lg`                           | 0.1875 / 0.25 / 0.375       | 3 / 4 / 6         |

### Type (Outfit everywhere, mono for code and paths)

| `TextRole` | rem size / line | px      | Use                                         |
| ---------- | --------------- | ------- | ------------------------------------------- |
| `Caption`  | 0.8125 / 1.125  | 13 / 18 | timestamps, counts, status bar              |
| `Ui`       | 0.8125 / 1.25   | 13 / 20 | controls, rows, tabs, menus                 |
| `Body`     | 0.9375 / 1.4375 | 15 / 23 | transcript prose                            |
| `Heading`  | 1 / 1.5         | 16 / 24 | dialog titles, empty states (medium weight) |
| `Code`     | 0.8125 / 1.1875 | 13 / 19 | mono: code, tool commands, paths            |

Density is an editor's, not the web app's: about 1px smaller per role than
`ui-kit` and 22px rows and icon buttons, as in Zed and VS Code, so more fits
in a viewport. Users who want it larger raise the UI size (`⌘=`), which
scales everything. Controls are below the 24px WCAG target size, so the
gpui-qa audit reports them as `small-target`; that is expected.

Weights: regular for text, medium for headings and the active tab. Selection
and focus never change weight (no layout shift).

### Elevation

| Level      | Surface            | Border                                    | Shadow                                        |
| ---------- | ------------------ | ----------------------------------------- | --------------------------------------------- |
| `Flat`     | chrome or editor   | `border.default` on edges between regions | none                                          |
| `Elevated` | `surface.elevated` | `border.default`                          | 2 layers (1px y / 2px blur, 3px y / 8px blur) |
| `Modal`    | `surface.elevated` | `border.default`                          | 3 layers, plus `scrim` behind                 |

Only floating things get a shadow; docks, tab bars and cards are flat.

## 3. Primitives

Action labels (buttons, menu items) never end in an ellipsis: "Open folder", not "Open folder…". Progress text such as "Compacting…" may.

| Primitive                               | Responsibility                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `h_flex()`, `v_flex()`                  | `div().flex().flex_row().items_center()` / `flex_col()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `StyledExt`                             | `.text_role(..)`, `.font_mono()`, `.elevation(..)`, `.surface(..)`, `.border_default()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `ButtonLike`                            | **The interaction contract.** Every clickable element is built on it: hover, active, selected, disabled (no hover, `cursor_not_allowed`, not a tab stop), focus-visible ring (`border.focused`), keyboard activation (Enter/Space), `role` + `aria_label` (+ `aria_selected`/`aria_expanded`/`aria_toggled`), tooltip with key binding. Styles: `Ghost` (default), `Filled`, `Outlined`, `Tinted(Tone)`, `Solid` (the one primary action), `Destructive` (Delete, Clean up: faint destructive tint and text, the ui-kit's destructive variant), `GhostDestructive` (destructive menu items).                                                                                                                                                                                                                                         |
| `ButtonLike` extras                     | `visible_on_hover(group)`: transparent until the group is hovered or the button has focus (hover-revealed actions stay visible to the keyboard; use opacity, never `invisible()`, which removes tab stops). `track_focus(&handle)`: focus through the owner's handle, so it can move focus (menus).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `Label`, `Headline`, `Icon`             | Text and icons that take a semantic colour (`TextColor::{Default, Muted, Placeholder, Disabled, Accent, Status(Tone)}`), never an `Hsla`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `Divider`, `Disclosure`                 | 1px `border.variant` line; chevron button with `aria_expanded`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `Popover`                               | Trigger plus a `deferred(anchored())` panel attached above or below it; elevated surface; closes on Escape and outside clicks (not on its own trigger, so the trigger can toggle). Opening moves focus into the panel unless its content took it (a picker's search), so Escape always reaches it; closing returns focus to where it was. `list_navigation()` (lists of controls) : opening focuses the first control and Up/Down move between the panel's controls without leaving it. `arrow(true)` (composer toolbars) adds a 16×8 arrow to the trigger's centre and keeps the panel on its side, shifted into the window. The owner keeps the open state and focus.                                                                                                                                                              |
| `Picker`, `PickerTrigger`               | Entity for popovers, styled like the web's popover panels: title row with optional count and header actions, a bordered search field, rows grouped under sentence-case `GroupLabel`s with optional icons (icon, label, secondary, inline `detail` clamped to two lines, description, trailing text, end badges, disabled with reason). Checked rows carry the selection tint; `Multi` rows lead with a check circle; a keyboard highlight is outlined, optional `Switch` row, footer slot, empty text. Up/Down skip disabled rows, Enter confirms, Esc dismisses, typing filters. `Single` mode emits `Confirm` + `Dismiss`; `Multi` toggles and stays open. `PickerTrigger`: ghost toolbar button with icon, label, muted suffix, chevron and accent dot.                                                                           |
| `SegmentedControl`, `Switch`            | Radio group of compact segments on a `surface.field` track, the chosen one a neutral step up (accent is for focus, selection in lists and the primary action). A segment can show an `icon` instead of its label, which becomes the tooltip, and a muted `count`. `Medium` segments make a track as high as a field. On/off row with `Role::Switch`, a 24×14px outlined pill with an accent tint and knob when on. For settings and dialogs; a side panel's options are an `OptionsMenu`.                                                                                                                                                                                                                                                                                                                                            |
| `panel_card`                            | The surface of one item in a side panel's list of cards (`PrCard`, notes): `surface.card`, no outline. The owner adds role, focus and hover.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `OptionsMenu`                           | The header button of a side panel with the panel's view options in a popover (Conversations, Files, Pull Requests), so they all look alike: groups of rows with a round check (on or off, `PickerItem::checked`), a radio mark (one of the group, `.radio()`) or, under a rule, an icon (an action, `.action()`). Checked rows carry the selection tint. Choosing an option keeps it open; an action's owner closes it.                                                                                                                                                                                                                                                                                                                                                                                                              |
| `TextArea`                              | Multi-line editor (single-line mode for fields). For completions: `set_intercept_navigation` turns Up/Down/Enter/Tab/Esc into `Navigate` events, `replace_range`/`insert_at_cursor` edit undoably, `caret_bounds` anchors a popup, `set_highlights` styles token ranges. Emits `CursorMoved`, `PasteImage`, `DropPaths`; Mod+Enter always submits.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `ModalLayer`, `DialogShell`             | One window-level dialog layer (`ModalLayer::open(view, options)`, rendered once at the workspace root). Dims the window with `scrim`, blocks the mouse below, keeps Tab inside the dialog, closes on Escape and (unless `keep_on_outside_click`) a click outside, and gives focus back. `DialogShell` is one flat elevated surface, as a popover: a slim title row (`leading`, title, `title_adornment`, muted `context` that truncates, `header_action`s, Close), an optional `description` sentence, a scrolling body and a footer (status left; Cancel, then the primary, right). No hairlines, except above the footer while the body scrolls. Everything starts at the same 12px inset; rows with a tint bleed out by their own padding. Sizes `Confirm` 26rem, `Small` 30rem, `Medium` 42rem, `Default` 47.5rem, `Wide` 60rem. |
| `ConfirmDialog`                         | `ConfirmDialog::open(Confirm { title, description, confirm_label, destructive }, on_confirm)`: Cancel plus a `Solid` (or `Destructive`) confirm.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `TextInput`, `SearchField`, `FormField` | All text fields share one box (`field_box`): a `surface.field` tint that works on any surface, 28px high, with an outline only for focus (accent) or an error. `TextInput` has an optional leading icon, hint, error and `min_lines`/`max_lines`. `FormField` is a muted label in a 7rem column beside its control, with a hint or error below; the label is above on a phone and for long text (`stacked`). `TextInput::label` makes one. A click anywhere in the box focuses the field, and no focusable ancestor (the transcript) takes focus after it.                                                                                                                                                                                                                                                                           |
| `RadioGroup`, `Select`                  | Radio rows with label and detail (`Role::RadioButton`, checked state); a trigger with a popover list and a check on the selected option. The trigger is outlined, or looks like a field when `full_width`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `ContextMenu`                           | The body of a context menu or dropdown (`MenuEntry::item / Header / Separator`, icons, disabled, destructive), `Role::Menu` named by `aria_label` (default "Actions"). `checked(bool)` and `radio(bool)` mark a checkbox or radio option: a leading check circle (`CircleCheck` accent when on, `Circle` muted when off), the selected row tint, `aria-toggled`, and a `MenuItemCheckBox` / `MenuItemRadio` role. Group related choices under `MenuEntry::Header` and separate unrelated actions with `MenuEntry::Separator`. Up/Down/Home/End move focus between enabled items, Enter/Space choose; `focus_first()` focuses the first item on open, for owners that give focus back when it closes. The owner positions it and closes it (Escape, click outside, `on_dismiss`).                                                     |
| `SplitButton`                           | A primary action joined to a chevron that opens a `ContextMenu` of its variants (Approve / "Allow in this conversation", Accept / "Choose model & implement"); the ui-kit's `SplitButton`. Two `ButtonLike`s with a 1px seam; the menu is a `Popover` below the chevron, focused on its first item.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `Scrollbar`                             | `Scrollbar::new(id, handle)` over any `ScrollableHandle` (a `ListState`, a `ScrollHandle`): an absolute child covering its container that paints a 4px thumb in an 8px lane at the right edge and costs no layout. Hidden until intent (wheel, scroll keys, the pointer near the edge, a drag), lingers 1s, fades; content growth never shows it. Track click pages, thumb drag is proportional, minimum thumb length keeps long content grabbable (Zed's `ui::Scrollbar` plus the web's `autoHideScrollbar`).                                                                                                                                                                                                                                                                                                                       |
| `panel_scroll_body`                     | The body of every side panel (Conversations, Files, Git Changes): `flex_1`, `min_h_0`, `relative`, 8px side inset, and it owns the `Scrollbar`, absolutely positioned so it sits flush against the panel's right edge while rows keep their inset. The list or tree inside draws no scrollbar and adds `PANEL_BODY_BOTTOM_PADDING` (8px) after its last row; pass its handle (`ListState`, `TreeView::scroll_handle`). Rows carry no outer margin of their own.                                                                                                                                                                                                                                                                                                                                                                      |
| `CodeBlock`                             | Bordered `surface.well` block: optional language header, horizontal scrolling for long lines, syntax colours from the caller (`SyntaxRole` spans; Markdown and tool views compute them with tree-sitter in `nerve-app/src/markdown`). Copy is hidden until the block is hovered or the button is focused, and confirms "Copied" for 1.6s.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `Tooltip`                               | `.tooltip(Tooltip::text("title\nline\nline"))`: elevated caption text, first line medium. `Tooltip::live` rebuilds its text every second.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `Badge`, `Avatar`, `DiffStat`           | A tinted chip in one tone (optional icon, or a dot for a colour that is data); a person's first letter in a circle, beside their name; added and removed line counts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `DetailRow`                             | A dense fact in a `PageList`, for sidebars: a mark, a title, a muted line and trailing text. `on_open` makes the row a button. Full pages use `PageItem`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `SectionTab`                            | A tab that switches the section inside one pane, with a state mark, a count (zero is hidden) and trailing detail. The owner has `Role::TabList`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `width_probe`                           | An invisible child that reports its parent's width, for layouts that depend on the pane instead of the window.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `ExpandingBar`                          | A flat bar of segments that grows up and to the left into a raised panel, with the bar as its last line. The row keeps the closed bar's space. The owner keeps the open state; focus, arrow keys, Escape and outside clicks work as in a `Popover`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `ConfirmButton`                         | An icon button that acts on its second click within 3s; the first turns it into a red check mark. For stopping background work, where a dialog is too much. `in_place_of(group, element)` shows it instead of a row's time on hover.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `Icon::pulse`, `StatusDot::pulse`       | Marks work that runs on its own in the background.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Later, with the features that need them | `Tab`, `TabBar`, `Checkbox`, `Callout`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

### Floating chrome for previews and output panes

Previews and output panes (file tabs, Mermaid, launch output, background command output, the Git diff) have **no full-width header, toolbar or footer rows**. The content fills the pane edge to edge and every control floats over it in a `FloatingLayer` (`nerve-ui/src/components/floating.rs`): `FloatingToolbar` (groups of `FloatingToolbarButton` and `FloatingToolbarText`), `FloatingPanel` for tasks with fields (find), `FloatingNotice` for lasting status. The code editor is the exception: its actions (Cut/Copy/Paste, Find, Go to line, Save, Reload, Wrap, Auto save, File) live in an organized right-click menu, also opened from the keyboard (Shift+F10, Menu key), with no floating toolbar over source. Rendered previews keep their floating toolbar. The Git diff keeps its top-end toolbar and repeats those actions in its right-click menu. Anchors, scrollbar lane and examples: [Floating toolbars](../../../docs/ui/floating-toolbars.md). Bordered `border_t_1` separators between _content_ rows (split diff halves, list rows) are fine; bars are not.

### Motion (`nerve-ui/src/motion`)

Named durations and easings live in `motion::tokens`. Pure, clock-free logic
is unit-tested: `Spring` (scroll and size), `CubicBezier`, `MotionBudget`
(how many entrances animate at once; a burst falls back to plain rendering),
`RevealPacer` (streamed text paced to a steady rate) and `ChunkFade` (fresh
text chunks fading in). The elements read `App::reduce_motion()` and snap or
hold still when it is set, so reduced motion requests no animation frames:
`AnimatedSize` (height transitions with `on_settled`, used by tool cards,
folds and thoughts; virtual lists remeasure the row when it settles),
`Presence` and `PresenceList` (enter and exit), `Crossfade` (label swaps),
`Shimmer` (the active run label), `Caret` and `Spinner`.

### Activity island (`nerve-app/src/views/composer/island.rs`)

The composer's header row has the prompt suggestions on the left and the
activity island at the right end, beside the last line of wrapped
suggestions, so it keeps its place next to the card.

- **Suggestions** are 22px `ButtonStyle::Soft` chips with caption text.
  Click or Enter sends or queues; right-click, Shift+F10 or the Menu key
  drafts into the editor.
- **The island** is one flat capsule as high as the chips: Back to lead (while
  a sub-agent is on screen), the counts of sub-agents and commands, and Jump
  to latest. Back and Jump to latest slide in and out from their edge.
- **Opening** a count grows the capsule in place, up and to the left
  (`ExpandingBar`), into one list with the counts as its tabs. It covers what
  is above it and moves nothing.
- **Rows** say what the work is and how long it has run: a sub-agent's name,
  short model and level ("Opus 5.6 med") and time; the meaningful part of a
  command (`background_work::command_summary`) and its time. Live rows come
  first, and all but three settled ones fold behind "N older".
- **Stop** takes the time's place on hover (`ConfirmButton`).
- **Live work pulses**: a dot for a sub-agent, the prompt icon for a command.
  Spinners are for the agent on screen. The transcript's "Waiting for" chips
  use the same marks and tooltips (name or whole command, model, time).

The row is empty when nothing shows, and the composer keeps the web's 0.55rem
gap above its card either way, so the space under the last transcript row
equals the web's.

### Transcript accessibility and keyboard

- Every row is in the AccessKit tree: messages and cards are `Article`s
  named by kind and state ("bash Tool call completed", "User message"),
  folds and thoughts are buttons with `aria_expanded`, the run activity row
  is a `Status` named by its label and what it waits for, action bars are
  named `Group`s. The transcript is a `Log` and a tab stop with its own
  focus ring; Tab then walks the visible rows' controls, the suggestions,
  the island and the composer.
- Scroll keys (arrows, Page Up/Down, Home, End, Space) scroll the transcript
  while it or a control inside it has focus; Space only from the transcript
  itself, since it activates buttons and types in fields.
- A click focuses the innermost focusable element under the pointer; the
  transcript takes focus only when nothing inside it did.
- Shift+F10 or the Menu key opens a row's context menu (Copy, Quote, Fork,
  Edit, Rewind) from any control in the row; Escape closes it and gives
  focus back to that control.
- Hover-revealed controls (code Copy, queued prompt actions) also show while
  focused.

A `--gallery` window renders every component in every state and theme; the
`gpui-qa` driver sweeps and diffs it, independent of daemon data.

## 4. Order of work

1. Tokens: rename the colour outputs, add rem sizes and the type scale, set
   the rem size from a setting. Migrate existing views (mechanical).
2. Primitives: `h_flex`/`v_flex`, `StyledExt`, `ButtonLike`, `Label`/`Icon`
   colours, `ListItem`; rebuild Button, IconAction, ListRow on them; the
   gallery window.
3. Shell: title bar with client-side decorations, docks and panels, pane group
   with tabs, status bar, ⌘K picker.
4. Features into the shell: conversation groups, approvals and questions,
   activity strip, composer toolbar, right-dock panels.
