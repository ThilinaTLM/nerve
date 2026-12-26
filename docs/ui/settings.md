# Settings

Rules for the pages in `crates/nerve-app/src/settings`. The pages, their groups and descriptions are data in `pages.rs`; a phone offers only the `PHONE_PAGES`.

## Layers

A value comes from the project, else from the user, else it is the built-in default (`layered.rs`). A layered page shows User and Project side by side, with the pieces in `settings/ui`.

- Show provenance only when a value differs from what it would inherit: one `ChangeIndicator` (↺) that also resets it. No source badge on every row.
- A list of things that can be switched per layer (skills, extensions, MCP servers) is grouped by where each comes from (`OriginGroup`).
- Configuration from a project that waits for trust shows a review callout with the decision, what it can do and its files (`settings/ui/item_review.rs`).

## Page building

- Use `SettingsSection` with `FieldRow` and `ToggleRow`; lists use `PageList` and `PageItem`.
- A page with `detail` opens one item at a time under a `Page › Item` header. Less-used pages are `Subpage`s of their parent.
- Choose a model and its reasoning level with the shared picker parts (`views/model_picker.rs`).
- Accounts are added and chosen on the page of the extension that uses them; the Accounts page lists them all.
