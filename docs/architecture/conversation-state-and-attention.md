# Conversation state and attention

Users must notice when a conversation needs them or has finished, including conversations they have not opened and requests from sub-agents. The server owns configuration and execution truth; the client turns it into editing controls, activity indicators and attention signals.

```mermaid
flowchart TD
    Core["Engine: status and summary"] -->|conversation.changed| Summaries["Client summaries"]
    Summaries --> Activity["Row activity"]
    Summaries --> Edges["Attention edges"]
    Edges --> Delivery["Sound, system notification"]
    Edges --> Unseen["Unseen results (this session)"]
    Unseen --> Activity
    Activity --> Surfaces["Rows, tabs, bell island"]
```

| Concern                                | Code                                                                                         |
| -------------------------------------- | -------------------------------------------------------------------------------------------- |
| Status and execution transitions       | [`status.rs`](../../crates/nerve-core/src/status.rs)                                         |
| Summary publication                    | [`unit.rs`](../../crates/nerve-core/src/unit.rs)                                             |
| Composer state and configuration       | [`composer/state.rs`](../../crates/nerve-app/src/composer/state.rs)                          |
| Row activity                           | [`activity.rs`](../../crates/nerve-app/src/activity.rs)                                      |
| Attention rules (app)                  | [`attention/policy.rs`](../../crates/nerve-app/src/attention/policy.rs)                      |
| Delivery                               | [`attention/delivery.rs`](../../crates/nerve-app/src/attention/delivery.rs)                  |
| Bell island                            | [`views/attention/`](../../crates/nerve-app/src/views/attention/mod.rs)                      |
| Web Push                               | [`access/push/`](../../crates/nerve-server/src/access/push/mod.rs)                           |

## Composer and drafts

The composer reads configuration and does not define its policy. A saved conversation shows the effective configuration from the server and saves with revision checks. A draft holds only sparse overrides, resolved by the server; opening it creates no conversation.

The first send creates the conversation, turns the draft tab into it, then sends the input. If creation fails the draft stays; if sending fails the error shows in the new conversation. See [configuration](configuration.md).

## Execution status

The server derives the stored status from execution events, open tool calls and input processing, so clients never interpret the transcript for it. An unresolved approval or question is `waiting`; otherwise live work is `running`; otherwise the latest uncleared failure or interruption applies; otherwise `idle`. Clearing a status records when, so only newer events show again. Marking a conversation completed is a separate flag.

## Summaries across the tree

Two summary fields are computed on read and stored nowhere:

- `pendingWork`: running background commands, queued waking input, or working descendants.
- `pendingInput`: the oldest unanswered request in the conversation or its descendants.

A change publishes the conversation and every ancestor, so a sub-agent's request shows on the root row.

## Attention

An **edge** is a change between two summaries of a root conversation: a new pending request, a failure or interruption, or a finish. A turn that ends while sub-agents or commands still work is not a finish. Only the most urgent edge counts, in that order. Sub-agents never notify directly. Loading the list and reconnecting only set a baseline. After the user presses Stop, the resulting edge is silent.

| Presence                                   | Delivery                        |
| ------------------------------------------ | ------------------------------- |
| Watching the conversation                  | Nothing                         |
| Using the app on something else            | Sound                           |
| Window not focused, or no recent input     | Sound and system notification   |

The app has no toasts. Mute silences sounds and notifications for an hour; rows and the bell still update. Clicking a desktop notification opens the conversation.

A finished, failed or interrupted result the user did not watch stays marked **unseen** until they open the conversation. The mark is not saved.

## Two levels waiting for the user

| Level        | What waits                                    | Where it shows                                   |
| ------------ | --------------------------------------------- | ------------------------------------------------ |
| Trust        | Configuration that needs review ([trust](trust.md)) | Bell island and a marker in the conversation |
| Conversation | A question, approval or plan review           | Bell island                                      |

Trust comes first. A new item arrives on the island for a few seconds, then the island stays compact until it is answered; **Later** hides trust items until a new one arrives. See [the island](../ui/design-system.md) for its design.

The dock badge counts requests waiting for input. It exists on macOS and on Linux docks that read the Unity launcher signal, not on Windows.

## Web Push

Paired phones get the same edges while the app is closed. Each client reports whether it is active or muted; the daemon pushes only when no client is either ([`push/`](../../crates/nerve-server/src/access/push/mod.rs)). The daemon has its own copy of the edge rules in `access/push/attention.rs`; change both together. Subscriptions are stored on the device record and removed with it, and signed with keys in `secrets/vapid-keys.json`. Payloads carry ids, titles and the project name, never transcript content.

## Limits

Unseen marks, mute and Stop suppression live in one window. There is no notification deduplication between devices and no replay of events missed while disconnected.
