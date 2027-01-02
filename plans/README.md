# Plans

What should change in Nerve, one plan per change. `docs/` describes what is true now. A bug report or an idea that fits in a paragraph is a [GitHub issue](../CONTRIBUTING.md#issues-and-labels) instead; when an issue grows into a plan, the issue only links to it, so that the two cannot drift apart.

There is no list of plans here, because it would go stale. `grep -rE "^status: " plans/` shows every plan with its status.

## Format

A plan is `plans/<name>.md`. When it needs a second document, it becomes a folder `plans/<name>/`, whose `README.md` holds the header, summary, decisions and tasks and links the other files. Large or binary evidence stays out of Git, in the main checkout's `local/qa/`; the plan records what it showed.

```markdown
---
status: ready
area: voice, native
issue: 675
---

# Title

What changes, for whom and why, in one paragraph.

## Problem

## Decisions

## Open questions

## Tasks

- [x] A finished task (#712)
- [ ] The next task. Done when: something a person or a test can check
```

Only the header, the summary and the tasks are required; `issue` is optional. Add other sections when the plan needs them.

| Status    | Meaning                                                |
| --------- | ------------------------------------------------------ |
| `idea`    | Needs a decision from the user before anyone builds it |
| `ready`   | Agreed; can be picked up                               |
| `active`  | Being built                                            |
| `blocked` | Agreed, but waits for something that the summary names |

## Rules

- **Decisions are the user's.** An agent writes its recommendation under the open question, and moves it to Decisions, with the reason, only after the user agreed. This keeps a later agent from building something nobody approved.
- **Tasks stand alone.** The next agent has only the plan, not the conversation it came from.
- **The pull request that does the work updates the plan**: it ticks the task and changes the status.
- **A finished plan is deleted** in the pull request that finishes it. Move the reasons that still matter to `docs/architecture/` first; Git keeps the rest.
- **A rejected plan is deleted too.** If the idea is likely to come back, say in the related architecture page why Nerve does not do it.
