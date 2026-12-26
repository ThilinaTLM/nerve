# Launch catalog

The launch catalog holds a project's saved commands and the folders that organize them. The server manages the file and the app shows a cached copy. Running a command creates a separate run, so reorganizing the catalog does not disturb processes.

```mermaid
flowchart LR
  File[".nerve/launches/definitions.json"] -->|read and validate| Server
  Server -->|catalog + revision| App
  App -->|change with expected revision| Server
  Server -->|lock and atomic replacement| File
  Server -->|changed notice| App
```

| Concern                         | Code                                                                                              |
| ------------------------------- | ------------------------------------------------------------------------------------------------- |
| File shape                      | [`launch_definition.rs`](../../crates/nerve-contracts/src/domains/launch_definition.rs)           |
| Changes and revision            | [`definitions.rs`](../../crates/nerve-workspace/src/launches/definitions.rs)                      |
| Agent changes                   | [`agent.rs`](../../crates/nerve-workspace/src/launches/agent.rs)                                  |
| Runs                            | [`runs.rs`](../../crates/nerve-workspace/src/launches/runs.rs)                                    |
| Lock and atomic replacement     | [`files.rs`](../../crates/nerve-config/src/project/files.rs)                                      |
| App cache and tree              | [`launches/`](../../crates/nerve-app/src/launches/mod.rs)                                         |

## Catalog and runs

A **definition** is a saved command, a **folder** groups entries, and a **run** is one execution. The file lives in the project, so it travels with it. Folders only organize: they set nothing for their definitions, so moving an entry never changes what it runs. An edit applies to the next run.

## Safe shared editing

The **revision** is a hash of the catalog's content. Each change names the revision the user saw, and the server refuses a stale one. Writes are locked and replaced atomically. A lock is never stolen, so one left by a crash must be removed by hand. Editors outside Nerve take no part in this.

The app refetches the catalog on a change notice and ignores a read that started before it.

## Agents

Agents use the `launches` namespace of `quick_script` ([code mode](code-mode.md), [execution](conversation-core/async-bash-and-launches.md#launch-execution-capability)); there is no launch tool. Entries are named by the labels the user sees, or by id when a label is ambiguous. The server fills ids, timestamps and order, and refuses reads and writes while the file is invalid.

## Format and recovery

The file is a versioned [project file](configuration.md#project-file-versions). An invalid file shows no launches and refuses changes, so a save cannot overwrite it.
