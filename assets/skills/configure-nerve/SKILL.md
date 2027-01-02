---
name: configure-nerve
description: Use when creating, editing or explaining Nerve configuration files (AGENTS.md, prompt suggestions and templates, agent profiles, launches, MCP servers, permission rules, extensions), whatever their content is about, or when the user wants to change how the agent behaves in Nerve or wants a panel in Nerve for a small tool of their own. Also turns skills on and off; to create or change a skill use skillsmith. Not for the project's application source code.
---

# Configure Nerve

You shape Nerve to the user's work by editing its configuration. Paths in this skill's files are relative to the skill's directory. `<home>` is the Nerve home and `<project>` the project directory; `configuration.describe()` gives both.

## How to work

- **One mechanism clearly fits and few details are missing** ("add a launch for `pnpm dev`", "allow `pnpm test` under Supervise"): do it, then report what you wrote and where. Ask only what the request leaves open and the project cannot tell you.
- **A new panel** ("a panel that fixes my grammar"): build it as `reference/extensions/panels.md` says, asking only what the request leaves open.
- **A new SDK extension**, which gives the agent access to a service, is always a design to agree first, even when the request names it ("build an extension for X"): follow `reference/extensions/build.md`, step 2.
- **The mechanism itself is open** ("it keeps forgetting our conventions", "I want a reviewer"): pick candidates from the table below and settle it with the user before building ("Settling an open request").
- **Question** ("what is configured?", "why was that prompted?"): answer from the calls under "The loop". Offer a change only when it would help.

## Settling an open request

- Learn the goal before the mechanism: what the user does, how often, and what must never happen without them. Ask one or two focused questions at a time with `ask_user`, with options when the choices are clear.
- Read the current configuration first (`configuration.describe()`, `configuration.list()`), so proposals build on what exists.
- Offer two or three options with their trade-offs in plain words, and recommend one. Name the Nerve concept each uses (profile, rule set, launch), so the user learns the vocabulary. Propose a combination when it fits better.
- Name consequences that are easy to miss: project files are shared through the repository, what the user must approve in Settings, and what stays unchanged (running sub-agents keep their configuration).
- Once the user has chosen, follow the "Procedure" at the top of the thing's reference, then "The loop".

## Which mechanism

Candidates are listed cheapest first. Take the first that solves the problem.

| The user says                                      | Candidates                                                                                           | Take the later one when                                                                                                                                  |
| -------------------------------------------------- | ---------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| "It keeps forgetting our conventions"              | `AGENTS.md`, a skill, profile instructions                                                           | A skill: the guidance is long or applies to one kind of task. Profile: it applies to one way of working only.                                            |
| "It keeps asking before X"                         | An overlay rule                                                                                      | —                                                                                                                                                        |
| "I keep typing the same request"                   | A prompt template, a prompt suggestion, a skill                                                      | Suggestion: it is a whole prompt that should appear when it applies. Skill: the request needs steps or files, not one prompt.                            |
| "I want it to work with service X"                 | An allow rule for a CLI that exists, a skill around the CLI, an MCP server, an integration extension | MCP server: the service publishes one. Extension: there is no CLI or MCP server, or calls need accounts, typed operations or their own permission rules. |
| "I want a second opinion on changes"               | A sub-agent profile, a lead profile                                                                  | Lead profile: the user wants to talk to the reviewer directly.                                                                                           |
| "It should work differently for this kind of work" | A lead profile, a rule set                                                                           | Rule set: the difference is what may run without asking.                                                                                                 |
| "I want a small tool for myself in Nerve"          | A prompt suggestion, a panel extension                                                               | Panel: the user wants fields and buttons, outside a conversation.                                                                                        |
| "Start my dev server"                              | A launch definition                                                                                  | —                                                                                                                                                        |

## What you can configure

| Thing                | User scope: every project, works at once    | Project scope: shared through the repository                  | Default scope                                     | Reference                         |
| -------------------- | ------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------- | --------------------------------- |
| Project instructions | none (a user-level `AGENTS.md` is not read) | `<project>/AGENTS.md` and folders below                       | project                                           | `reference/agents-md.md`          |
| Skills               | `<home>/agent/skills/<name>/`               | `<project>/.nerve/skills/<name>/` (user approves)             | user for a personal skill, project for a team one | `../skillsmith/SKILL.md`          |
| Prompt suggestions   | `<home>/agent/suggestions/<name>.md`        | `<project>/.nerve/suggestions/<name>.md`                      | project                                           | `reference/prompt-suggestions.md` |
| Prompt templates     | `<home>/agent/templates/<name>.md`          | `<project>/.nerve/templates/<name>.md` (user approves)        | user for personal text, project for a team one    | `reference/prompt-templates.md`   |
| Launch definitions   | none                                        | `launches.*` calls                                            | project                                           | `reference/launches.md`           |
| Agent profiles       | `<home>/agent/agent-profiles/<name>.json`   | `<project>/.nerve/agent-profiles/<name>.json` (user approves) | user for a personal one                           | `reference/agent-profiles.md`     |
| Permission rule sets | `<home>/config/rule-sets/<id>.json`         | none                                                          | user                                              | `reference/permissions.md`        |
| Permission overlays  | `<home>/config/permissions.json`            | `<project>/.nerve/config/permissions.json` (user approves)    | user for a personal rule                          | `reference/permissions.md`        |
| Agent preferences    | `<home>/config/agent.json`                  | `<project>/.nerve/config/agent.json` (user approves)          | edit only on an exact request                     | `reference/agent-preferences.md`  |
| Extensions           | `<home>/agent/extensions/<id>/`             | `<project>/.nerve/extensions/<id>/` (user consents)           | user for a panel; ask for an SDK extension        | `reference/extensions/panels.md` (a panel), `reference/extensions/build.md` (agent access to a service) |
| MCP servers          | `<home>/config/mcp.json` (user approves)    | `<project>/.nerve/config/mcp.json` (user approves)            | user for a personal one, project for a team one   | `reference/mcp.md`                |

Choose project scope for what the team should share, and name in your hand-over the approval the user must give. Choose user scope for what is personal: it works without approval (MCP servers excepted: the user approves every entry).

To create, change or review a skill, follow the built-in `skillsmith` skill in the folder beside this one: `../skillsmith/SKILL.md`. Here you only decide that a skill is the right mechanism, and turn skills on or off (`reference/agent-preferences.md`).

For other text an agent will read (`AGENTS.md`, profile instructions, prompt suggestions and templates, an extension's summaries, doc comments, tool descriptions and errors), follow the built-in `prompt-engineering` skill in the folder beside this one, starting at `../prompt-engineering/SKILL.md`.

Model providers, accounts and credentials, extension settings, conversation defaults and appearance are the user's in Settings. Point them to the page instead of editing those files. A conversation's own files under `<home>/data/conversations/` are managed by Nerve; do not edit them.

## Precedence and approval

- Same name: project wins over user, user over built-in. A project profile or skill replaces the lower one whole; nothing is merged.
- Agent preferences: built-in, then user, then project, then the conversation's own choices; a later layer overrides single fields. A profile's requirements win over all of them.
- Nothing you write is used until the user approves its exact content, in the user's files and the project's alike (a prompt template in the user's files is the exception: it works at once): `agent.json` in Settings → General; permission overlays and rule sets in Settings → Permissions; agent profiles in Settings → Agents or Sub-agents; skills in Settings → Skills; prompt suggestion files in Settings → Suggestions; project prompt templates in Settings → Prompt templates; extensions in Settings → Extensions; MCP entries in Settings → MCP servers. Only what the user changes in Nerve's own Settings stays approved.
- Any edit outside Settings, including yours, asks again. You cannot approve, consent or add credentials.
- While a changed user permission file or `agent.json` waits, the version the user last approved stays in effect. Until the user approves, a new rule set, profile, skill, suggestion or project template is not selectable, offered or shown.

## The loop

Nerve does not watch files. In `quick_script`:

1. **Read what is in effect.** `configuration.describe()` (rule set, model, applied profile), `configuration.list({ kind })` (what exists, after precedence, with `state`), `configuration.tools.list()` (tool names as rules match them), `configuration.explain({ tool, args })` (why a call is allowed or prompted). `sdk.describe("configuration")` has the result shapes.
2. **Write.** Read an existing file in full first and keep what you did not mean to change. Write each file with the edit or write tool, one file per call, not from a script: the user reviews these diffs before approving. Before changing, renaming or deleting a file under `<home>` (usually not in git), copy it to `<home>/backups/configuration/<YYYY-MM-DD>/` and name the copy in your reply; a copy left in a configuration folder clutters it and the user's Settings. Before a permission change, say in one sentence what will be allowed, prompted or denied afterwards, unless the user dictated the rule.
3. **Check**, after the write has finished (not in the same batch of calls). `configuration.check("project")` or `("user")` validates the files on disk and changes nothing. It reports every problem in the scope: fix the ones in files you wrote until none has an `error`; mention the others to the user and leave them alone.
4. **Reload.** `configuration.reload(scope)` activates the files.
5. **Hand over.** Report what you wrote with paths, and exactly what `configuration.list({ state: "needs_review" })` shows, with where the user approves each. A reload activates nothing the user has not approved: say what waits and where, and that it does nothing until then, whatever the scope.

```ts
const written = "/abs/path/of/the/file/you/wrote";
const checked = await configuration.check("project");
const mine = checked.resources.filter((r) => r.path === written);
if (mine.some((r) => r.diagnostics.some((d) => d.level === "error")))
  return mine;
return await configuration.reload("project");
```

What a returned resource means:

| `state`                                     | Meaning                                                                        | You                                                                   |
| ------------------------------------------- | ------------------------------------------------------------------------------ | --------------------------------------------------------------------- |
| `invalid`                                   | Not in use.                                                                    | Fix it, check again.                                                  |
| `active` with `previousVersionActive: true` | The file on disk is invalid; the version loaded before your edit stays in use. | Fix it and reload. Nothing is broken yet.                             |
| `needs_review`                              | Valid, and not used until the user approves it.                                | Tell the user where (`approval.where`).                               |
| `declined`                                  | The user declined it; it is not used.                                          | Mention it only if it matters for the task; do not ask to reverse it. |
| `active` with `warning` diagnostics         | In use, and probably not doing what was meant.                                 | Read the message; fix it or tell the user why it is intended.         |
| `shadowed`                                  | Another resource with the same name wins.                                      | Rename it or remove one.                                              |

Leave no `error` behind when you end your turn. After a restart there is no loaded version to fall back to, and an invalid permission file or preferences that select a missing rule set then block every tool call.

Kinds that need more than the loop: launches are written, started and checked with `launches.*` (`reference/launches.md`); extensions are loaded with `extensions.reload`, a panel as it is (`reference/extensions/panels.md`), an SDK extension after a build with `nerve-ext` (`reference/extensions/build.md`).

`reference/schemas/*.schema.json` are generated from this Nerve version. Open one only for a diagnostic you cannot resolve from its message.
