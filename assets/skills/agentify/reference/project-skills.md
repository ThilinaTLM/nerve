# Project skills

A project skill teaches agents one recurring job with this project's real commands, so they stop rediscovering it. All of them are optional. This file helps you to decide which ones to suggest and what each must cover; `../skillsmith/SKILL.md` says how to write, test and hand them over. They go in `.nerve/skills/<name>/` in the root.

## Suggest

Suggest a skill only when you saw a reason for it in the project, and give that reason in one line. Two that get used are better than seven that do not. The user may pick any, all or none, and may name others.

| Skill                | Suggest when                                                         | What it must answer                                                                                                                           |
| -------------------- | -------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `qa`                 | The app can be run and checked locally                               | Which check fits which change, cheapest first; how to start the app with safe data; how to see the result; where evidence goes; what counts as done |
| `debug`              | There are logs, state or traces to inspect                           | Where the evidence is, how to query it without changing it, which symptoms lead where                                                          |
| `db-use`             | There is a local or development database                             | How to connect, read the schema, query, reset and seed; which databases are off limits                                                        |
| `services-use`       | The project depends on third-party services                          | The test mode of each service, its CLI or dashboard, where the keys live, what costs money or reaches real people                              |
| `dev-release`        | Development or staging releases have repeatable steps                | Preconditions, steps, how to verify, how to undo                                                                                              |
| `production-release` | Production releases have repeatable steps                            | The same, and where the user confirms                                                                                                         |
| `ui-mock`            | There is a UI, and the user wants to compare designs before building | How to build a mock-up with the real design tokens, and how to present the options                                                            |

These are examples. Look for other jobs that come back, in scripts, CI files, runbooks and the commit history, such as `data-migration`.

Use one skill for a job that spans components. In a workspace of several repositories, one `qa` in the root starts with a table that leads to the steps of each repository.

If a few lines in `AGENTS.md` are enough, such as a test command, write those instead.

## Settle with the user

The code shows how things run, not what the user wants. Before you write a skill, ask what you could not find out. Keep it short, and recommend an answer:

- **`qa`**: What must always be checked before work counts as done? Are there test accounts? May agents use a browser or a device?
- **`db-use`**: Which databases may an agent change, and which may it only read? Is there data nobody should read?
- **`services-use`**: Which accounts are sandboxes?
- **Releases**: Who may start one, what has to be true before, and which step needs a confirmation?

When a job is awkward for an agent, say so and propose a small improvement: a seed script, a health endpoint, a login for tests, a command that starts everything. Often that helps more than instructions for working around the gap. Build it only if the user agrees.

## Limits every project skill keeps

- Local development first. Access to any shared environment is read-only unless the user decided otherwise.
- The step that releases to production, sends to real people or spends money asks the user in that run.
- It stops what it started by the process ID it kept, or through the tool that started it. A kill by name or port can hit another process of the user.
- It names where credentials live and never contains them.
- Evidence goes to `local/qa/yyyy-mm-dd-<name>/`, temporary files to `local/scratch/yyyy-mm-dd-<name>/`.
- A step that you could not run is marked as unverified. This is normal for release steps.

Offer retros for `qa` and `debug`, where agents keep finding new quirks (`../skillsmith/reference/retros.md`).
