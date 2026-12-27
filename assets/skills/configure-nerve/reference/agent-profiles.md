# Agent profiles

A profile packages how an agent works: instructions plus settings for model, thinking, permissions, tools and skills.

- A **lead profile** shapes the agent the user talks to. The user picks it in the composer (or `/profile <name>`); agents cannot switch profiles.
- A **sub-agent profile** defines a teammate the lead can delegate to with `subagent_prompt`. The lead sees each one as `name: whenToUse` and picks by that line.
- `usableBy: "both"` makes one profile serve both roles; its settings must then fit the sub-agent limits below.

## Procedure

1. Settle the role (lead, sub-agent or both), the job and what it may do. For a sub-agent, agree on `whenToUse` with the user; the lead picks by that line.
2. Choose settings: permission rule set first (`configuration.list({ kind: "rule-set" })`), then model and thinking (pick from `configuration.describe()` `scopedModels`, the user's chosen models with their reasoning levels; if it is empty or lacks the model the user means, ask) if the user has a preference, then tools and skills. Recommend by default; require only what the purpose depends on. If no rule set gives the needed behavior, create one first (`reference/permissions.md`).
3. Write the file: user scope for a personal profile, project scope for a team one.
4. `configuration.check`, then `configuration.reload`.
5. Tell the user how to use it: a lead profile from the composer's profile picker or `/profile <name>`; a sub-agent profile is offered to the lead when delegation is on. A project profile first needs approval in Settings → Agents or Sub-agents. A profile already in use needs **Apply updated profile**.

## Common requests

- **Read-only teammate** (reviewer, researcher): a sub-agent profile requiring `read_only`, like the example under "File". It can read and search but not run commands.
- **Teammate that also runs certain commands** (a reviewer that runs the tests): a user rule set that allows exactly those commands and denies the rest (`reference/permissions.md`, "Rule set file"), required by a sub-agent profile. Rule sets exist only at user scope, so put the profile at user scope too; a project profile requiring it would break for teammates who lack the rule set.
- **A different way for the main agent to work**: a lead profile with instructions, plus a rule set or tool settings only if the purpose depends on them.

## Built-in profiles

Lead: `coding` (the default), `planning`, `lead` (coordinates sub-agents), `forge` (configures Nerve). Sub-agent: `explore` (read-only research), `developer` (autonomous implementation). `configuration.list({ kind: "agent-profile" })` lists them with the user's and the project's, and which are shadowed.

A user or project file with the same name replaces a built-in completely. To adjust one, copy its intent into a new file rather than expecting a merge.

## File

User: `<home>/agent/agent-profiles/<name>.json`. Project: `<project>/.nerve/agent-profiles/<name>.json`. Both wait for the user's approval in Settings → Agents or Sub-agents; until then the profile cannot be selected and `subagent_prompt` to it fails. Name the profile and the page when you hand over. A rule set it requires must be approved too. The file name is the profile `name` plus `.json`.

Project files carry an extra top-level `"version": 3`. In a user file, drop that line from the example below.

```json
{
  "version": 3,
  "schemaVersion": 1,
  "name": "reviewer",
  "label": "Reviewer",
  "whenToUse": "Review a finished change for bugs, missing tests and convention breaks; reports findings, edits nothing.",
  "usableBy": "subagent",
  "instructions": "Review the change you are given. Read the diff and the code around it, and report findings ordered by severity with file paths and line numbers. Do not edit files.",
  "recommendations": { "reasoningLevel": "high" },
  "requirements": { "permissionRuleSetId": "read_only" }
}
```

## Fields

After writing, `configuration.check` reports any field that does not match. The generated schema (`reference/schemas/agent-profile.schema.json`) is for a diagnostic you cannot resolve.

| Field             | Required | Value                                                                                                                                                                                                                                           |
| ----------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schemaVersion`   | yes      | `1`                                                                                                                                                                                                                                             |
| `name`            | yes      | Lowercase letters and digits in hyphen-separated words, at most 32 characters; equals the file name.                                                                                                                                            |
| `label`           | no       | Display name, 1–80 characters, trimmed.                                                                                                                                                                                                         |
| `whenToUse`       | yes      | 1–200 characters, trimmed. For sub-agents this is what the lead chooses by: name the kind of task and the outcome.                                                                                                                              |
| `usableBy`        | yes      | `"lead"`, `"subagent"` or `"both"`.                                                                                                                                                                                                             |
| `instructions`    | yes      | Added to the agent's system prompt; at most 16 KiB. May be empty for a settings-only profile.                                                                                                                                                   |
| `enabled`         | no       | Sub-agent profiles only: `false` makes the profile unavailable to leads by default (the user can enable it per conversation). Default `true`.                                                                                                   |
| `recommendations` | no       | Settings object: values used unless the conversation chooses otherwise.                                                                                                                                                                         |
| `requirements`    | no       | Settings object: values enforced while the profile is applied; the user's own choice is kept underneath and returns when they switch profile.                                                                                                   |
| `extensions`      | no       | `{ "recommendations"?: {...}, "requirements"?: {...} }` keyed by extension id, each `{ "version": <settings version>, "enabled"?: boolean, "settings"?: {...} }`. Use only when the user asks for it, with the extension's documented settings. |

Unknown keys make the file invalid. The same setting may not appear in both `recommendations` and `requirements`.

Recommend when the profile has a sensible default the user may change (model, thinking). Require when the profile's purpose depends on it (a review profile that must stay read-only).

## Settings object

All fields optional; include only what the profile needs.

| Field                 | Value                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `model`               | `{ "provider": "<provider id>", "modelId": "<model id>" }`. Take both from `configuration.describe()` `scopedModels`, the models the user chose to work with; never guess an id.                                                                                                                                                                                                                                    |
| `reasoningLevel`      | `off`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`. A level the model does not support is a conflict when required.                                                                                                                                                                                                                                                                                        |
| `permissionRuleSetId` | Id of a built-in or user rule set (`reference/permissions.md`).                                                                                                                                                                                                                                                                                                                                                     |
| `compaction`          | Any of `auto` (boolean), `profile` (`aggressive`, `balanced`, `conservative`, `custom`), `customTriggerPercent` (integer 60–90), `triggerTokenLimit` (integer 20000–10000000 or `null`; compacts at this token count when it comes before the percent).                                                                                                                                                             |
| `retry`               | Any of `enabled` (boolean), `maxRetries` (integer ≥ 0), `baseDelayMs` (integer > 0).                                                                                                                                                                                                                                                                                                                                |
| `cacheWarming`        | Any of `enabled` (boolean), `mode` (`streaming`: only while a tool, command or sub-agent runs; `idle`: also while waiting for the user). On with `streaming` by default.                                                                                                                                                                                                                                            |
| `toolOutputClearing`  | Any of `enabled` (boolean), `mode` (`aggressive`, `balanced`, `conservative`: about 5,000, 10,000 or 20,000 tokens of recent output kept). Replaces older large tool output in model context with a note naming its saved file. Off by default.                                                                                                                                                                     |
| `tools`               | Per tool, each entry non-empty: `python_exec` `{ enabled?, settings?: { interpreterPath? } }`; `web_search`, `web_fetch`, `quick_script` `{ enabled }`; `bash` `{ settings: { shellPath?, maxTimeoutMs? (1000–3600000), autoPromotion?: { enabled, afterMs } } }`. Lead only: `plan_present` `{ enabled?, settings?: { approvalProfile: <lead profile name> } }`, `subagents` `{ enabled }` (delegation on or off). |
| `skills`              | Per source (`file`, `nerve`, `agentBrowser`, `browserValet`), an object of skill name to `true` or `false`, e.g. `{ "file": { "release-notes": false } }`. Profiles cannot set `skills.defaults`.                                                                                                                                                                                                                   |
| `subagents`           | Lead only: per sub-agent profile name, `{ enabled?, model?, reasoningLevel? }` (non-empty) to turn a teammate on or off or give it a launch model.                                                                                                                                                                                                                                                                  |

Sub-agent profiles (`usableBy` `subagent` or `both`) may not use `tools.plan_present`, `tools.subagents` or `subagents`.

## How sub-agents become available

Every available profile usable as a sub-agent is offered to leads automatically (unless `enabled: false`), but only in conversations where delegation is on (`tools.subagents.enabled`, the Delegation switch in Capabilities, or a lead profile that requires it, like `lead`).

Rules every sub-agent follows regardless of its profile:

- It cannot ask the user, present plans, or delegate further.
- Its rule set must be enabled and contain no enabled `prompt` rule, or creating it fails. Use `read_only`, `autonomous` or a user rule set built that way; `supervised` and `planning` are refused.
- User and project overlays of its rule set apply to it, and one that prompts makes it wait for the user. Approvals given in the lead's conversation do not apply to it.
- It freezes its configuration when created. Profile edits apply to sub-agents created afterwards, not to running ones.

## Writing good profiles

- Sub-agent `whenToUse`: specific enough that the lead picks it for the right tasks and not others ("Review a finished change…", not "Helps with code").
- Instructions: the role, how to approach the work, and what the final report must contain. Sub-agents do not see the lead's conversation, so instruct them to report findings with evidence (paths, commands run).
- Keep permissions as narrow as the purpose allows, and require them when the purpose depends on them.

## Renaming or removing a profile

The file name is the profile's identity. To rename, write the new file with the new `name` and delete the old file; to remove, delete the file (back up first, see the loop in `../SKILL.md`). Then remove or rename the entries that name the old profile under `subagents` in `<home>/config/agent.json` and `<project>/.nerve/config/agent.json`; `configuration.reload` reports any left as `missing-profile` warnings. A renamed profile is new content and waits for the user's approval again.

## Applying changes

A conversation that already uses a profile keeps a snapshot of it. After editing a profile, the user applies the new version with **Apply updated profile** (or switches to the profile again). New conversations and new sub-agents use the current file after `configuration.reload`.
