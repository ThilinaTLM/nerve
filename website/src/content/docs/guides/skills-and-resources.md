---
title: Skills and project resources
description: Give agents reusable instructions with AGENTS.md and skills, and turn skills on or off.
sidebar:
  order: 12
---

Add instructions that agents follow in every run: project guidance in `AGENTS.md`, and reusable skills for specific tasks.

## Add project guidance

Put an `AGENTS.md` file in your project root, and optionally in subfolders, to describe conventions, commands, and constraints. Nerve reads the root file and the files of each folder down to the conversation's working directory. It doesn't read files above the project, and there is no user-level `AGENTS.md`; for guidance in every project, write a user skill. To add text to the system prompt for one project, use `.nerve/APPEND_SYSTEM.md`.

You can open and edit these files from the **Files** panel. Changes apply from the next run; a request already sent isn't rewritten.

## Add a skill

A skill is a Markdown file with a name and a description, which the agent reads only when it is relevant.

1. Create a folder such as `.agents/skills/release-notes/` in your project. Use `.nerve/skills/` for Nerve-only skills, or `~/.agents/skills/` to use a skill in every project.
2. Add a `SKILL.md` file with a `description`. The folder name, in lowercase with hyphens, is the skill's name.
3. Open **Settings → Skills** to confirm Nerve found it.

To get started quickly, switch to the **Forge** profile and ask the agent to create a skill for you. It uses the built-in **skillsmith** skill, which also improves, reviews, and generalizes skills you have. If you want, a skill can collect notes while agents use it; ask for a retro to fold them into the skill as one change you review. The same profile [builds extensions](/guides/build-extensions/).

Enable the built-in **prompt-engineering** skill to have the agent write, review, or debug prompts, tool descriptions, and `AGENTS.md` files for your own agents.

If two skills share a name, the project's wins over your own. The [resource reference](/reference/resources/) lists the exact order and discovery rules.

## Make a project ready for agents

Turn on the built-in **agentify** skill in **Settings → Skills** and ask the agent to agentify your project. It inspects the project, shows you one plan, and after you confirm converts what you have into this structure:

| Place            | Holds                                                                                              |
| ---------------- | -------------------------------------------------------------------------------------------------- |
| `docs/`          | How the system is built and why, business rules, and runbooks, kept short                          |
| `local/`         | Proposals, test evidence, and scratch work, ignored by Git                                         |
| `AGENTS.md`      | Commands and rules, and where to find the rest                                                     |
| `.nerve/skills/` | Optional skills for jobs in this project, such as `qa`, `debug`, `db-use`, or `production-release` |

If your project is a folder with several repositories, `docs/` and `local/` go in that folder and each repository gets its own `AGENTS.md`. Ask again later to update the docs, write or retire a proposal, or audit the setup.

## Turn skills on or off

Open **Settings → Skills** to see each skill's source and switch it on or off without deleting its file.

- Skills you write are on by default, but a skill isn't offered to the agent until you approve it. A new or changed user or project skill shows **Needs review** in **Settings → Skills**, where you see every file in its folder with scripts marked. Built-in skills need no approval, and a skill you save in Settings stays approved.
- Built-in Nerve skills and Agent Browser or Browser Valet guidance are off by default; the **Forge** profile turns on **configure-nerve**, **skillsmith**, and **prompt-engineering**. Enabled ones add their name and description to the agent's instructions.

Use **User** scope to set defaults for all projects and **Project** scope to share overrides with your team. Source labels explain why a value is on or off, and **Reset** removes an override so the value is inherited again. A profile can also turn skills on or off for conversations that use it.

## Good to know

- Skills with invalid files are skipped and shown with a diagnostic in Settings.
- Set `disable-model-invocation: true` in a skill to keep it available when you apply it explicitly, without advertising it to the agent.
- Manual edits to configuration files need a restart or an explicit Reload; Settings changes apply from the next run.
- Sub-agents keep the skills they started with and don't pick up later changes.
- Older `.pi` folders are not loaded. Move their contents to `.nerve/` and `.agents/skills/`.

:::caution
Skills and project instruction files are instructions for the model. A repository can ask for tools, credentials, network calls, or destructive actions. Review unfamiliar resources before raising permissions above supervised.
:::

## Next steps

- [Resource and skill precedence](/reference/resources/)
- [Agent Browser integration](/integrations/agent-browser/)
- [Browser Valet integration](/integrations/browser-valet/)
- [Security model](/operations/security/)
