# Floating toolbars

Actions of a tab page or pane (media and PDF views, diffs, previews, logs, command output) float over the content. Build them from `crates/nerve-ui/src/components/floating.rs`: a `FloatingLayer` holding `FloatingToolbar`s (groups of `FloatingToolbarButton` and `FloatingToolbarText`), `FloatingPanel` for fields and `FloatingNotice` for lasting status. Do not position your own bars.

| Anchor         | Holds                                              |
| -------------- | -------------------------------------------------- |
| `top_start`    | What the pane shows: view choice, format, size     |
| `top_end`      | Actions on the content: find, copy, download, more |
| `bottom_end`   | Spatial navigation: zoom, fit                      |
| `bottom_start` | Notices (unsaved changes, truncated source)        |
| `bottom`       | A media transport across the pane                  |

- Launch and command output keep all their controls at `bottom_end`. The output scrolls on past its last line just far enough to clear them (`crates/nerve-app/src/views/log_view/scroll.rs`).
- Buttons that are of use only at times go last, in `FloatingToolbarReveals`, which animates them in and out.
- Toggles use `pressed`. Fields belong in a `FloatingPanel`.
- `idle` fades the whole layer (video playback). Never hide controls that have nothing under them.
