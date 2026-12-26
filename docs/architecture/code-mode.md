# Code mode

`quick_script` lets the agent do multi-step integration and file work in one tool call. The agent writes a script; it runs in a sandbox with no ambient authority, and every external effect is a **host call** checked against policy, so batching does not widen what policy allows. It is the only route to the Jira, Confluence, diagram and image generation integrations.

```mermaid
flowchart TD
  S[Script] --> C[Scan for risk and operations]
  C --> A[Admit: rule or user approval]
  A --> R[Run in QuickJS]
  R --> H[Host call]
  H --> P[Check declared risk and policy]
  P -->|Allowed| X[Run method]
  P -->|Refused| E[Coded error]
  X --> R
  E --> R
  R --> O[Text and details]
```

| Tool           | Use for                         | Runs                                         |
| -------------- | ------------------------------- | -------------------------------------------- |
| `quick_script` | Integrations and file utilities | Sandboxed JavaScript; effects via host calls |
| `python_exec`  | General Python scripting        | Local Python; not a security boundary        |
| `bash`         | Builds, git, processes          | Local shell                                  |

## Where it lives

| Concern                               | Code                                                                                                          |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Sandbox engine                        | [`nerve-sandbox`](../../crates/nerve-sandbox/src/lib.rs)                                                      |
| Registry, discovery, executor, limits | [`quick/`](../../crates/nerve-extensions/src/quick/mod.rs)                                                    |
| Runtime namespaces                    | [`runtime/`](../../crates/nerve-extensions/src/runtime/mod.rs), declared in `crates/nerve-extensions/js/sdk/` |
| Script scan and risk scale            | [`script/`](../../crates/nerve-extensions/src/script/mod.rs)                                                  |
| Nested authorization                  | [`broker.rs`](../../crates/nerve-server/src/adapters/extensions/broker.rs)                                    |
| Extensions and their `ctx`            | [extension platform](extension-platform.md)                                                                   |

## Sandbox

Each script gets a fresh QuickJS runtime with limits on memory, time, output and SDK calls ([`limits.rs`](../../crates/nerve-extensions/src/quick/limits.rs); the default timeout is in `executor.rs`). The script has no filesystem, network or imports; what it can use is listed at the start of the tool description ([`description.rs`](../../crates/nerve-extensions/src/quick/description.rs)).

## Configuration

`tools.quick_script.enabled` is a switch, on by default. The extension namespaces it offers come from the [extension settings](configuration.md#extension-settings); the runtime's own namespaces are always there. A call into a disabled or unconfigured namespace fails with the reason and fix. The description lists configured namespaces only and never availability, so a credential change does not touch the prompt prefix.

## Permissions

See [permissions](permissions.md) for the general model. There are two levels.

**Script level.** Admission reads the script text for SDK calls; the riskiest one decides ([`classifier.rs`](../../crates/nerve-extensions/src/script/classifier.rs)). The scale is read < external read < workspace write = external write < destructive. Anything the scan cannot follow (aliasing, bracket access, `eval`, `globalThis`, a computed request method) counts as destructive. The approval lists what was found. [Operation rules](permissions.md#quick-script-operations) may decide the script only when the scan is complete and it makes no `web.*`, `files.*` or `image` call; those are checked as direct tools.

The scan is a heuristic. The nested level is what protects.

**Nested level.** Each host call is admitted against current policy:

- An SDK operation is checked as `quick_script` with the operation (`jira.issues.create`) and its targets, so operation and resource rules match it.
- `web.fetch` and `files.*` are checked as the direct tools (`web_fetch`, `find`, `grep`, `read`, `write`, `edit`), so their URL and path rules apply unchanged.
- A deny always holds. When a call needs approval, a script the **user approved** may make calls up to the risk they approved. A script a **rule allowed** has nothing to spend, so the call is refused.

A method whose declared risk is below that of the check it runs fails, so a declaration cannot understate an effect.

## SDK

Each method has one declaration (signature, risk, authorization, parsing, implementation). The prelude, the scan, discovery and `sdk.describe` all read it ([`registry.rs`](../../crates/nerve-extensions/src/quick/registry.rs)). An undeclared risk is destructive.

| Namespace                                                                     | What it does                                            |
| ----------------------------------------------------------------------------- | ------------------------------------------------------- |
| `files`                                                                       | Workspace files, including batch `edit`                 |
| `artifacts`                                                                   | The conversation's own files; never checked by policy   |
| `image`                                                                       | `image(handle)` chain: inspect, resize, save            |
| `web`                                                                         | `web.fetch`                                             |
| `extensions`                                                                  | Reload and report installed extensions                  |
| `configuration`                                                               | Check, activate and explain configuration               |
| `launches`                                                                    | The project's launch catalog and runs                   |
| `mcp`                                                                         | Tools and resources of configured MCP servers           |
| `libraries`                                                                   | `XLSX`, `Papa`, `docx`, `mammoth`, `PptxGenJS`, `JSZip` |
| `sdk`                                                                         | Discovery                                               |
| `search`, `atlassian`, `jira`, `confluence`, `storage`, `diagram`, `imagegen` | From built-in extensions                                |

Installed extensions add their own namespaces, labelled with the extension so the agent knows whose text it reads.

### `extensions` and `configuration`

`extensions.reload(id)` re-reads one installed extension and returns its status; `extensions.status(id)` returns state, source, folder, versions, consent, switch, diagnostics and recent errors. Neither grants consent.

`configuration.check(scope)` validates the files of the user or the project without activating them, and `reload(scope)` activates the valid ones. `describe`, `list`, `tools.list` and `explain` read what is in effect; `explain` returns the decision a tool call would get without running it. None writes a file or grants trust ([configuration](configuration.md)).

### `launches`

The agent manages launches through the server, so it does not edit `definitions.json` by hand. `start` and `restart` resolve the definition and are then checked as the `bash` command they run; `stop` is an external write; catalog changes are writes ([launch definitions](launch-definitions.md)).

### `mcp`

Servers come from `config/mcp.json` of the user and the project (the `mcpServers` shape). Nothing starts or connects before the user approved that exact entry ([trust](trust.md)). MCP tools are not direct tools: a fixed set of methods reaches every server, so the tool list does not change with a server's tools. `tools.call` is destructive, because Nerve cannot know a tool's effect; rules can still allow one tool by its target. Idle connections are closed ([`mcp/`](../../crates/nerve-extensions/src/mcp/mod.rs)).

### Discovery

The tool description is a short, cache-stable index. `sdk.list`, `sdk.describe`, `sdk.search` and `sdk.docs` give the detail. Their text shares one budget per run; past it the full text goes to an artifact ([`discovery.rs`](../../crates/nerve-extensions/src/quick/discovery.rs)). Doc topics are Markdown files with limits filled from the code.

### Namespace design

- Use the service's own vocabulary; take names where IDs are awkward.
- A namespace is the unit of availability. An extension never adds methods to another's.
- `namespace.resource.verb`, with shared verbs (`get`, `list`, `search`, `create`, `update`, `delete`).
- One options object; unknown options fail with the valid names.
- Lists are arrays; a limit that cuts says how to get the rest.
- Errors list valid values. Writes report what they changed.
- Offer a raw `request()` rather than a method per endpoint.

## Results

The result text is written for the model: what the script printed, the value of its last expression (or `return`), errors, what was written or changed, calls that failed or were still running, and a status line when the run did not complete. A failed or timed-out script still returns a result with a non-zero exit code. The per-call records in `details` are for the tool card: calls, timings and edit diffs.

Printed values are formatted to save tokens (arrays of objects as tables) and long strings, arrays and values are cut with a note; [tool-result projection](tool-result-projection.md) bounds what reaches the model.

Errors reach the script as `e.code` from a closed set ([`error.rs`](../../crates/nerve-extensions/src/quick/error.rs)). An `UNAUTHORIZED` ends the run.

## Artifacts

`artifacts.*` uses the conversation's `quick-script/` folder; a handle is `artifact:<name>`. Methods that take a file accept a handle or a workspace path. The folder is copied when the conversation is forked.

`files.edit` reads every file and resolves every edit before writing anything, restores written files if a write fails, and refuses a file that changed since it was read ([`edits.rs`](../../crates/nerve-extensions/src/runtime/edits.rs)).

## Cancellation and restart

Cancelling the call stops the sandbox and in-flight host calls; finished calls are not undone. `quick_script` is not safe to replay, so a call running at a restart settles with an unknown outcome instead of running again ([tool-call lifecycle](conversation-core/tool-call-lifecycle.md)).
