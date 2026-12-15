# Floating toolbars

Page-level actions of a tab page or pane (image, SVG and Mermaid viewers, code find and replace, logs, launch and command output) float over the content. Build them only from the `@nervekit/ui-kit/components/composites/floating-toolbar` primitives; extension frames get the same set from `@nervekit/extension-sdk/ui`.

| Component               | Use                                                                                                                                                                                                                                                                                                                     |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `FloatingLayer`         | Placed inside the pane's `relative` box; anchors `topStart`, `topEnd`, `bottomStart`, `bottomEnd` and the full-width `bottom` (snippets). Each anchor stacks its items away from the edge; `class` adjusts insets (`pr-5` clears a scrollbar lane). `idle` fades all anchors together and makes them inert (auto-hide). |
| `FloatingToolbar`       | A bar: `label`, `orientation`, `reveal` (`hover` dims it until a `group/pane` ancestor is hovered), `fill` (spans its anchor's width: the media transport in `bottom`).                                                                                                                                                 |
| `FloatingToolbarGroup`  | Related controls; draws the divider before itself. `collapse` hides it below 28rem.                                                                                                                                                                                                                                     |
| `FloatingToolbarButton` | Every button of a bar or panel: `label` (tooltip and name), `icon` or short `text`, `shortcut`, `pressed`, `busy`, `tone`.                                                                                                                                                                                              |
| `FloatingToolbarText`   | Readouts: dimensions, elapsed time, match counts.                                                                                                                                                                                                                                                                       |
| `FloatingToolbarMenu`   | Secondary actions (`floating-toolbar-menu`, `DropdownMenu` items). Not in frames: the SDK's version opens `host.ui.menu` with the full entries (separators, icons, checks, submenus).                                                                                                                                   |
| `FloatingPanel`         | Fields (find, replace, go to line): `size` `sm`/`md`/`lg`, `onClose` on Escape; rows that open use `in:rowIn out:rowOut`.                                                                                                                                                                                               |
| `FloatingNotice`        | Lasting pane status (unsaved changes, truncated source): `tone` `info`/`warning`, `onDismiss`.                                                                                                                                                                                                                          |

## Anchors

- **Top start**: what the pane shows (view choice, format and size readout).
- **Top end**: actions on the content (find, copy, download, full screen, more). A panel opened from this bar stacks under it.
- **Bottom end**: spatial navigation as an icon-only vertical bar (zoom, fit). A changing value such as the zoom level goes in its own small bar beside it, never inside the vertical bar.
- **Bottom start**: `FloatingNotice`s. They stack above the `bottom` anchor.
- **Bottom**: temporal navigation (media transport) as one `fill` bar across the pane, below the bottom-start and bottom-end anchors.

Media players (`MediaPlayer`) set `idle` while a video plays without pointer, keyboard or menu activity for 2.5 s; the layer fades with the motion tokens and the cursor hides. Never hide chrome that has nothing under it (audio).

## Rules

- No custom absolutely positioned bars, hand-drawn separators or `title` tooltips on bar buttons.
- Keep 4–8 visible controls per bar; put the rest in `FloatingToolbarMenu`. `collapse` only readouts and actions that the menu also offers.
- Toggles use `pressed`; fields only inside `FloatingPanel`. The one exception is a media transport bar: its timeline (`MediaTimeline`) and volume `Slider` sit in the bar itself.
- Motion is built in (enter and exit from the anchor edge, smooth resizing, item fades) and follows the `--motion-*` tokens and reduced motion; add none of your own.

## Attention over panes

Two app-level surfaces float above whatever is open; they are not pane toolbars and are built from their own components in `$lib/presentation/activity`:

- **`AttentionIsland`** replaces the titlebar bell while something waits (Arrival, Compact, Expanded). It is exactly the titlebar icon button's size when compact, one control-height line when an item arrives, and grows down into a `bg-popover`/`shadow-overlay` panel when expanded. Two levels and their order: [conversation state and attention](../architecture/conversation-state-and-attention.md#two-levels-waiting-for-the-user).
- **`ReviewMarker`** sits at the top centre of every conversation pane while configuration waits for trust (never for conversations): one line at control height, the popover base under a warning tint with a warning border and `shadow-overlay`, and a fade band under the tab strip so it never covers text (the transcript starts below it). On a new item it pulses with the island's arrival through the `attention-ring` class from `animation.css` (three rings, stops on hover, off with reduced motion). It has no list: it expands the island, or on the phone opens the review queue.
