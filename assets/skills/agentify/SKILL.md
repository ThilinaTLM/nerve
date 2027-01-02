---
name: agentify
description: "Use when the user wants to agentify a project, meaning make it ready for coding agents to work in, or to update or audit that setup: `docs/` (architecture, decisions, business rules, runbooks), the git-ignored `local/` (proposals, QA evidence, scratch), `AGENTS.md` files, and project skills such as qa, debug, db-use or production-release. Also use to write or retire a proposal, or record a decision. Not for building AI agents or AI features into an app, installing dependencies, or writing user-facing docs."
---

# Agentify

Give a project one standard structure, so that an agent that has never seen it can find what it needs, work safely and check its own work without reading the whole codebase.

| Place            | Holds                                                              | In Git |
| ---------------- | ------------------------------------------------------------------ | ------ |
| `docs/`          | What is true now: how the system is built and why, business rules, runbooks | yes, when the root is a Git repository |
| `local/`         | Work in progress: proposals, QA evidence, scratch                  | never  |
| `AGENTS.md`      | How to work here: commands, rules, and where the above is          | yes    |
| `.nerve/skills/` | How to do a recurring job: QA, debugging, releases                 | yes    |

Each fact has one home. Code holds the details, and docs hold what the code cannot tell.

**Root** means the repository root. In a workspace of several repositories (`api/`, `web-app/`, `mobile/` side by side), it means the folder above them: `docs/`, `local/` and `.nerve/skills/` exist only there, and each repository has an `AGENTS.md` of its own.

## Pick the mode

| The user wants                                                           | Mode         |
| ------------------------------------------------------------------------ | ------------ |
| The project agentified, or its docs and agent files created or cleaned up | Set up       |
| Docs updated after a change; a decision recorded that is already built   | Update       |
| An idea, feature or redesign written down before it is built             | Propose      |
| A proposal removed because it shipped or was rejected                    | Retire       |
| Docs, agent files or structure checked                                   | Audit        |
| A skill for a job in this project                                        | `reference/project-skills.md` |

## What to read when

Paths are relative to this skill's directory.

| Before you                                     | Read                                                                      |
| ---------------------------------------------- | ------------------------------------------------------------------------- |
| Write or change any file below                 | "Rules of thumb" in `../prompt-engineering/SKILL.md`                      |
| Write or change `docs/`                        | `reference/docs.md`                                                       |
| Create or move anything in `local/`            | `reference/local.md`                                                      |
| Write or retire a proposal                     | `reference/proposals.md`                                                  |
| Write or change an `AGENTS.md`                 | `reference/agent-files.md`, then `../prompt-engineering/reference/instruction-files.md` |
| Suggest project skills                         | `reference/project-skills.md`                                             |
| Create or change a skill the user picked       | `../skillsmith/SKILL.md`                                                  |

Where they differ, this skill decides structure, ownership and length, and the other two decide wording and skill format.

## Set up

The result is the standard structure and nothing beside it. Whatever the project has now (other doc layouts, proposal folders, notes, agent files) is material: take what is still true and useful, put it in its place, and remove the rest. Leave no compatibility notes, no pointers to old places, and no remarks on what earlier documents said; contradictions go in your report.

Open work found in notes and TODO files becomes a proposal with the status `Draft`, or an open question in a related one.

**1. Inspect, and change nothing.** With read-only sub-agents for a large project, collect:

- the layout: one repository, several in a workspace, or a monorepo; whether the root is in Git; components with their own toolchain;
- every document and agent file, what links to it (also from code and CI), and whether what it says matches the code;
- commands that work: build, test, lint, run;
- invariants with their reasons, business rules, risky areas, project terms, open work;
- jobs that come back, as candidates for project skills.

Code beats docs. Note each contradiction.

**2. Show one plan and ask once.** In your message, list what you will create, and for each existing document or agent file whether it is moved, merged, rewritten, kept or deleted. Then ask with `ask_user`, in one batch and only the questions that apply:

- Go ahead with the plan? Let the user exclude anything.
- Which project skills? Offer those that fit, with a one-line reason each; any, all or none.
- Where do proposals go? Recommend `local/proposals/`. When several people commit to the project, offer the tracked `proposals/` as well, because files in `local/` reach nobody else.
- The root is not in Git: offer a small repository there that holds `docs/`, `AGENTS.md` and `.nerve/skills/` and ignores the component repositories. Without it the docs have no history or backup. Offer it once; either answer is fine.
- Product or engineering facts that change what you will write and that the project cannot tell you. Where docs and code disagree about what exists today, the code has answered: show the contradiction in the plan instead of asking.

User guides, API references, changelogs, licences and contribution files are not part of this structure. Keep them where they are, unless the user says otherwise.

**3. Protect what exists.** Start from a clean working tree, or tell the user which uncommitted files you will touch. Files that Git does not have cannot be recovered: before you delete or rewrite them, copy them to `local/scratch/<yyyy-mm-dd>-agentify-backup/`.

**4. Convert,** in this order, so that each step can point to the one before: `local/` and its ignore rule, `docs/`, proposals, `AGENTS.md` files, project skills. An item the user excluded stays as it is.

**5. Clean up.** Delete what was replaced. Search the whole project, including code comments, CI and scripts, for the old paths and names, and fix them.

**6. Check** ("Checker" below), and run every command that you wrote into a file.

**7. Report:** the new structure; what was moved, merged and deleted; contradictions between docs and code; decisions you made yourself; knowledge that you found no place for, so that the user can decide; what waits for approval in Settings → Skills. Leave committing to the user unless they asked for it.

Done when the checker shows no ERROR, no reference to a removed path is left, and the report is delivered.

## Update

1. From the diff or the request, find the pages that state something about the changed area (`docs/README.md` has the map). Read only those.
2. Correct what became false, and add a fact only if it passes the test in `reference/docs.md`. Often no change is needed: most code changes alter nothing that docs should say.
3. Put a decision on the page of its area, with the reason.
4. A command, convention or gotcha changed: update the `AGENTS.md` that owns it, and the project skill that uses it.

## Propose

Read the docs pages that the idea touches, then write the proposal by `reference/proposals.md`. Where the idea contradicts a documented rule, name the rule and say why it should change.

## Retire

Follow "Retire" in `reference/proposals.md`. Save what should last before you delete: a proposal in `local/` has no Git history.

## Audit

Change nothing and ask nothing until the end.

1. Run the checker.
2. Take two or three rules from each high-risk page and verify them in the code.
3. Check every `AGENTS.md` by `reference/agent-files.md`, and each project skill's commands and paths.
4. Report ERRORs, rules that the code contradicts, wrong commands, duplicates, and the warnings worth acting on, one line each. Then offer the fixes.

## Ask or decide

Decide what the code or other evidence settles, and what is cheap to change later, and list those decisions in the report. Ask before you:

- delete content that holds knowledge, outside an approved plan;
- add, relax or remove a hard rule (**MUST** in docs, a prohibition in `AGENTS.md`);
- call existing behaviour a debt or a mistake. It may be intended.

Give each question options, with the one you recommend and why. The user may not know the codebase, so say what each option leads to. When nobody can answer, leave these items undone and list them.

## Checker

`node <this skill's directory>/scripts/doccheck.mjs <command>`, from the root. Needs Node 18 or later, and only reports.

| Command                             | Finds                                                                                            |
| ----------------------------------- | ------------------------------------------------------------------------------------------------ |
| `links [PATH...]`                   | Broken relative links and anchors, and links from shared files into `local/`. Default: `docs` and `AGENTS.md` |
| `refs [PATH...]`                    | Paths and symbols in backticks that the code no longer has. Hints only: confirm each by searching |
| `structure [--proposals DIR]`       | `local/` not ignored or in the wrong place, missing entry files and rules in `AGENTS.md`, proposal headers, folder names, long pages |

Exit code 1 means at least one ERROR, 2 a usage problem. A WARN is information, never a reason to cut something useful.
