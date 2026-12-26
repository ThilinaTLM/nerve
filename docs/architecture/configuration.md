# Scoped configuration

Configuration exists at three scopes: user files under `NERVE_HOME`, project files under `.nerve/`, and files in a conversation's data directory. `crates/nerve-config` loads, resolves and saves them; the shapes are in `crates/nerve-contracts`. SQLite owns conversation identity, history and working directory, and credentials stay with their own owners ([storage](storage.md)).

| Setting                 | Stored in                                                         | How scopes combine                                                               |
| ----------------------- | ----------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| Agent preferences       | `config/agent.json` at each scope                                 | Fields inherit; profiles add recommendations and requirements                    |
| Creation preferences    | `config/conversation-defaults.json`, user and project             | Chooses the starting profile only                                                |
| Extension settings      | `config/extensions.json` at each scope                            | Manifest default, user, project, profile, conversation                           |
| Agent profiles          | `agent/agent-profiles/`, `.nerve/agent-profiles/`                 | A project profile replaces one of the same name; applying it saves a snapshot    |
| Permissions             | Built-in and `config/rule-sets/`, `config/permissions.json`       | One rule set plus its overlays ([permissions](permissions.md))                   |
| MCP servers             | `config/mcp.json`, user and project                               | An approved project entry replaces a user entry of the same name                 |
| Launch definitions      | `.nerve/launches/definitions.json`                                | Project only ([launch catalog](launch-definitions.md))                           |

The `configure-nerve` skill carries a JSON schema for each file; a test (`crates/nerve-contracts/tests/skill_schemas.rs`) keeps them equal to the types.

## Saving and applying

- A save checks the document's revision and the file's digest, then replaces that one file atomically. A stale edit is rejected. Several files are not one transaction.
- A missing optional file means inheritance. A missing conversation document blocks that conversation, because defaults would discard its choices.
- There are no file watchers. A hand edit applies on reload, on restart or when the file is next loaded. A reload never replaces a valid loaded version with an invalid file.

| Change                                   | Takes effect at                                         |
| ---------------------------------------- | ------------------------------------------------------- |
| Model, prompt, tools, request options    | The next provider request                               |
| Profile switch                           | The next request after the conversation document commits |
| Sub-agent launch choices                 | When the child is created; existing children keep theirs |
| Permissions                              | Each tool call, also after an approval wait             |

Running tools and requests in flight are not changed.

## Project file versions

Home upgrades never touch project files. Each project file type has a version and is converted when it is loaded (`crates/nerve-config/src/project`):

| File                                  | Result                                                                        |
| ------------------------------------- | ----------------------------------------------------------------------------- |
| Current and valid                     | Used                                                                          |
| Older                                 | Converted, written back; the original goes to quarantine in the home          |
| Invalid, or conversion failed         | Left unchanged; a safe fallback applies and writes are refused until reset    |
| Newer than this installation          | Read only, never reset                                                        |

A conversion keeps an approval only when the exact original bytes were approved.

## Extension settings

`config/extensions.json` holds, per extension, a version, an optional `enabled` and settings. The extension's manifest declares the fields and which scopes each allows. A project file counts only while trusted ([trust](trust.md)). Entries of extensions that are not registered, and entries of a newer version, are kept and not rewritten. Accounts are not settings: they are rows in the database and settings refer to them by id ([extension platform](extension-platform.md)). A sub-agent resolves the settings once, at creation.

## MCP servers

Only the user's `config/mcp.json` and the project's `.nerve/config/mcp.json` are read, both in the common `mcpServers` shape. Every entry needs approval before anything starts or connects. On/off is not part of the entry: it is in the agent settings' `mcpServers` map. `${secret:<name>}` in an entry reads the credential store; a project entry reaches only its project's secrets, and secret values are replaced in everything the server returns. Tool lists are cached in `cache/mcp`, so searching does not start a server ([code mode](code-mode.md)).

## Reporting problems

Each kind of configurable thing reports its state and diagnostics in one shape (`crates/nerve-config/src/resources`). The agent's `configuration` namespace reads that report; `check` reads the disk and changes nothing, `reload` validates before it activates. Items waiting for review or not working are listed in the bell, where the user can open them or ask the agent to fix or upgrade them. Nothing is approved that way.

The agent can edit and reload configuration, but cannot approve, consent or add credentials ([trust](trust.md)).

## Invalid configuration

It affects only what depends on it. A file with a fallback uses it and shows a notice; a required one blocks the affected execution until it is reloaded or repaired. A repair is previewed and applied only on confirmation, backs up the original bytes and grants no trust. Home settings documents are covered by [settings health](storage.md#settings-health); network settings by [access](access.md#network-settings).
