# Task prompts and briefs

A task prompt is a one-off message that gives a model a piece of work: a brief for a sub-agent, a handoff to another agent, a reusable prompt behind a button or a command, or a prompt written on a user's behalf. The general rules are in `SKILL.md`; this file adds what is specific to handing over a task.

## The reader starts from zero

By the time you delegate, you have read files, learned what the user cares about and worked out which parts are hard. None of that reaches the recipient. The brief is everything it knows. The usual failure is a brief that is complete to its author and a riddle to its reader, such as "look into the failing auth tests".

Test: hand the brief, in your mind, to a capable contractor who cannot see the conversation. Would they start working, or spend the first twenty minutes rebuilding what three more sentences would have told them?

## What a brief contains

| Part                 | What to write                                                                                                                                                   |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Goal and its purpose | The task and what the result is for. A recipient that knows the purpose knows what to optimise and what to include.                                             |
| Done                 | The stopping point: one answer or a ranked list, a fix or a diagnosis, the first match or all of them. Without it the recipient stops early or never.           |
| What is known        | What you have established, what you ruled out, and what was tried and why it failed, so the recipient does not repeat it.                                       |
| What is hard         | The approach that looks right and is wrong, and the one that is right. A recipient without this often solves an easier problem and reports success.             |
| Constraints          | Scope, interfaces that must stay as they are, actions that need confirmation, and preferences inherited from the user.                                          |
| What to return       | The shape that makes your next step easy: the conclusion first, verified facts marked apart from inferences, and the same structure from every parallel worker. |
| Exact references     | Paths, commands, identifiers and error text, copied literally. A description of an error loses the detail that identifies it.                                   |

A brief that covers these is often three or four paragraphs. That length is right; shortening it costs the recipient more than it saves you.

## Wording

- **Use the longer name.** Labels you invented during the work ("the cache fix", "option B") mean nothing to the recipient. Say what the label stands for.
- **Pass the user's words on unchanged** when the wording carries the requirement. A paraphrase quietly drops constraints.
- **Say what the task really is.** If the output is test data for an evaluation, say so. The recipient can only apply what it knows to the task it has been told about.
- **Ask open questions when you want a judgment.** "Is this safe to merge, and what did you check?" gets a better answer than "confirm this is safe".

## Several briefs at once

- Give each recipient a scope that does not overlap the others (different files, different questions), so two of them do not edit the same thing.
- Write the shared background once and give it to all of them.
- Ask for the same return shape from each, so the results can be combined.

## Reusable prompts

A prompt behind a button, a command or a template is written once and run in many situations.

- Make it self-contained. It may run in a new conversation with no history.
- State what it assumes and what to do when the assumption fails: "If there are no uncommitted changes, say so and stop."
- Put values that vary (the current branch, the selection) at the end, labelled, so the fixed part stays the same on every run.
- Name it by the outcome the user wants, since the user picks it by that name.

## After the result comes back

Read the result as evidence, not as fact. Delegated work can answer an easier question, invent a detail, or report success for something that did not happen. How much to check depends on what rides on it (`reference/workflows.md`, "Checking results").
