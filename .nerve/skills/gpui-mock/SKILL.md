---
name: gpui-mock
description: Use when the user wants to see or choose a design for the native GPUI client (`packages/nerve-gpui`) before it is built, such as a mock, a wireframe, a prototype, layout options or "how could this look". Builds clickable options with the real theme in the mock lab and presents them for feedback. For checking or screenshotting the real client use gpui-qa; for the Svelte app use its Design Lab.
---

# GPUI mocks

The user is choosing a design. Your result is two to four working options in the mock lab (`packages/nerve-gpui/crates/nerve-lab`), shown side by side with honest trade-offs, then a written decision. The lab uses the real `nerve-ui` components and themes with made-up data, and needs no daemon.

An approved mock settles the design. It is not a request to build the feature, so stop there and wait to be asked.

## When the app is the better place

The lab only has a rough stand-in for the title bar, docks, transcript and composer. For a small change to an existing screen, say so and offer to try it in the app instead.

## Procedure

1. **Agree on the question.** Read the feature's proposal in `docs/proposals/` and the existing screen, on the web too if it has one. Name what is undecided and which states could change the choice. Ask only what those sources leave open.
2. **Sketch when the structure is open.** Draw the directions as text in the conversation first. The user can drop weak ones before you build anything. Skip this when they already asked for a mock of known options.
3. **Write the mock** in `crates/nerve-lab/mocks/<name>.rs`, in kebab-case. `mocks/sample.rs` is a complete example; `src/mock.rs` documents the API. Search `crates/nerve-ui/src` for component signatures; its common ones are in the lab's prelude.
4. **Check every option yourself** (next section) and fix what you find.
5. **Present** and ask for feedback (below).
6. **Revise** in the same file until the user approves. They will often combine options: add the combination as a new option, so it can be compared with its sources.
7. **Record the decision** in the feature's proposal: the choice, why, what was rejected and why, and the behaviour of each state. The mock is gitignored and exists only on this machine, so the text must be enough to build from. Keep the mock until the feature ships.

## What makes a mock useful

- **Options differ in structure or interaction**: where things are, what is visible at once, how many clicks a task takes. Options that differ in colour or spacing leave the user nothing to decide.
- **Give each option its best version.** A weak alternative beside your favourite hides the real trade-off.
- **States are part of the question.** Include the empty state, long text and the failures that need the user. Layouts that look equal with tidy data often differ there.
- **Content is believable**: realistic names, a title too long for its row, more items than fit.
- **The main interactions work**: opening, typing, choosing, deleting. Fake the rest with a timer or leave it out.
- **Use `nerve-ui` components and theme tokens** (`crates/nerve-ui/src/components`). Where a needed component is missing, draw it in the mock and remember it for step 5.

Quality of code matters little here: the mock is thrown away, and the feature is written properly later.

## Check with screenshots

The `gpui-qa` driver builds the mock and runs it in a private display:

```sh
D="python3 .nerve/skills/gpui-qa/scripts/uidriver.py"
for state in <every state id>; do   # all options side by side
  $D start --lab <name> --lab-size panel --option all --state $state
  $D shot .nerve/tmp/<name>-$state.png
done
$D start --lab <name> --option <id> --theme nerve-light            # in the stand-in app
$D stop
```

`--lab-size` is `panel` (the dock's default width), `narrow` (the narrowest a dock can be dragged), `phone`, `laptop` or `desktop`; `--alone` removes the stand-in app. Starting again replaces the session and picks up your edits.

Look at every state side by side, then at each option in a dark and a light theme and at the narrowest size: `narrow` for a dock panel, and `phone` if the feature is on phones. Click through each main interaction once.

## Present

1. **Open the lab on the user's screen** with your background shell tool, so they can click through the options while they decide: `pnpm gpui:lab <name> --option all --size panel` (`--size laptop` for a page). Read its output and confirm that the process is still running before you say it is open. Leave it running while you revise: it rebuilds and reopens on each save. If the user closed the window, start it again.
2. **Describe the options** in your message: one line each, with what it is best for and what it costs, then your recommendation and its reason. Name any component `nerve-ui` lacks, because building it is part of that option's cost. Say which states show the differences best.
3. **Ask which one to pick** with your question tool, as the last step: one choice per option, plus one for combining or changing them.

Stop the background run when the user has approved a design or ends the review.

## Done

- Every option was seen in every state, in a dark and a light theme and at its narrowest size.
- The user approved one design, or you are waiting for their feedback.
- After approval, the proposal holds the decision, and no feature code was written.
- Your driver sessions are stopped, and so is the lab window once the review is over.
