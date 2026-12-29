# Trust and consent

Some project and user files run code or change what agents may do. Nerve uses one only after the user has approved its exact content. Built-in resources need no approval. Approving a single tool call is [permissions](permissions.md), not trust.

## Rules

1. Every decision is a row in the `trusted_resource` table. There are no trust files: a file an agent's tools can edit must not grant trust.
2. A decision is bound to a digest of the content.
3. Only the user decides. No agent tool, `quick_script` method or extension API reaches a deciding operation; a test (`crates/nerve-server/src/rpc/tests/configuration.rs`) lists those operations and fails when a new one that mentions trust is not classified.
4. A missing or unreadable row, a changed digest or a decline leaves the resource unused.
5. Nothing of the resource runs or applies before trust.
6. Who made the change matters, not where the file is. A change made in Nerve's own screens keeps trust; a change by the agent, a script, `git pull` or an editor needs review.

Limit: the decisions are in `data/nerve.sqlite`, which an agent with an unrestricted shell can write. Trust stops accidents and casual prompt injection, not a hostile agent with a shell.

## States

| State          | Meaning                                  | Used | Asks for attention |
| -------------- | ---------------------------------------- | ---- | ------------------ |
| `needs_review` | No decision for this content             | No   | Yes                |
| `trusted`      | The user trusted exactly this content    | Yes  | No                 |
| `declined`     | The user declined it, whatever it is now | No   | No                 |

`crates/nerve-config/src/trust` owns the mapping from a row to a state. A decline does not depend on the content, so a `git pull` does not ask again.

## Kinds

| Kind                  | Resource and what the digest covers                                               |
| --------------------- | --------------------------------------------------------------------------------- |
| `permissions`         | A permission overlay file                                                         |
| `permission_rule_set` | A user rule set file                                                              |
| `capabilities`        | `agent.json`, and a project's `capabilities.json` and `extensions.json`           |
| `agent_profile`       | A profile file                                                                    |
| `prompt_suggestion`   | A suggestion file                                                                 |
| `prompt_template`     | A project's template file; a user's own needs no approval                         |
| `skill`               | Every file of a skill folder, since a skill can tell the agent to run its scripts |
| `extension`           | An installed extension's built files, with a snapshot of what was granted         |
| `mcp_server`          | One entry of an `mcp.json` as written; variables and secrets are not expanded     |

The kinds are `TrustedResourceKind` in `nerve-contracts`; the column is checked in code, so a new kind needs no table change.

## Review

`configuration.review` returns what an item can do in plain words and the files it comes from; `configuration.decide` records the decision on the digest that was reviewed and refuses a stale one. Waiting items show in the bell, in a marker over the transcript and on their Settings page.

An MCP server saved in Settings and a project template saved in the template dialog are approved as written, because the form shows the whole entry.

While a changed user permission file or `agent.json` waits, the last version this process trusted stays in effect, so its guardrails are not lost. After a restart with no trusted version, tool calls that need it are blocked until the review.

## Extension consent

The granted snapshot lists network origins, account kinds with their OAuth scopes, namespaces, direct tools and interface contributions. Any change to the built files asks again; the review of an update lists only the new grants. Credential code is part of the consent: a stored credential is handed only to code the user approved ([extension platform](extension-platform.md)). Sign-in and account changes are operations of the signed-in app only.

## Changing this

- A new kind: add it to the contracts, define its digest, and keep every agent surface away from the decision.
- Changing what a digest covers makes existing approvals stop matching.
