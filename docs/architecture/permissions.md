# Permissions

Permissions decide whether a tool call runs, needs the user's approval or is denied. Policy is data; tools only say what they touch. It controls what is admitted and is not a sandbox.

| Term      | Meaning                                                                                        |
| --------- | ---------------------------------------------------------------------------------------------- |
| Baseline  | Built-in rules added to every lead conversation                                                |
| Rule set  | The selected policy (`crates/nerve-tools/assets/rule-sets/` and `config/rule-sets/`)           |
| Overlay   | Extra rules for one rule set, at user, project or conversation scope                           |
| Guardrail | A prompt or deny rule that outranks ordinary rules and later grants                            |
| Target    | A normalized path, command or resource the call affects                                        |

## Flow

```mermaid
flowchart TD
  T[Tool call] --> N[Normalize arguments and targets]
  N --> E{Evaluate selected policy}
  E -->|Allow| S[Record the decision]
  E -->|Ask| A[User reviews]
  A -->|Once| R[Check again]
  A -->|Always allow| O[Write a rule into an overlay]
  O --> R
  R --> S
  E -->|Deny| D[Record and refuse]
  A -->|Reject| D
  S --> X[Execute]
```

- A lead's policy is Baseline, the rule set, then the user, project and conversation overlays of that rule set. An overlay belongs to one rule set, so a grant under one does not leak into another.
- An allow rule must cover everything the call touches. Unnormalizable arguments and unreadable policy block the call.
- Policy is checked again after an approval wait and after a restart. A changed target needs new approval.
- The decision and its reason are stored with the call.
- Sub-agents use an allowed rule set without Baseline or overlays, and a rule set with an enabled `prompt` rule cannot be chosen for them ([delegation](conversation-core/delegation.md)).

## Trust and broken files

Rule sets and overlays need [trust](trust.md). Untrusted project overlays are left out with a diagnostic. A valid version that was loaded stays in force when a later edit is invalid. A file that was never usable blocks the calls that need it; resetting a broken project overlay removes it. `crates/nerve-config/src/permissions` loads and validates these files and reports warnings (unknown tool name, unbounded allow and others) that never block.

## Risk and shell commands

A tool has a category that rules match on: `read`, `external_read`, `write`, `external_write`, `destructive`, or unknown (shell commands). `external_write` (Jira, Confluence, image generation) is separate from `write`, so allowing workspace writes allows nothing outside the machine.

Shell commands are judged per invocation (`crates/nerve-tools/src/policy/shell`). Wrappers are unwrapped. A command counts as read only when each part is a listed read command (`git` by subcommand and flags) and is not on the list of commands that write or run other code.

## Quick script operations

A script is one call, and each SDK call it makes is checked again as an operation (`jira.issues.create`) with resource targets such as `jira:issue/APP-12` (`policy/operation.rs`). A rule that denies an operation the script will use denies the script. A script that the rules would not allow as a whole is admitted when operation rules allow every operation in it and outrank the script rule. Nested calls cannot open an approval. See [code mode](code-mode.md).

A change that widens what a rule matches is security sensitive.
