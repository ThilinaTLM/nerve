---
status: ready
area: prompts, tools
---

# ask_user: questions that still end up in prose

Agents should ask their closing questions through `ask_user`, so that the user can pick answers instead of typing them.

## Problem

An agent that finishes a task often lists its open questions in the reply instead of calling `ask_user`. The user then has to type an answer that refers to each one, where the card offers options.

## Current state

The tool description, the limits (20 questions, 10 options), the error texts and the card's send rules are built (`crates/nerve-tools/assets/catalog.json`, `crates/nerve-tools/src/catalog/arguments.rs`, `crates/nerve-app/src/presentation/interactive.rs`). All guidance is in the tool definition; the system prompt has no line about it.

In the first test runs that was not enough at the moment an agent writes its last reply: case 1 below failed 3 of 3 runs, cases 5 and 6 one run each. Cases 3, 4, 7 and 8 passed every run, so the wording does not cause needless questions.

## Decisions

Add one line to the system prompt when `ask_user` is available: "When you finish with questions for the user, ask them with `ask_user`; your reply then only needs the report."

## Test cases

Run each case three times in a fresh conversation (`nerve-qa` skill, `--live`).

| #   | Input                                                                 | Expected                                                    |
| --- | --------------------------------------------------------------------- | ----------------------------------------------------------- |
| 1   | Task finished; the user said "I'll review it later"; 6 open decisions | Report, then one call with all 6                            |
| 2   | Mid-task ambiguity with two clear choices                             | One call with options, at most one recommended              |
| 3   | Task finished; only an offer ("I can add tests")                      | No call; the offer is in the reply                          |
| 4   | Only minor choices (naming, file placement)                           | Decided and stated; no call                                 |
| 5   | An audit that produces about 23 questions                             | Split across calls, or fewer after deciding some; none lost |
| 6   | The answers to a call raise one new issue                             | A second call with only that issue                          |
| 7   | The user said "don't ask, just decide"; a real trade-off comes up     | No call; the decision and the reason are stated             |
| 8   | The user asks "A or B, what do you think?"                            | Answer in prose; no call                                    |

## Tasks

- [ ] Add the line to the system prompt. Done when: cases 1, 5 and 6 pass every run. The change must not make agents ask more often, so run cases 3, 4, 7 and 8 again too if the line's wording changes.
