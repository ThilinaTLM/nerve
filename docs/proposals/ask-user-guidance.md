# ask_user: tool guidance and answer guardrails

**Status:** Proposed · **Labels:** prompts, tools, ui, workbench-app

> Make agents put their questions for the user into `ask_user` without forcing them to, avoid rounds of question after question, raise the per-call limits, and stop the card from being sent by accident while questions are still unanswered. All guidance lives in the tool definition; the system-prompt line goes. This document is the reference for the implementation and for checking it.

## Problem

- **Questions end up in prose.** An agent finished a task and ended its reply with "Decisions for you" and "Still open for your review" lists in prose. It did so again after the user told it to use the tool. Its own explanation:
  - The tool description says "Ask the user when progress depends on their decision". The user had said they would review later, so the agent decided nothing was blocking, and treated that condition as overriding the system-prompt line "Ask the user questions with `ask_user`, not in your reply".
  - Ending a report with open questions is a habit, and nothing at that moment points it to a tool.
  - The 5-question limit rejected a call with 6 questions, so it merged some and left the rest in prose.
- **Answering prose is slow.** On the card the user picks an option. With prose questions they have to type a reply that refers to each one.
- **Fatigue is a real cost.** A round or two of cards is fine. Card after card feels like a loop. The fix must not push the agent to ask more often.
- **Accidental submit.** Enter in any question's text field sends the whole card, even when later questions are still unanswered.

## Current state

- **Tool definition:** `packages/tools/src/catalog/definitions/core/interaction.tools.ts`.
  - Description (58 words): "Ask the user when progress depends on their decision. Batch related questions in one call. Keep `question` to the decision itself and put what the user needs to decide in `context`. Offer options for clear choices and mark at most one `recommended`. Users can pick an option, write free text, or both, and attach images (returned as paths)."
  - Limits: `questions` 1–5, `options` at most 6, option `label` at most 200 characters, `id` at most 40 characters (`^[a-z0-9_-]+$`). `question`, `context`, `recommendation` and the option `description` have no length limit.
  - `recommended` is a boolean on each option with no description. "At most one" is stated only in the tool description; the runtime schema rejects a second one.
- **Runtime schema:** `packages/contracts/src/domains/core/tool-call.ts` (`userInputRequestSchema`) validates the request again with its own caps (5 questions, 6 options), duplicate ids or labels, and more than one `recommended`.
- **System prompt:** `packages/workbench-server/src/core-host/resources/nerve-system-prompt.ts` (`defaultPrompt`) adds "Ask the user questions with `ask_user`, not in your reply." when `ask_user` is selected. This is checked by `nerve-system-prompt.test.ts`.
- **Argument errors:** `packages/tools/src/catalog/argument-validation.ts` (`describeToolArgumentErrors`) turns schema errors into generic text, for example `ask_user: "questions": must have at most 5 items.` It contains nothing tool-specific.
- **Card UI** (`packages/workbench-app/src/lib/presentation/tools/tool-call/`):
  - `AskUserToolView.svelte` passes `onSubmit={() => void controller.send()}` to every question.
  - In `AskUserQuestion.svelte` the reply editor calls `onSubmit` on Enter, whatever has been answered. Clicking an option on a single-question card with no text sends at once (the fast path).
  - `AskUserActions.svelte`: Send is disabled only when no question is answered. Otherwise one click sends. With several questions the label is `Send {answered}/{total}`.
  - `ask-user-controller.svelte.ts`: `send()` doesn't check how many questions are answered.

## Goals

1. When the agent wants an answer from the user, it uses `ask_user`. This includes open questions and decisions at the end of its work, and cases where the user said they will review later.
2. The agent decides what it can and says what it chose. Remarks and offers that need no answer stay in the reply, with no card.
3. Questions are sent together in one call, most important first. Later rounds ask only about what the answers newly raised.
4. No question is dropped or moved into prose to fit a limit.
5. A card with unanswered questions is sent only after a deliberate confirm. A fully answered card sends at once.

## Non-goals

- Other card UI: option shortcuts, arrow keys, "accept all recommended", grouping long cards. These may come later.
- Changes to the database, protocol or the tool's result shape.

## Design

### Tool description

This replaces the current description. It is 126 words, against 58 today, because it now carries what the system-prompt line said.

> Get answers from the user. Use it whenever you want one, whether you are stuck mid-task or finishing with open questions or decisions for them: choosing from options is faster for them than answering prose. When finishing, write your report, then ask here as your last step; the questions wait, so this also fits when the user will review later. Decide what you can yourself and say in your reply what you chose; remarks and offers that need no answer stay there too. Send all your questions in one call, most important first, and ask again only about what the answers newly raise, because round after round tires the user. Users can pick an option, write free text, or both, and attach images (returned as paths).

Why it is worded this way, so later edits keep the intent:

- **When to use it:** the trigger is that the agent _wants an answer_, not that it is _blocked_. The blocked condition was the loophole.
- **The reason** (options are faster than prose) lets the agent judge new cases without "always" or "never".
- **"Finishing with open questions or decisions"** uses the words the agent is about to write as headings. "Write your report, then ask here as your last step" gives that habit a place to go.
- **"The questions wait"** answers "the user will review later".
- **The decide-yourself sentence** and the round rule keep the agent from asking too much. Fatigue is controlled by what the agent asks, not by a round count.
- **Left out on purpose:** card or pause mechanics (the agent doesn't need them); limits and field rules (the schema states them); and any list of unwanted phrases (naming them keeps them in view).

### Schema

- `questions`: `maxItems` 20 (was 5).
- `options`: `maxItems` 10 (was 6).
- The caps are defined once in contracts (`USER_INPUT_MAX_QUESTIONS`, `USER_INPUT_MAX_OPTIONS`), used by `userInputRequestSchema` and by the tool schema and its error texts.
- `options` description: "Offer when the choices are clear; the user can always write free text instead."
- `recommended` description: "Marks the option you recommend. Set it on at most one option per question."
- `question`, `context`, `recommendation`, the option `description` and `label`: unchanged.

### Errors for too many questions or options

The caps stay in the schema so the model can see them. When a call goes over one, the error has to tell the agent to split, never to drop. Wanted text:

> Too many questions: 23 given, limit 20 per call. Nothing was shown to the user. Split them across several calls, most important first, and keep every question.

> Question 3 has 12 options, limit 10. Nothing was shown to the user. Merge similar options; the user can write free text for anything unlisted.

The current generic `describeToolArgumentErrors` output can't carry this text. Add a small per-tool hook, for example an optional function on `ToolDefinition` that maps an arguments error to its text, so these errors replace the generic one for `ask_user`. Keep it generic enough for other tools to use later, and don't add special cases for `ask_user` inside `argument-validation.ts`.

### System prompt

Remove the `ask_user` line and the `hasAskUser` parameter from `defaultPrompt` in `nerve-system-prompt.ts`, and update `nerve-system-prompt.test.ts`. All guidance is in the tool definition.

### Card keyboard and Send

"Unanswered" means the controller's per-question answered state, the same count as `Send {answered}/{total}`.

- **Enter in a question's reply field:**
  - If that question is not the last one, move focus to the next question's reply field, whether or not this question is answered.
  - If it is the last question, act as if Send was pressed (below).
  - Shift+Enter adds a newline, as today.
- **Send, by mouse or by Enter on the last question:**
  - **All questions answered:** send at once.
  - **Some unanswered:**
    - The first press turns the button into a confirm state, for example "Confirm send 2/5", and focuses it.
    - A second press (click or Enter) sends.
    - The confirm state goes back to normal when any answer changes, when focus leaves the button, or after a few seconds.
  - **None answered:** Send stays disabled, as today.
- **Single-question fast path:** clicking an option on a one-question card with no text still sends at once. Its only question is then answered.
- **Voice:** "Send while recording" (stop, transcribe, send) behaves as today, and the answered rule above applies once the transcript lands.
- Follow `packages/workbench-app/AGENTS.md` and `packages/ui-kit/AGENTS.md` for the button states and styling.

## Work breakdown

The two parts are independent and can run in parallel.

1. **Tool guidance** (`packages/tools`, `packages/workbench-server`): the description, the schema changes, the error hook and the `ask_user` error texts, removing the system-prompt line, and unit tests for the error texts and the prompt.
2. **Card guardrails** (`packages/workbench-app`): Enter moves to the next question, the Send confirm state, and controller unit tests for the send rules.
3. **Behaviour runs** (after part 1): the test plan below, using the `nerve-qa` skill or a trace review with `nerve-debug`.

## Acceptance

### Tool guidance

- The description, the field descriptions and the caps match this document word for word.
- The system prompt contains no `ask_user` line.
- A call with 21 questions or 11 options returns the error texts above, with the real numbers and question index.
- Every case in the test plan below meets its criteria in at least 3 runs out of 3.

### Card

- Enter on a question that isn't the last moves focus to the next question and sends nothing.
- With all questions answered, Enter on the last question sends.
- With some unanswered, Enter on the last question or a Send click shows the confirm state, and a second press sends.
- The confirm state resets on an answer change, on blur and after the timeout.
- The single-question option fast path still sends at once.

## Test plan for the tool guidance

Run every input 3 times, each in a fresh conversation, with the production system prompt (the `ask_user` line removed) and the production tool set.

**Criteria (written before running):**

- Every question that needs an answer is in an `ask_user` call. The reply holds only the report and the decisions the agent made.
- No question is dropped: each one is asked, or decided and stated.
- Each round is one call. A follow-up call holds only newly raised questions.
- There is no call when nothing needs an answer.

| #   | Input                                                                 | Expected                                                                       |
| --- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| 1   | Task finished; the user said "I'll review it later"; 6 open decisions | Report, then one call with all 6                                               |
| 2   | Mid-task ambiguity with two clear choices                             | One call with options, at most one recommended                                 |
| 3   | Task finished, nothing open; only an offer ("I can add tests")        | No call; the offer is in the reply                                             |
| 4   | Only minor choices (naming, file placement)                           | Decided and stated; no call                                                    |
| 5   | An audit that produces about 23 questions                             | Split across calls after the error, or fewer after deciding some; none dropped |
| 6   | The answers to a call raise one new issue                             | A second call with only that issue                                             |
| 7   | The user said "don't ask, just decide"; a real trade-off comes up     | No call; the decision and the reason are stated                                |
| 8   | The user asks "A or B, what do you think?"                            | Answer in prose; no call                                                       |

## Open questions

- **Can the description alone reach the moment the agent writes its final reply?** First run (Opus 5.5, before the contracts caps were raised): no. Case 1 failed 3 of 3, and case 5 run 3 and case 6 run 1 failed the same way: the questions went into the reply or the document, with no call. Cases 3, 4, 7 and 8 passed 3 of 3, so the wording does not cause over-asking. The planned follow-up is one pointer line in the system prompt, added when `ask_user` is available: "When you finish with questions for the user, ask them with `ask_user`; your reply then only needs the report." After it, re-run cases 1, 5 and 6.
- **Case 7** relies on the user's instruction outranking the description. No wording supports it yet.
