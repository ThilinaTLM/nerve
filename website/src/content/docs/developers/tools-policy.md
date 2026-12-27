---
title: Tools and approval policy
description: Understand the tool manifest, execution lifecycle, risk decisions, and profile and permission restrictions.
sidebar:
  order: 4
---

The contracts and tool manifest define the agent-callable catalog. Definitions declare schemas, risk traits, availability, and parallel/sequential execution. Executors return bounded content plus artifacts/transcripts when needed.

## Local versus host tools

Local executors cover files/search, Bash/Python, web fetch and the `quick_script` sandbox. Its SDK namespaces (Jira, Confluence, search, diagrams, image generation) and the `web_search` and `explain_image` tools come from built-in [extensions](/developers/extensions/#built-in-extensions) and are checked per operation. `nerve-core` handlers own questions, asynchronous sub-agent delegation and plan review. The server supplies host integrations, including the `launches` SDK namespace for user-defined run configurations.

Accepted calls use the durable core tool lifecycle. File mutations serialize per path. Python remains finite; Bash can return immediately in the background or promote after its configured foreground limit. `async_bash` manages conversation-owned runs; `launches.*` in `quick_script` manages separate workbench launch instances; `start` and `restart` are authorized as the `bash` command they run, so command policy decides them, and a script calling them classifies as destructive. The script scanner covers these runtime namespaces (`launches`, `configuration`, `extensions`, `sdk`) as well as extension namespaces. Async Bash queues completion notices instead of requiring polling. Agent-started launches queue exit notices when they finish naturally while the daemon retains their in-memory ownership; cancelled launches suppress those notices, and launch ownership does not survive restart. See [tool output lifecycle](/developers/tool-output-lifecycle/) for the execution states, durable/live event split, and output budgets.

## Policy decisions

The server evaluates one selected permission rule set, with internal Baseline rules underneath. Four are built in:

- **Read-only** (`read_only`) allows interaction, local inspection, external reads (by risk, such as web fetch and Jira reads), and sub-agent delegation, then denies other capabilities;
- **Supervise** (`supervised`) allows interaction and local inspection, then prompts for other capabilities, external reads included;
- **Auto** (`autonomous`) allows valid requests unless a scoped overlay or guardrail replaces the decision;
- **Draft** (`planning`) allows research (including external reads), interaction, sub-agent delegation, and plan-file writes, prompts for local analysis commands, and denies other mutations;
- custom user rule sets (`<NERVE_HOME>/config/rule-sets/<id>.json`) can define another ordered policy; all enabled sets appear in the permission picker.

Sub-agents can't use a rule set that asks for approval, because the lead agent handles them and nobody would answer. They use Read-only, Auto, or your own rule set without such rules.

Sub-agent delegation under Read-only and Draft is not tied to the lead's profile: a lead may assign any profile, and each sub-agent runs under its own profile's rule set.

The permission engine combines manifest metadata, normalized arguments and targets, the selected rule set, and matching overlays to produce `allow`, `prompt`, or `deny`. A prompt becomes a durable Workbench approval interaction. Multi-target calls are automatically allowed only when the winning allow rule covers every relevant target.

## Rule-set-scoped overlays

User, project, and conversation overlays are each bound to exactly one permission rule set. A Draft grant does not affect Supervise or Auto. Sub-agents use the user and project overlays of their own rule set. Ownership scopes still determine precedence within that rule set: conversation replaces project, project replaces ordinary user rules, and user guardrails cannot be overridden.

User overlays are stored under `<NERVE_HOME>/config/permissions.json`; project overlays are stored under `<project>/.nerve/config/permissions.json`; conversation overlays are stored with managed conversation data. Each scope uses one atomic document containing groups shaped as `overlays: [{ ruleSetId, rules }]`, rather than one file per rule set. The complete project document digest must be trusted before any project group is active.

Durable approval choices retain the permission rule set captured when the call was evaluated. Changing a conversation's selected rule set while an approval is pending cannot redirect the saved grant. A missing, malformed, disabled or incompatible selected policy blocks dependent execution with a configuration-blocked Retry/Cancel interaction; it never falls back to Baseline. Retry re-reads configuration.

Rules can match tool names/groups, risks, validated arguments, and canonical path or URL targets. Portable path matchers use rooted POSIX patterns such as `src/**`; external host-specific paths use exact argument matching. Rules apply to Nerve's corresponding tools and are not an operating-system sandbox.

Allow and deny exceptions name a core tool. Extension tools are targeted by operation instead: use tool `quick_script` with the operation as the rule, for example `search.web` or `jira.issues.*`. An exception that names an extension tool such as `web_search` is rejected as not a core tool. The read-outside-the-machine risk is `external_read`; the Read-only and Draft rule sets allow it, and external writes (`jira.issues.update`, `imagegen.generate`) match the `external_write` risk, which rule sets treat separately from `unknown` (shell commands). Stored records that say `network` read as `external_read`.

`quick_script` is admitted as one call whose risk is the highest risk the script text can reach; anything the scan can't follow counts as destructive. Each SDK call it then makes is authorized again as a nested request. A deny always holds, a script a user approved may spend calls up to the risk they approved, and a script a rule allowed may not make calls that need approval. `web.*` and `files.*` calls keep the direct-tool route (`web_fetch`, `web_search`, `read`, `write`, `edit`). See [code mode](https://github.com/ThilinaTLM/nerve/blob/main/docs/architecture/code-mode.md#permissions).

Execution admission rechecks current policy even after approval; approval cannot defeat a later denial. After restart, not-yet-started calls are re-captured and re-admitted, and a changed target needs fresh approval. Frozen child preferences do not freeze current authorization.

## Distinctions

Git/GitHub Workbench actions are HTTP routes, not manifest tools. Agents use Git through Bash. Agent Browser is imported skill guidance, not a tool. UI confirmations for direct Git/PR actions are outside agent tool lifecycle.

:::caution
Tool policy is application authorization, not process/container isolation. Bash, Python, project instructions, and credentials remain powerful local capabilities.
:::

## Next steps

- [Tool reference](/reference/tools/)
- [Security model](/operations/security/)
