---
name: prompt-engineering
description: Use when writing, reviewing or debugging text that a model reads (system prompts, task prompts and sub-agent briefs, skills, AGENTS.md-style instruction files, tool names, descriptions, schemas, results and errors, prompts in application code). Not for where Nerve configuration files go (configure-nerve) or for a project's architecture docs and proposals (engineering-docs).
---

# Prompt engineering

Text that a model reads decides how quickly and reliably it finishes its task. That covers prompts, briefs, skills, instruction files, tool descriptions, tool results and errors. Treat this text as product surface and review it like code.

This skill covers wording and structure for any product and any model. Paths are relative to this skill's directory.

## Priorities

The goal is that the reader finishes correctly with few wasted steps. When rules conflict, apply this order:

1. **Correct**: a wrong rule costs more than a missing one, because the reader trusts what it reads.
2. **Unambiguous**: a reader that misreads a rule acts confidently on the misreading.
3. **Productive**: fewer steps beat fewer tokens. A pointer that saves a guess is worth its cost.
4. **Token-efficient**: within those limits, shorter wins.

## Which file to read

| You are writing or fixing                                                     | Read                             |
| ----------------------------------------------------------------------------- | -------------------------------- |
| Standing instructions for an agent or an application prompt, prompt templates | `reference/system-prompts.md`    |
| A one-off message to a model: a sub-agent brief, a handoff, a reusable prompt | `reference/task-prompts.md`      |
| `AGENTS.md`, `CLAUDE.md` or another file loaded on every task                 | `reference/instruction-files.md` |
| A skill or other instructions loaded on demand                                | `reference/skills.md`            |
| Tools: the set, names, descriptions, schemas, results, errors                 | `reference/tools.md`             |
| Several steps or agents that pass work to each other                          | `reference/workflows.md`         |
| Text that exists and misbehaves, or a check before shipping                   | `reference/testing.md`           |

## Rules of thumb

These apply to every kind of text above.

1. **Write for a capable reader that has none of your context.** The reader knows nothing about the project, the audience, the earlier conversation or the terms you coined while working. Test: could a capable person new to the project do the task from this text alone?
2. **State the goal, what done looks like, and why.** The purpose lets the reader handle cases the text does not list. A rule without its reason is followed rigidly where it should bend and dropped where it should hold.
3. **Spend words on the hard judgment calls.** Say where a capable newcomer would go wrong and how to decide there. Cut what the reader does well unprompted, and what a name, a schema or the context already says.
4. **Give reasons instead of emphasis.** Capitals, "CRITICAL" and repeated warnings make a rule spread to cases it was not meant for. A calm sentence with its reason shows where the boundary is.
5. **Say what to do.** "Write in plain paragraphs" works better than "no bullet lists", because naming the unwanted thing keeps it in view.
6. **Treat examples as the strongest signal.** The reader copies their length, tone and wording. Use several that differ from each other and say they are illustrations, or describe the wanted qualities in prose.
7. **One term per thing, one place per rule.** A second word for the same thing reads as a second thing. A rule copied to two places drifts. Point at a schema or a declaration instead of restating it, and say which rule wins when two apply.
8. **Keep it correct as things change.** Change the text in the same change as the behavior it describes. Stale text is worse than none.
9. **Load text when it is needed.** Text read on every request stays small. Detail goes behind a trigger that says when to read it.
10. **Say how far the reader may go.** Name what it decides alone, what needs confirmation, and when to stop.
11. **Say what you want back.** Give the shape and order, and ask for verified facts to be marked apart from inferences.
12. **Test by running it.** Rereading shows what the text says. Only a run shows what a reader does with it.

## Writing new text

1. **Place the reader.** Find out which model or agent reads the text, when it is loaded, what else is in its context (other instructions, tools, files) and what it does next.
2. **Collect what only you or the user know.** That is the goal and what it serves, the audience, the quality bar, the constraints, and what has been tried. Ask the user for what the project cannot tell you.
3. **Draft following the reference for the artifact.** Start with the situation and the goal, then the hard parts, then constraints and the wanted output.
4. **Read it as the reader.** With this text alone, could you act without guessing? Remove what you would not miss.
5. **Run it** (`reference/testing.md`), and revise from what the reader did.

## Reviewing existing text

1. Read the whole text together with what loads alongside it. Conflicts between texts cause more failures than any single sentence.
2. If the review follows a failure, get the actual output or trace first and find the cause (`reference/testing.md`, "Symptoms and causes") before editing.
3. Check in priority order: statements that are wrong or stale, sentences with two readings, context the reader lacks, then words that can go.
4. Keep the meaning of every hard rule. Changing what the reader may do is a decision for the text's owner, so ask before you remove, relax or add such a rule.
5. Report what you changed and why, and what you left alone on purpose.

## Out of scope

Model selection, retrieval design, fine-tuning, evaluation frameworks and techniques that depend on one vendor's model. For those, use the provider's documentation.
