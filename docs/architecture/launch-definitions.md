# Launch catalog

> Written for the TypeScript server. Paths now name the Rust file or crate that owns the subject; names of functions and types, and the statements about them, have not been checked against it.

The launch catalog holds a project's saved commands and the folders used to organize them. The server manages the project file, and the app displays a cached snapshot. Running a saved command creates a separate execution, so users can reorganize their catalog without disturbing processes.

```mermaid
flowchart LR
  File[Project catalog file] -->|read and validate| Repository[Server repository]
  Repository -->|snapshot and revision| Cache[App catalog cache]
  Cache -->|mutation with expected revision| Repository
  Repository -->|exclusive lock and atomic replacement| File
  Repository -->|committed change via service| Invalidation[Catalog invalidation]
  Invalidation -->|refetch| Cache
```

## Configuration and execution

A **definition** is saved execution configuration, a **folder** groups catalog entries, and a **run** is one execution. The project owns its catalog at `.nerve/launches/definitions.json`, making commands and organization portable together. Runtime project identity is supplied by the enclosing project so the file can travel between installations.

Folder placement and manual order live in the same document as definitions, giving the server one source to validate. Folders supply organization only: inheriting execution settings from them would make a move change command behavior.

Moving a definition changes placement only; a running process keeps the command it started with, and edits apply to the next run.

| Concern                                    | Owner                                                                                            |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| Persisted catalog and hierarchy validation | [`launchDefinitionFileSchema`](../../crates/nerve-contracts/src/domains/launch_definition.rs)    |
| Runtime snapshot                           | [`launchDefinitionCatalogSchema`](../../crates/nerve-contracts/src/domains/launch_definition.rs) |

## Safe shared editing

A **revision** is an opaque equality token representing validated catalog content. Each management mutation includes the revision the user saw, so the server can reject stale intent rather than apply it to a changed tree. Formatting alone does not change the token.

Moves express a destination folder and an optional sibling anchor rather than client-assigned positions. This lets dragging and menu actions share the same command while the server validates and normalizes placement. Moving a folder preserves its descendants' attachment.

Writes are serialized on the canonical catalog path and replaced atomically, which revision checking alone cannot provide. Locks fail closed and are never stolen, because guessing that a writer is dead risks concurrent writes; crash-leftover locks need operator recovery. External editors do not take part in this coordination, so external edits require quiescent writers and a reload.

A committed write remains committed even if notification publication fails. The service retries notification, and clients recover by revalidation, so a failed notification does not invite duplicate creation or another repeated mutation.

| Concern                              | Owner                                                                  |
| ------------------------------------ | ---------------------------------------------------------------------- |
| Management requests and responses    | [`launchDefinitionOperationDefinitions`](../../crates/nerve-contracts) |
| Structural mutations and publication | [`LaunchDefinitionService`](../../crates/nerve-server)                 |
| Locking, validation and replacement  | [`LaunchDefinitionRepository.transact`](../../crates/nerve-server)     |
| Content-based revision               | [`launchCatalogRevision`](../../crates/nerve-server)                   |

## Client state and identity

The app caches complete project snapshots and refetches on invalidation. Subscriptions live at module/application lifetime so freshness does not depend on a mounted catalog panel. Revalidation recovers missed events. Each invalidation advances a local generation counter, so a read started before that invalidation cannot install an outdated snapshot.

Runtime identity is `(projectId, definitionId)` because project copies can retain the same portable IDs. Actions resolve within their specified project; ownership is independent of the command's working directory. Agents use the `launches` quick_script namespace ([code mode](code-mode.md), [execution](conversation-core/async-bash-and-launches.md#launch-execution-capability)); there is no launch tool. [`createLaunchesAgentPort`](../../crates/nerve-server) wraps this service's `create`, `update`, `remove`, `createFolder` and `move` for the conversation's project, so the agent never edits the file. `name`, `folder` and `before` accept the label the user sees (definition: label, or command when unlabeled; folder: label) or an id (`launchdef_`/`launchfolder_`); ambiguous names fail listing ids and folders. It reads the current revision for each write, validates input with the contract request schemas, fills ids, timestamps, scope and `order`, and refuses reads and writes while the file is invalid (the error carries the fix).

Activity is derived from catalog and run state, keeping transient execution out of portable configuration. Deleting a definition leaves its runs independently controllable. A failed catalog load cannot establish deletion, because the saved definition may simply be unavailable. General conversation status and attention are covered in [conversation state and attention](conversation-state-and-attention.md).

| Concern                                       | Owner                                                                                                                    |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| Snapshot cache and overlapping reads          | [`createLaunchCatalogCache`](../../crates/nerve-app), [`createLaunchDefinitionRevalidationGate`](../../crates/nerve-app) |
| Application-lifetime subscriptions and access | `cachedLaunchCatalog` and `invalidateLaunchCatalog` in [`nerve-app`](../../crates/nerve-app)                             |
| Agent execution selection                     | [`LaunchTool`](../../crates/nerve-server)                                                                                |

## Format versions and recovery

The catalog is a versioned project file handled by the shared service described in [project configuration versions](configuration.md#project-configuration-versions) and the [project migration README](../../crates/nerve-server). This type contributes its version chain, the empty-catalog fallback and reset. A corrupted catalog shows no launches and the server refuses mutations, so a save cannot overwrite the original.

| Concern                            | Owner                                                     |
| ---------------------------------- | --------------------------------------------------------- |
| Catalog version chain and reset    | [`nerve-server`](../../crates/nerve-server)               |
| Loading through the shared service | [`LaunchDefinitionRepository`](../../crates/nerve-server) |
| Inline notice and blocked actions  | [`LaunchConfigurationNotice`](../../crates/nerve-app)     |
| Persistence-boundary verification  | [`nerve-server`](../../crates/nerve-server)               |
| Wider persistence boundaries       | [Storage architecture](storage.md)                        |
