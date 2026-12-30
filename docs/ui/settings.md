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

## Models

The page (`models/`) starts from a model, not from a setting, because switching to a new model is the task it exists for: one list of the user's models, each with the uses that run it (the default model, lead agents, sub-agents) and their reasoning levels. A profile that follows the default model is not listed: the default stands for it, and Use for gives it a model of its own. General and the profile pages show the same values.

- It writes the existing files: `agent.json`, the profile files and the conversation defaults. Changing a built-in profile saves the user's own copy, as Customize does.
- Model and reasoning level are separate settings, so a profile can follow the default's model and have a level of its own.
- A model that is in use but missing from a non-empty list gets one alert at the top. An empty list means the composer offers every model, so nothing is missing then.
- Conversation titles, extension models and project overrides stay on their own pages.
- There are no roles such as "Strong" and "Fast" that profiles point to, and no automatic upgrades: Replace does the switch in one step without a new concept, and cost never changes without the user's choice.
