# Floating toolbars

Actions of a tab page or pane (media and PDF views, diffs, previews, logs, command output) float over the content. Build them from `crates/nerve-ui/src/components/floating.rs`: a `FloatingLayer` holding `FloatingToolbar`s (groups of `FloatingToolbarButton` and `FloatingToolbarText`), `FloatingPanel` for fields and `FloatingNotice` for lasting status. Do not position your own bars.

| Anchor         | Holds                                                |
| -------------- | ---------------------------------------------------- |
| `top_start`    | What the pane shows: view choice, format, size       |
| `top_end`      | Actions on the content: find, copy, download, more   |
| `bottom_end`   | Spatial navigation: zoom, fit                        |
| `bottom_start` | Notices (unsaved changes, truncated source)          |
| `bottom`       | A media transport across the pane                    |

- Toggles use `pressed`. Fields belong in a `FloatingPanel`.
- `idle` fades the whole layer (video playback). Never hide controls that have nothing under them.
