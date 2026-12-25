# Workflows

A workflow is several model calls or agents that pass work to each other: a pipeline of prompts, a lead agent with workers, a generator with a reviewer. This file covers the text that travels between the steps and how results are checked. Designing the agents themselves is outside this skill. The general rules are in `SKILL.md`.

## When to split

Every handoff loses context, so start from one prompt and split only for a reason:

| Reason to split                                            | Example                                             |
| ---------------------------------------------------------- | --------------------------------------------------- |
| Steps need different instructions, tools or permissions    | Research with read-only access, then an edit        |
| Parts are independent and can run at the same time         | Reviewing ten files                                 |
| One step checks another and should not share its reasoning | A reviewer that sees the change, not the discussion |
| The material does not fit in one context                   | Summarising a large corpus in parts                 |

## The handoff

A handoff is a task prompt: write it by `reference/task-prompts.md`. In a workflow, three things are dropped most often:

- **The goal of the whole.** A step that knows only its own task optimises the wrong thing. Say what the overall result is for.
- **The original request, unchanged.** Each paraphrase along a chain loses a constraint. Carry the user's words to every step that needs them.
- **What earlier steps established,** together with how they know it.

## The contract between steps

Define what each step returns before writing its prompt.

- **A fixed shape.** The same fields in the same order on every run, so the next step, whether a program or a model, can rely on it.
- **Defined values for "nothing found" and "could not do it".** A step with no allowed way to fail returns its best guess as if it were a result.
- **Findings apart from conclusions,** and verified facts apart from inferences. The next step needs to know what it can build on.
- **References instead of bulk.** Pass paths, identifiers and line numbers when the next step can read the source. Pasted bulk crowds out its instructions.

## Checking results

A step's output is evidence. A model can answer an easier question than the one asked, invent a detail, report success for something that did not happen, or change more than its scope allowed.

- **Scale the check to the stakes.** A file search needs little checking. A claimed root cause, or "all tests pass", deserves a second look before it is presented as established.
- **Prefer checks that run.** A test, a schema validation or a command that reproduces the result beats a model's opinion of it.
- **Give a reviewing model the criteria and the material,** and leave out the author's reasoning. A reviewer that reads the argument tends to agree with it. Ask it for evidence with each finding.
- **Use a fresh context for review.** A step that reviews its own work repeats its own blind spots.

## Stopping

- Give every loop a test for done and a limit (attempts, time or cost).
- Say what to do at the limit: report what was tried and what is still open, so the run does not end silently or continue forever.
- Put a person before actions that cannot be undone or that reach outside the system. Bring them the decision, the evidence and a recommendation.

## State across long runs

A long run loses its context to compaction, a restart or a new session. Keep what must survive in files: the plan, what is finished, what was decided and why, and the commands that verify the work. Write those notes for a reader with no memory of the run, and say in the prompt where they are and that they are read first.

## Check

Trace one realistic input by hand through every step, reading only what each step would receive. Where you need something that is missing from the handoff, the step will need it too.
