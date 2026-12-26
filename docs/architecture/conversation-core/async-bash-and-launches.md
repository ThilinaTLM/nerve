# Async bash and launches

> Written for the TypeScript server. Paths now name the Rust file or crate that owns the subject; names of functions and types, and the statements about them, have not been checked against it.

Async bash lets an agent continue working while a shell command runs in the background. Launches let users and agents execute saved project commands, such as a development server. Conversation core tracks conversation-owned background work, while the workbench host owns operating-system process handles and project launch execution.

## Two owners of process work

An **async-bash record** tracks background command work for a conversation. A **launch definition** is saved project configuration; a **launch run** is one execution of it. Both paths supervise processes, but their lifetimes and persistence belong to different domains so a project's servers do not become conversation-owned work.

| Concern          | Async bash                                 | Launch                                                     |
| ---------------- | ------------------------------------------ | ---------------------------------------------------------- |
| Lifecycle owner  | Conversation core                          | Workbench launch domain                                    |
| Durable state    | Async-bash records and conversation assets | Project definitions and log files                          |
| In-memory state  | Host process handles and core watchers     | Run records and initiating-conversation ownership          |
| Agent completion | Queued conversation input                  | Host queues a notice while it retains initiating ownership |

```mermaid
flowchart TB
  subgraph Core[Conversation core]
    Calls[Tool-call lifecycle]
    Async[Async-bash records and completion inputs]
    AsyncInput[Core input queue]
  end
  subgraph Host[Workbench host]
    Dispatch[Host-tool adapter]
    Processes[Process handles and capture]
    Launches[Launch service and supervisor]
  end
  Calls -->|ToolHostPort| Dispatch
  Dispatch -->|async-bash management| Async
  Async -->|ProcessPort| Processes
  Dispatch -->|launch execution| Launches
  Launches --> Processes
  Launches -->|initiating conversation notice| AsyncInput
```

Core uses ports—interfaces supplied by its host—to request process work without importing workbench launch services. The host handles environment preparation, capture and process-tree cancellation because those depend on operating-system capabilities.

The [launch catalog](../launch-definitions.md) covers saved definitions and organization.

| Concern                  | Owner                                                                                     |
| ------------------------ | ----------------------------------------------------------------------------------------- |
| Core/host interfaces     | `ProcessPort` and `ToolHostPort` in [`ports.rs`](../../../crates/nerve-core/src/ports.rs) |
| Host-tool composition    | [`createToolHostPort`](../../../crates/nerve-server)                                      |
| Background task settling | [`BackgroundTaskService`](../../../crates/nerve-core)                                     |
| Launch execution         | [`LaunchService`](../../../crates/nerve-workspace/src/desktop/launch.rs)                  |

## Background tasks

Async bash and background sub-agents share one settle path, [`BackgroundTaskService`](../../../crates/nerve-core). A `TaskRunner` per kind ([bash](../../../crates/nerve-core), [sub-agent](../../../crates/nerve-core)) supplies recovery, a terminal description for outcomes it did not observe, and persistence; the service owns waiting, cancellation, startup recovery and transactional settling. Settling announces one parent-facing `task_result` input ([`buildTaskNotice`](../../../crates/nerve-core)) carrying the task kind, outcome and asset ids, deduplicated by a stable input id and waking an idle parent. Launches are not background tasks; the host queues their notice itself, as a `task_result` of kind `launch` that carries the run id, name, command and exit code.

## Async-bash lifecycle

A shell command may finish in the foreground, start explicitly in the background, or be **promoted**: the foreground call returns while the same process continues as tracked background work. Promotion adopts the existing process and open output files so subsequent reads do not rely on a stale copy. When promotion is disabled, foreground execution instead uses an explicit timeout.

```mermaid
stateDiagram-v2
  state "Notice queued" as NoticeQueued
  [*] --> Foreground: ordinary call
  [*] --> Running: explicit background
  Foreground --> Settled: exit or timeout
  Foreground --> Running: promoted, same process adopted
  Running --> Exited
  Running --> Cancelled
  Running --> Lost
  Exited --> NoticeQueued: committed with terminal state
  Cancelled --> NoticeQueued: committed with terminal state
  Lost --> NoticeQueued: committed with terminal state
  Settled --> [*]
```

Terminal state and its completion notice commit in one transaction (see [data model](data-model.md#durability-and-identity)); the agent does not poll. Pause and delivery rules are in the [input queue](input-queue.md).

Conversation stop/delete and host shutdown participate in cancellation. A foreground return caused by promotion leaves the background command running because that return transfers tracking rather than ending execution. Readiness checks observe the background command; failure to become ready does not itself terminate it.

Descriptions, arguments and settings stay in the tool definitions so agent-facing guidance remains authoritative in one place.

| Concern                                         | Owner                                                                                         |
| ----------------------------------------------- | --------------------------------------------------------------------------------------------- |
| Settings-derived shell contract                 | [`buildBashToolDefinition`](../../../crates/nerve-tools)                                      |
| Shell execution mechanics                       | [`bash.rs`](../../../crates/nerve-tools/src/host/bash.rs)                                     |
| Adoption, watching and transactional settlement | [`AsyncBashService`](../../../crates/nerve-core/src/store/async_bash.rs), especially `finish` |
| Management adapter                              | [`createAsyncBashTools`](../../../crates/nerve-core)                                          |
| Process tool schemas and action risk            | [`processToolDefinitions`](../../../crates/nerve-tools)                                       |

## Launch execution capability

Agents control launches through the `launches` namespace of `quick_script` ([code mode](../code-mode.md)); there is no direct launch tool. `launches.list()` returns definitions with their runs, folders and runs of no current definition. `start`, `restart`, `stop` and `logs` take a name or `{ name?, runId? }`. A name is the label the user sees (the command when unlabeled); duplicates fail, listing ids and folders, and `runId` selects one run.

```ts
await launches.start("Web dev");
await launches.logs({ name: "Web dev", lines: 100 });
await launches.restart({ name: "Web dev", runId: "launch_…" });
await launches.stop("pnpm preview"); // command fallback for an unlabeled definition
```

`start` and `restart` resolve the definition first, then the call is checked by permission policy as the `bash` command it runs, with its cwd (relative to the project, absent at its root); their declared risk is destructive, so a script calling them classifies as destructive. `stop` is an operation check (`external_write`, target `launches:launch/<definition id>`, or `launches:run/<run id>` for a run of no definition, resolved before the check). Catalog writes (`create`, `update`, `remove`, `folders.create`, `move`) belong to the same namespace and are described in [launch definitions](../launch-definitions.md). Execution permissions apply independently of folder organization.

A restart uses the current saved definition; an existing run keeps the command it executed. A `single` definition that is already running returns outcome `already_running`. Port conflicts fail naming the listener's PID and process; agents never kill foreign listeners. A definition with a port waits up to 30 s for it to listen. Runs keep going after the script ends.

The host remembers which conversation (the model) started a run and notifies it when the run exits on its own. The transcript shows that notice as a launch card: the output tail without stream markers, and a link to the run's log. This association is memory-only, so it lasts only for the host's lifetime. Explicit stops are handled separately from spontaneous exits.

Selection and execution preparation live in [`nerve-server`](../../../crates/nerve-server) and notification ownership in [`nerve-server`](../../../crates/nerve-server). Run policy, restart and cancellation live in the launch service linked above.

## Shared output projection

Process output uses the common tool-result projection so foreground results and background notices share budget and recovery policy; see [agent projection](../tool-result-projection.md#agent-projection). Bash, background bash and `python_exec` capture raw output in arrival order into one `output.txt`, so line ranges in notices and log pages match the file.

Async-bash output belongs to the conversation; launch logs belong to the execution domain, so reorganizing definitions cannot relocate a run's output.

| Concern                                  | Owner                                                                                                                                        |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Output and log-page projection           | `projectProcessOutput` and `projectProcessOutputPage` in [`process_output.rs`](../../../crates/nerve-tools/src/projection/process_output.rs) |
| Capture files and stored results         | [`nerve-tools`](../../../crates/nerve-tools); [`AsyncBashService`](../../../crates/nerve-core/src/store/async_bash.rs)                       |
| Launch log storage                       | [`LaunchRepository`](../../../crates/nerve-server)                                                                                           |
| Complete payload and consumer boundaries | [Tool-result projection](../tool-result-projection.md)                                                                                       |

## Recovery without process resurrection

Durable async-bash metadata records what was running, but controlling it needs verifiable process ownership. Recovery asks the host to reattach; if ownership cannot be established, core settles the record as lost and queues the notice, rather than adopting an unrelated process from stale metadata. The current host cannot rebuild native handles after restart, so cross-restart recovery is not promised; launch run records and initiating-conversation ownership are likewise memory-only. Commands are never replayed after process loss, because replay could duplicate external effects (see [recovery](tool-call-lifecycle.md#recovery)).

Recovery policy lives in `AsyncBashService.recover`; host reattachment is implemented by [`CoreProcessHost`](../../../crates/nerve-server).
