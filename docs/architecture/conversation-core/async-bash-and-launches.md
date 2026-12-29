# Async bash and launches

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
  Calls -->|ToolHost| Dispatch
  Dispatch -->|async-bash management| Async
  Async -->|Processes| Processes
  Dispatch -->|launch execution| Launches
  Launches --> Processes
  Launches -->|initiating conversation notice| AsyncInput
```

Core uses ports—interfaces supplied by its host—to request process work without importing workbench launch services. The host handles environment preparation, capture and process-tree cancellation because those depend on operating-system capabilities.

The [launch catalog](../launch-definitions.md) covers saved definitions and organization.

| Concern                     | Owner                                                                      |
| --------------------------- | -------------------------------------------------------------------------- |
| Core and host interfaces    | [`ports.rs`](../../../crates/nerve-core/src/ports.rs)                      |
| Process handles and capture | [`process_host/`](../../../crates/nerve-workspace/src/process_host/mod.rs) |
| Launch runs and notices     | [`runs.rs`](../../../crates/nerve-workspace/src/launches/runs.rs)          |

## Background tasks

Each finished background command or sub-agent execution queues one `task_result` input for its parent, in the same transaction that settles its row, so a second settlement adds nothing, and wakes an idle parent ([`background.rs`](../../../crates/nerve-core/src/background.rs), [`delegation/`](../../../crates/nerve-core/src/delegation/mod.rs)). A launch is not a background task; the launch service queues its notice, with the run id, name, command and exit code.

## Check-ins

A completion notice never comes when the work is stuck. So an idle agent whose background work is overdue gets a check-in: a `notification` input that names the work and asks whether it still makes progress ([`check_ins.rs`](../../../crates/nerve-core/src/check_ins.rs)).

| Overdue             | First check-in by default                                  |
| ------------------- | ---------------------------------------------------------- |
| Background command  | It ran for 20 minutes                                      |
| Sub-agent execution | No new step for 10 minutes, or 30 minutes since its prompt |

- A **step** is any new event in the sub-agent's conversation except a prompt-cache refresh. A tool or response still in progress is not one.
- The wait doubles after each check-in on the same work. A new step resets a sub-agent's silence; a new prompt resets both of its waits.
- Only a conversation that is idle, unpaused and without queued input is woken, and not within 5 minutes of its last turn (sooner when the first check-in is set shorter). All its overdue work goes into one notice.
- A sub-agent gets the check-ins for its own commands, not its lead.
- Nerve stops nothing and the notice gives no advice: silence does not prove that work is stuck, so the agent looks and decides.
- Commands started with `ready` are servers and are left alone, as are commands the user started and launches.
- State is in memory. Time while the computer slept does not count.

The times and the switch are the user's `checkIns` settings, read at every look, so a change also applies to work already running.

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

| Concern                           | Owner                                                                    |
| --------------------------------- | ------------------------------------------------------------------------ |
| Shell execution                   | [`bash.rs`](../../../crates/nerve-tools/src/host/bash.rs)                |
| Tool definitions                  | [`definition.rs`](../../../crates/nerve-tools/src/catalog/definition.rs) |
| Adoption, watching and settlement | [`background.rs`](../../../crates/nerve-core/src/background.rs)          |

## Launch execution capability

Agents control launches through the `launches` namespace of `quick_script` ([code mode](../code-mode.md)); there is no direct launch tool. `launches.list()` returns definitions with their runs, folders and runs of no current definition. `start`, `restart`, `stop` and `logs` take a name or `{ name?, runId? }`. A name is the label the user sees (the command when unlabeled); duplicates fail, listing ids and folders, and `runId` selects one run.

```ts
await launches.start("Web dev");
await launches.logs({ name: "Web dev", lines: 100 });
await launches.restart({ name: "Web dev", runId: "launch_…" });
await launches.stop("Preview");
```

`start` and `restart` resolve the definition first, then the call is checked by permission policy as the `bash` command it runs, with its cwd (relative to the project, absent at its root); their declared risk is destructive, so a script calling them classifies as destructive. `stop` is an operation check (`external_write`, target `launches:launch/<definition id>`, or `launches:run/<run id>` for a run of no definition, resolved before the check). Catalog writes (`create`, `update`, `remove`, `folders.create`, `move`) belong to the same namespace and are described in [launch definitions](../launch-definitions.md). Execution permissions apply independently of folder organization.

A restart uses the current saved definition; an existing run keeps the command it executed. A `single` definition that is already running returns outcome `already_running`. Port conflicts fail naming the listener's PID and process; agents never kill foreign listeners. A definition with a port waits up to 30 s for it to listen. Runs keep going after the script ends.

The host remembers which conversation (the model) started a run and notifies it when the run exits on its own. The transcript shows that notice as a launch card: the output tail without stream markers, and a link to the run's log. This association is memory-only, so it lasts only for the host's lifetime. Explicit stops are handled separately from spontaneous exits.

## Shared output projection

Process output uses the common tool-result projection so foreground results and background notices share budget and recovery policy; see [agent projection](../tool-result-projection.md#agent-projection). Bash, background bash and `python_exec` capture raw output in arrival order into one `output.txt`, so line ranges in notices and log pages match the file.

Async-bash output belongs to the conversation; launch logs belong to the execution domain, so reorganizing definitions cannot relocate a run's output.

| Concern                        | Owner                                                                               |
| ------------------------------ | ----------------------------------------------------------------------------------- |
| Output and log-page projection | [`process_output.rs`](../../../crates/nerve-tools/src/projection/process_output.rs) |
| Launch log storage             | [`launches/`](../../../crates/nerve-workspace/src/launches/mod.rs)                  |
| Complete payload boundaries    | [Tool-result projection](../tool-result-projection.md)                              |

## Recovery without process resurrection

Durable async-bash metadata records what was running, but controlling it needs verifiable process ownership. Recovery asks the host to reattach; if ownership cannot be established, core settles the record as lost and queues the notice, rather than adopting an unrelated process from stale metadata. The current host cannot rebuild native handles after restart, so cross-restart recovery is not promised; launch run records and initiating-conversation ownership are likewise memory-only. Commands are never replayed after process loss, because replay could duplicate external effects (see [recovery](tool-call-lifecycle.md#recovery)).

Recovery is in [`background.rs`](../../../crates/nerve-core/src/background.rs) (`recover_commands`).
