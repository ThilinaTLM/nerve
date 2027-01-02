# Proposals

A proposal describes work that is not built yet: a feature, a redesign, a fix for a known debt. It exists until the work ships or is rejected. Nothing in it is a commitment until the user accepts it.

## Where

`local/proposals/`, or the tracked `proposals/` in the root if the user chose to share them. The root `AGENTS.md` names the folder in use. Keep no index of proposals, because it goes stale; `grep -rm1 '^\*\*Status:' <folder>` lists them.

- Usually one file: `<name>.md`.
- For a large feature, or one with several documents or wireframes, a folder: `<name>/README.md` with the header, the summary, the decisions and the tasks, and links to the other files.

An idea that fits in a paragraph belongs in the issue tracker, if the project has one.

## Format

```markdown
# <Title>

**Status:** Draft

<What changes, for whom and why, in one paragraph>

## Problem

## Options

## Decisions

## Open questions

## Tasks

- [ ] <Task>. Done when: <something a person or a test can check>
```

The title, the status and the summary are required. Use the other sections when they have something to say.

| Status     | Meaning                                 |
| ---------- | --------------------------------------- |
| `Draft`    | Needs the user's decision               |
| `Accepted` | Agreed, and may be built                |
| `Active`   | Being built; the ticked tasks are done  |

- Decisions are the user's. Write your recommendation under the open question, and move it to Decisions, with the reason, once the user agreed. Otherwise a later agent builds something nobody approved.
- Write for an agent that has only the proposal and not the conversation it came from. This matters most for tasks.
- Link to docs for how things work today instead of repeating it.

## Wireframes

Use one self-contained HTML file per screen or flow, unless the project has a mock-up skill or a format of its own: inline CSS and JS, no network, invented data. Use the project's design tokens. Show the states that matter (empty, loading, error, narrow) and label alternatives Option A, Option B.

## Retire

When the work has shipped:

1. Compare the proposal with what was really built. If a part is not built, keep the proposal with only that part.
2. Pick out what should last: new rules and their reasons, rejected alternatives that are likely to come up again, new risks, gotchas, terms and business rules. Most of a proposal does not pass the test in `reference/docs.md`, "What earns a place", and it is fine if nothing does.
3. Put those facts on the page of their area, rewriting what is there instead of appending. Remove a debt mark that the work resolved.
4. Delete the proposal. In `local/` it cannot be recovered, so finish step 3 first.
5. Search the project for the proposal's name and fix what refers to it.

When the proposal is rejected and the idea is likely to return, add one line with the reason to the page of its area, or to "Settled directions" in `docs/README.md`. Then delete it.
