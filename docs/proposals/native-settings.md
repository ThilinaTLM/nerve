# Native settings (GPUI client)

**Status:** Built (all four milestones; see their notes) · **Labels:** feature, settings, native, desktop-gpui

> A Settings tab for the GPUI client (`packages/desktop-gpui`) with the web app's settings experience: the same pages, the same User and Project layers, the same trust and review flow. The primitives are rebuilt for GPUI; the rules are not changed. Nothing here changes the daemon or the database.

## Problem

The GPUI client has no settings. Users must open the web app to change a default model, turn a tool off, trust a project skill or add an account. The web settings are refined, and their rules are written down in [Settings UI patterns](../ui/settings.md). The handling of User and project settings matters most. The native client should match that experience, not reinvent it.

## Current state

- **Web client:**
  - Page registry and nav: `workbench-app/src/lib/features/settings/registry/` (`settings-page-data.ts`, `settings-pages.ts`).
  - Layer rules: `state/layered.ts` and `views/shared/layer-change.ts`.
  - Project-column preference: `state/project-columns.ts`. Per-page override counts: `state/project-page-diffs.ts`.
  - Presentation primitives: `workbench-app/src/lib/presentation/settings/`.
  - Pages: `features/settings/views/pages/`.
- **Daemon API** used by settings:
  - `settings.get`, `settings.update` and the `settings.updated` event.
  - `applicationConfiguration.get` and `applicationConfiguration.update`.
  - `agentConfiguration.get`, `save` and `reload`. `save` carries `expectedRevision`, `expectedDigest`, `changes` and `resets`.
  - `conversationDefaults.get` and `conversationDefaults.save` (the default profile).
  - `configuration.attention`, `configuration.review` and `configuration.decide`.
  - `extensions.*`, `mcp.servers.*`, `accounts.*`, `agentProfiles.*`, `permissionRuleSet.list`, `backgroundJobs.*`, `maintenance.*` and `storage.*`.
- **GPUI client:**
  - Already exported and used by the composer: `agentConfiguration.get`, `save`, `getEffective` and `resolveProject`, plus `agentProfiles.list`, `permissionRuleSet.list` and the `agentConfiguration.changed` event (`composer/state.rs`).
  - Not exported yet: `settings.*`, `applicationConfiguration.*`, `conversationDefaults.*` and `configuration.*`, nor the extension, MCP, account, job and storage operations.
  - Tabs are per project (`tabs.rs`, `shell/workspace.rs`).
  - UI-only state persists through `local_storage.rs`.
  - Usable primitives: `Switch`, `Select`, `Picker`, `RadioGroup`, `Checkbox`, `Radio`, `SegmentedControl`, `Tooltip`, `PanelHeader`, `Badge` and `Modal`.

## Goals

1. One Settings tab with the web's nav, pages, sub-pages and list → inner page drill-in.
2. The web's User and Project model, unchanged:
   - There is no scope switcher. The tab's project adds a Project column.
   - A value comes from the project, else the user, else the built-in default. A choice equal to what it would inherit is dropped.
   - General and Tools are User-only until the "Project overrides" switch is turned on.
   - A ↺ appears on value cells only.
   - An untrusted project file gets one lock on the column label and a review callout.
3. The same trust states, the same actions and the same review dialog for every reviewable item.
4. The same save behaviour: user settings autosave, and agent configuration saves check the revision. A save can never land on another project.
5. Reusable GPUI primitives, so extension pages and later screens can look like settings.

## Non-goals

- Changing settings semantics, copy or page structure. Differences from the web are listed under [Design](#design) and limited to rendering.
- A global settings search (the web has none).
- Extension-contributed settings UI (web frames). Extension settings fields are in scope; custom extension pages are not.
- Daemon, protocol or schema changes.

## Design

### Tab and binding

- `Tab::Settings`: at most one per project workspace, like other per-project tabs. The title bar gear opens or focuses it (the web has no shortcut).
- **The tab belongs to its project.** It is created with the workspace's project id and keeps it for its whole life. Switching projects shows the other workspace and its own tab. Settings never move to another project, so each save is routed by the tab's own scope. This is stricter than the web, where the tab follows the active project.
- Without a project, the tab is User only: no column labels, no overrides switch, no markers.
- Restored tabs keep their page, inner item and scroll position.

### Shell

- **Nav:**
  - The left sidebar has the web's groups and order (`settingsNavLayout`). Groups never collapse.
  - The active item is drawn as selected. Pages with items that need the user get a small warning count badge, from `configuration.attention`.
  - The nav is the same with or without a project.
- **Page frame:**
  - A page has a header with its title, the registry's one-line description and page actions on the right, then a scrolling body of sections.
  - An inner page puts a breadcrumb in the same header (`Permissions › Read-only`). Escape returns to the list and restores its scroll position.
- **Pages not ported yet** kept their nav item with an empty state while the milestones were built; every page is ported now.
- **Deep links:** the native client gets the web's `SettingsTarget` and redirect table, so notices and the review dialog's **Details** can open a page, an item or a section.

### Layer model (Rust port)

`settings/layered.rs` ports `layered.ts` and `layer-change.ts` with their tests:

- `Layered<T> { builtin_default, user, project }`.
- `effective` returns the project's value, else the user's, else the built-in default.
- `set_layer` and `clear_layer` drop a choice equal to what it would inherit.
- `apply_layer_change` writes only the layers that changed, user first.

The project-column preference (per page, General and Tools) is stored in `local_storage.rs` under the web's key name. Override counts per page port `project-page-diffs.ts`.

### Primitives

Generic pieces go in `nerve-ui`, like the web's ui-kit page composites. They know nothing about layers:

- **`SettingsSection`:** a heading outside a bordered card, with an optional caption line. `divided` draws hairline-separated rows.
- **`FieldRow`:** title, description and a control column of fixed width. Below a width threshold it stacks (see [Rendering differences](#rendering-differences)). `ToggleRow` is a `FieldRow` with a `Switch`.
- **`RowGroup`:** a switch and the rows that refine it, as one setting.
- **`PageList` and `PageItem`:**
  - A row is an icon tile or mark, a title with badges, and one status line; a problem line replaces the status line.
  - Then meta, icon actions, the switch and a chevron. The whole row opens the item.
  - `compact` makes a single-line row. A `Radio` takes the icon slot for selectable lists.
- **`Callout`:** info, success, warning and destructive tones, with actions.
- **`EmptyState`:** already exists; it gets a `card` variant.

Layer-aware pieces go in `nerve-app/src/settings/ui/`:

- **`LayerCells`:** fixed, equal-width `[User] [Project]` cells with centred content. Labels and controls share them, so they line up.
- **`ColumnLabels`:** quiet "User" and "Project" captions with tooltips. They sit on the line above a card, never inside it. A locked column carries one lock on its label.
- **`LayerSwitches`:**
  - Two switches emitting `(layer, value)`.
  - A project-only item has an empty User slot.
  - Pending items show no switches.
  - A locked column shows a disabled switch with User's value.
- **`LayerRow` and `SplitColumns`:** a value row with wide controls. With the project column, the label spans the full width and the User and Project controls sit below in two equal halves, each `[control][↺ slot]`.
- **`ChangeIndicator`:** the ↺ that marks and resets a change. Its tooltip names the inherited value.
- **`ProjectOverrideMark`:** a small briefcase after a row title while the project column is hidden.
- **`ProjectColumnsToggle`:** the header switch "Project overrides", with a count badge hidden at 0.
- **`OriginGroup`:** a caption with the origin icon, name and count, and a tooltip saying where the group comes from. Groups are ordered Project, User, other sources, Built-in. The column labels sit at the right of the caption line.
- **`LayerEnabledTable`:** the one-row "Enabled" card under an inner page's header.
- **`LevelMenu`:** a plain button without a project, and a User/Project menu with one.
- **`TrustStateBadge` and `TrustDecisionActions`:**
  - Needs review offers Decline and Trust.
  - Trusted offers Revoke.
  - Declined offers Trust.
- **`ReviewDialog`:**
  - One queue for every kind (`configuration.review` / `decide`), with Previous and Next.
  - The body shows What it can do, Source and the change note.
  - The footer has Details, Not now, Decline and Trust, or Revoke.

### State and saving

- **User settings:**
  - A `SettingsState` entity holds the `settings.get` draft.
  - Edits merge into one pending patch and are sent with `settings.update` after a short debounce; `immediate` sends at once.
  - The server's reply replaces the draft. On error the patch stays and a notification shows.
  - `settings.updated` refreshes the draft.
  - The nav footer shows a line only when a save failed or needs a restart; saving is automatic, so it is otherwise silent, as on the web.
- **Agent configuration:**
  - Each scope's document comes from `agentConfiguration.get`.
  - Saves send `changes` and `resets` with the document's revision and digest.
  - A `conflict` result reloads the document and shows "Configuration conflict. Review and try again."
  - `agentConfiguration.changed` reloads it.
- **Default profile:** `conversationDefaults.get` and `save` per layer.
- **Others:** each page's own operations (extensions, MCP, accounts, profiles), refreshed by their events.

### Rendering differences

- **Responsive rows:** the web reacts to a container width (`@md/page`). GPUI measures the page body's width and picks the layout: below a threshold, `FieldRow` stacks and `LayerRow` stacks its halves.
- **Tooltips:** hover tips use the shared `Tooltip` primitive.
- **Controls:** selects and pickers use `Select` and `Picker`. The model choice reuses the composer's model picker with its reasoning level.
- **Persistence:** UI-only preferences use `local_storage.rs`, not the daemon.

## Pages

| Group       | Page                                          | Layers                           | Milestone |
| ----------- | --------------------------------------------- | -------------------------------- | --------- |
| Connections | Providers (+ Custom providers, Custom models) | User                             | 4         |
| Connections | Accounts                                      | User and project (index)         | 4         |
| Agent       | General (+ Titles)                            | User, Project on request         | 1         |
| Agent       | Scoped models                                 | User                             | 4         |
| Agent       | Agent profiles                                | Origin groups, LevelMenu         | 3         |
| Agent       | Sub-agents                                    | Origin groups, launch switches   | 2         |
| Agent       | Permissions                                   | User and built-in, project files | 3         |
| Agent       | Tools                                         | User, Project on request         | 2         |
| Agent       | Skills                                        | Origin groups, review pages      | 2         |
| Agent       | MCP servers                                   | Origin groups, inner page        | 2         |
| Agent       | Extensions                                    | Layered, inner page, accounts    | 3         |
| App         | Appearance                                    | User (this computer)             | 1         |
| App         | Notifications                                 | User                             | 4         |
| App         | Dictation                                     | User                             | 4         |
| App         | Read aloud                                    | User                             | 4         |
| App         | Suggestions                                   | Origin groups, project file      | 3         |
| System      | Remote access                                 | User                             | 4         |
| System      | Storage                                       | User                             | 4         |
| System      | Jobs                                          | User                             | 4         |
| System      | Advanced                                      | User (application configuration) | 4         |
| System      | About (+ Shortcuts)                           | none                             | 4         |

**Appearance** in the native client holds its own choices: the theme, which `main.rs` already stores locally, and the UI size, which is the rem size. The web's desktop options, header style and close to tray, apply only where the native shell supports them.

## Contract additions

Exports only, in `packages/contracts/scripts/export-native-client-schema.ts`, then regenerating `nerve-contracts`. Each milestone exports what its pages use:

1. `settings.get`, `settings.update`, `settings.updated`; `conversationDefaults.get`, `conversationDefaults.save` and their changed notice; `agentConfiguration.reload`; `configuration.attention`, `configuration.review`, `configuration.decide`, `configuration.decided`.
2. `mcp.servers.*` and their events; the skills and tools listing the pages read.
3. `extensions.*`, `agentProfiles.read`, `save`, `delete` and `reset`, and the suggestion operations.
4. `accounts.*`, `applicationConfiguration.*`, `backgroundJobs.*`, `maintenance.*`, `storage.*`, `speech.status` and the access operations.

## Work breakdown

1. **Foundation, General and Appearance:**
   - The Settings tab, nav with badges, page frame, breadcrumb and Escape, and the not-yet-available state.
   - The `nerve-ui` primitives and the layer-aware primitives.
   - The `layered.rs` port with tests, `SettingsState` autosave, and the agent configuration and conversation defaults state.
   - **General:** New conversations, Model and permissions, Compaction and Prompt cache, with the overrides switch, markers, ↺ and the `agent.json` trust callout. Then **Appearance**.
2. **On/off tables and trust:** Tools, Skills (with review pages), Sub-agents and MCP servers. Adds `OriginGroup`, `LayerSwitches`, `LayerEnabledTable` and the review dialog.
3. **Inner pages:** Agent profiles, Permissions, Extensions and Suggestions. Adds `EntityCard`, `LevelMenu` and the profile editors.
4. **The rest:** Providers, Accounts, Scoped models, Notifications, Dictation, Read aloud, Remote access, Storage, Jobs, Advanced and About.

Each milestone checks its pages against the web on the same dev slot, with and without a project, and with a trusted, waiting and declined project `agent.json`.

## Acceptance

- Every rule in [Settings UI patterns](../ui/settings.md) under _Layers and origin groups_ and _Provenance_ holds for the ported pages.
- Changing a value in the native client shows up in the web app and the reverse. A conflicting edit shows the conflict message instead of overwriting.
- With project A's settings tab open, switching to project B and back never writes to B.
- A project value set back to the user's value clears the override, and the override count updates.
- Ported `layered.ts` and `layer-change.ts` tests pass.

## Milestone 1 notes

- **Width thresholds** (of the page body, in rem, so they follow the UI size): a row stacks its control below the title under 28 rem, the User and Project halves stack under 30 rem. The nav becomes a row above the page when the tab is narrower than 46 rem (the web's container query).
- **Appearance** keeps the theme and UI size client-local. The native shell supports neither of the web's desktop options (header style, close to tray), so they are omitted.
- **`LayerCells` and `ColumnLabels`** are not built yet; `LayerRow` draws its own column labels. They arrive with the on/off tables of milestone 2.
- **Titles** was not built in milestones 1 to 4; its notes are under _Titles_ below.
- **User settings autosave** is in place and tested, but no ported page writes `settings.update` yet.
- **A failed write** stops the writes queued after it (the web continues).
- **User `agent.json` trust:** General shows its waiting and declined states, as [Settings UI patterns](../ui/settings.md) requires. The state comes from the attention model and `configuration.review`, because `agentConfiguration.get` reports trust for project files only.

## Milestone 2 notes

Tools, Skills and Sub-agents:

- **Sub-agents profile pages** were read-only until milestone 3 added the editors.
- **Profiles added by hand** appear only after the daemon reloads them; this is daemon behavior, the same for the web app.
- **Tools** omits the Python "In use" label: the native client has no source for that status.
- **Skills:** an edit made outside the app does not invalidate the composer's cached skill list (unchanged behavior).
- **Extensions** links (such as Add account) lead to the Extensions page, built in milestone 3.

## Milestone 3 notes

Agent profiles, Sub-agents and Suggestions:

- **One module for both profile pages** (`settings/profiles`), as on the web.
- **Change editor** is a dialog, where the web uses a popover. A tool's Configure replaces that dialog's content, because only one modal can be open.
- **`EntityCard` is not built:** no web settings page uses it, only the conversation. `LevelMenu` and `EntityRow` are in `settings/ui`.
- **Suggestion settings file:** the daemon reports no registry item and no notice for it, so the tab reads it for the nav badge.
- **No success notice** after creating a suggestion (the web shows one).
- **Not checked in the client:** choosing a model (the dev slot had no provider), a conflicting edit, and the light theme.

Permissions and Extensions:

- **Permission rules stay raw JSON** from the daemon to the editor and back, and an unknown condition is refused: a rule that loses a condition matches more calls.
- **An extension's own settings page** says it is available in the web app.

## Milestone 4 notes

Providers, Accounts and Scoped models:

- **One sign-in module** (`settings/sign_in`) serves accounts, subscriptions and extension pages.
- **Test and Delete for accounts** are on the Accounts page, as on the web; the milestone 3 stand-ins in the extension's account dialog are gone.
- **Custom provider and model sub-pages** put Add above the list, not in an untitled section header.
- **Model JSON:** the validator uses the web's messages; a syntax error has the Rust parser's wording.

App and System pages:

- **Read aloud** governs only the browser and Electron apps: this client has no speech playback. The page says so and has no voice preview. Notifications acts in this client since [native-notifications.md](native-notifications.md) steps 1–2.
- **Dictation** is real natively, and the mic opens Settings › Dictation while it cannot record, as the web's does. Until the daemon has answered, a click asks it first instead of recording.
- **Storage cleanup:** the confirmation is a step inside the dialog that lists what will be deleted; the result shows on the page and in recent activity, not as a toast.
- **Remote access:** passkeys can be listed and removed but not registered (needs browser WebAuthn), and there is no push setup. The tunnel port is saved without switching the tunnel on.
- **Application configuration** has no revision on the daemon, so a save reads it again first and writes nothing when a setting being saved changed since the page showed it.
- **Advanced:** startup timeout, heap limit and rendering options are labelled as the Electron app's; this client does not read them. Restart daemon shows only when this app started the daemon.
- **Shortcuts** lists this client's own bindings, read from the live keymap.

## Titles

Built after milestone 4, which left it out:

- **Every page and sub-page is now native**, so the not-yet-available state is gone.
- **A test result** is dropped when the title settings change, also from another client, and a late reply for old settings is ignored.
- **The sample prompt** is a copy of the contracts' `TITLE_TEST_PROMPT`, held to it by a test.

## Open questions

- **Native-only Appearance choices:** whether the theme and UI size stay client-local, as now, or become daemon settings shared with the web.
- **Resource limits cannot be saved (both clients; daemon bug, older than the native pages).** Two causes, both checked by calling `writeSettings` on a temporary home, December 2026. `applySettingsPatch` (`workbench-server/src/infrastructure/storage-bootstrap/initialize.ts`) replaces `application.resources` with the patch instead of merging it, so a save of one limit fails validation. And the values have no place on disk: `configurationWithSettings` and `settingsFromConfiguration` (`infrastructure/configuration/home-configuration.ts`) leave `resources` out, so a patch with all four values is accepted and lost. The limits always follow the automatic recommendation or the environment. **Decided (December 2026):** both clients keep the controls, disabled, with a notice that the limits cannot be changed at the moment; the default stays automatic. Making them work means storing them in the daemon's configuration file (one optional group, no database change) and merging the patch; merging alone would turn an error into a silent loss.
- **Hand-edited agent profiles.** The daemon does not watch configuration files, so an edited or added profile counts after a reload, a save or a restart, in both clients. **Recommendation:** keep it; validating on explicit reload keeps half-written files out.
