# Panel views

The dock panels are Conversations, Files, Search, Launches, Git, Pull requests, Issues and Notes (`crates/nerve-app/src/panels`).

- A panel can sit in any dock, so it must not assume its width or which dock holds it.
- Build it from `nerve-ui` components:

| Need                                    | Component           |
| --------------------------------------- | ------------------- |
| Title line with count and actions       | `PanelHeader`       |
| Search box under the header             | `SearchField`       |
| Sections that fold and share the height | `PanelSections`     |
| The scrolling list                      | `panel_scroll_body` |
| A card in a list (pull request, note)   | `panel_card`        |
| A tree with selection, keys and drag    | `tree::TreeView`    |
| Nothing to show                         | `EmptyState`        |

- One scroll region per panel, or one per section.
- Sections are flat: no bordered cards and no nested panels.
- Pull requests and issues share one card, `ItemCard` (`crates/nerve-app/src/git_ui/item_card.rs`): change both lists there. `PrCard` and `IssueCard` add the footer.
