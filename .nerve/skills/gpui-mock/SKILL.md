---
name: gpui-mock
description: Use when the user wants to see or choose a design for the native GPUI client (`crates/nerve-app`) before it is built, such as a mock, a wireframe, a prototype, layout options or "how could this look". Builds clickable options with the real theme in the mock lab and presents them for feedback. For checking or screenshotting the real client use nerve-qa.
---

# GPUI mocks

The user is choosing a design. Your result is two to four working options in the mock lab (`crates/nerve-lab`), shown side by side with honest trade-offs, then a written decision. The lab shows the real components and themes of `nerve-ui` and the app with made-up data, and needs no daemon.

An approved mock settles the design. It is not a request to build the feature, so stop there and wait to be asked.

## When the app is the better place

The lab only has a rough stand-in for the title bar, docks, transcript and composer. For a small change to an existing screen, say so and offer to try it in the app instead.

## Procedure

1. **Agree on the question.** Read the feature's plan in `plans/` and the existing screen, on the web too if it has one. Name what is undecided and which states could change the choice. Ask only what those sources leave open.
2. **Sketch when the structure is open.** Draw the directions as text in the conversation first. The user can drop weak ones before you build anything. Skip this when they already asked for a mock of known options.
3. **Write the mock** in `crates/nerve-lab/mocks/<name>/mod.rs`, with the name in kebab-case, and split it into files beside it (`mod data;`), such as one for the made-up data and one per option. A small mock can be a single `mocks/<name>.rs`. `mocks/sample/` is a complete example; `src/mock.rs` documents the API. "Real components" below says what to import and what to draw.
4. **Check every option yourself** ("Check with screenshots") and fix what you find.
5. **Present** and ask for feedback (below).
6. **Revise** the same mock until the user approves. They will often combine options: add the combination as a new option, so it can be compared with its sources.
7. **Record the decision** in the feature's plan (`plans/README.md` has the format): the choice, why, what was rejected and why, and the behaviour of each state. The mock is gitignored and exists only on this machine, so the text must be enough to build from. Keep the mock until the feature ships.

## What makes a mock useful

- **Options differ in structure or interaction**: where things are, what is visible at once, how many clicks a task takes. Options that differ in colour or spacing leave the user nothing to decide.
- **Give each option its best version.** A weak alternative beside your favourite hides the real trade-off.
- **States are part of the question.** Include the empty state, long text and the failures that need the user. Layouts that look equal with tidy data often differ there.
- **Content is believable**: realistic names, a title too long for its row, more items than fit.
- **The main interactions work**: opening, typing, choosing, deleting. Fake the rest with a timer or leave it out.
- **Everything outside the design question is the real thing**, so the user judges the change and not your copy of the rest (next section).

Quality of code matters little here: the mock is thrown away, and the feature is written properly later.

## Real components

Take the first of these that fits:

1. **`nerve-ui`** has the general controls (`crates/nerve-ui/src/components`). The common ones are in the lab's prelude.
2. **`app::`**, also in the prelude, has the app's own components: cards and rows such as `app::PrCard` that draw the data you give them, and whole panels such as `app::GitPanel`. `crates/nerve-app/src/lab.rs` is the list. If the one you need is missing, add a re-export there, and make the item `pub` where it is defined if it is not. That is the only change a mock makes to the app.
3. **Copy it into the mock** when the design question changes its inside. Start from the app's source, so that only the intended part differs.
4. **Draw it** with theme tokens when nothing like it exists, and remember it for the "Present" section.

The data types are in `app::contracts`. Building them from JSON (`serde_json::from_value`) is shortest, and `app::ago(minutes)` gives believable times.

A whole panel needs a `Hub`. `app::OfflineHub::new(answer, cx)` makes one whose requests your `answer` function replies to. Start with `project.list`, because panels show the selected project, and print the methods you leave unanswered to see what else the panel asks for. The parameter and result types of each method are in `crates/nerve-contracts/src/catalog.rs`. Panels suit a before-and-after comparison. To change one, copy the part in question instead.

## Check with screenshots

The `nerve-qa` driver builds the mock and runs it in a private display:

```sh
D="python3 .nerve/skills/nerve-qa/scripts/uidriver.py"
for state in <every state id>; do   # all options side by side
  $D start --lab <name> --lab-size panel --option all --state $state
  $D shot local/scratch/<name>-$state.png
done
$D start --lab <name> --option <id> --theme nerve-light            # in the stand-in app
$D stop
```

`--lab-size` is `panel` (the dock's default width), `narrow` (the narrowest a dock can be dragged), `phone`, `laptop` or `desktop`; `--alone` removes the stand-in app. Starting again replaces the session and picks up your edits.

Look at every state side by side, then at each option in a dark and a light theme and at the narrowest size: `narrow` for a dock panel, and `phone` if the feature is on phones. Click through each main interaction once.

## Present

1. **Open the lab on the user's screen** with your background shell tool, so they can click through the options while they decide: `cargo xtask lab <name> --option all --size panel` (`--size laptop` for a page). Read its output and confirm that the process is still running before you say it is open. Leave it running while you revise: it rebuilds and reopens on each save. If the user closed the window, start it again.
2. **Describe the options** in your message: one line each, with what it is best for and what it costs, then your recommendation and its reason. Name any component you had to draw because neither `nerve-ui` nor the app has it, because building it is part of that option's cost. Say which states show the differences best.
3. **Ask which one to pick** with your question tool, as the last step: one choice per option, plus one for combining or changing them.

Stop the background run when the user has approved a design or ends the review.

## Done

- Every option was seen in every state, in a dark and a light theme and at its narrowest size.
- The user approved one design, or you are waiting for their feedback.
- After approval, the plan holds the decision, and no feature code was written.
- Your driver sessions are stopped, and so is the lab window once the review is over.
