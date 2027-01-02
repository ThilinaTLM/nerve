---
name: nerve-qa
description: >-
  Use when you need to check a change to Nerve by running it, or to see or measure Nerve at work: prompts, tools, permissions, sub-agents, restarts and protocol calls on the server; screenshots, clicks, layout, recordings and speed (slow or laggy UI, frame times, a user's trace) of the native GPUI client; and the browser client. Starts a throwaway Nerve with a scripted or a cheap real model, so it needs nothing from the user. To find out what went wrong in an existing conversation or home use nerve-debug; to design something new use gpui-mock.
---

# Nerve QA

Prove that a change works by running Nerve, and report what you observed. You need no permission for anything here: the instances are throwaway, and the models are free or cheap. Pick the cheapest check that could show the change broken, and go further only for what it cannot show.

| You changed or want to see                                  | Check                                 | Takes      | Read                           |
| ----------------------------------------------------------- | ------------------------------------- | ---------- | ------------------------------ |
| Logic inside one crate                                      | `cargo test -p <crate> <filter>`      | seconds    | –                              |
| Agent runs, tools, permissions, delivery, storage, recovery | `cargo xtask scenario`                | 10 s       | `backend.md`                   |
| One behaviour of the server, by hand                        | `cargo xtask qa ask` / `qa rpc`       | 1 s a call | `backend.md`                   |
| Anything visible in the client                              | The driver, against `qa serve`        | 5 s a view | `native-ui.md`, `learnings.md` |
| Speed of the client                                         | `perf` of the driver                  | minutes    | `performance.md`               |
| Browser-only code, pairing, phones                          | `cargo xtask web` and `agent-browser` | 1 min      | `browser.md`                   |
| How a model reacts to a prompt, tool description or skill   | `qa serve --live`, then `qa ask`      | 5–60 s     | `backend.md`                   |

## Start a Nerve

```sh
cargo xtask qa serve            # scripted model: free, the same every time
cargo xtask qa serve --live     # a real, cheap model (OpenCode Go, Hy4 Flash; --model ID for another)
```

Run it in the background with `ready` set to `qa ready|xtask qa:`, and read its output: the second alternative means it failed. The first build after a while can outlast that wait; the run goes on, so look at its output again. It builds the server, takes a free slot from 60 to 69, and starts on an **empty home** with the model, sub-agents and a small Git project set up. It prints the slot, home and project. Stop the background run when you finish.

After a change to the server, stop it and start it again. `--slot N --resume` keeps the home of the last run; without it the home is deleted.

Use the scripted model unless the model's own behaviour is what you test. It answers at once, and words such as `qa:write` or `qa:delegate` produce a given state on purpose (`backend.md`).

**With the user's real data** (many conversations, an upgrade, a bug that needs their settings): `cargo xtask storage copy --slot N` into a slot from 6 to 59 that does not exist yet, then `cargo xtask server --slot N`. A copy keeps the API keys and the paths of real projects, so select a cheap model before you prompt, and prompt only in `/home/tlm/Projects/TestApp`. The same holds when the user asks for a check in slots 2 to 5; create no projects there.

## Limits

These protect the user's work, so ask before you cross one.

- Never test on `~/.nerve`, slot 1 or the slot hosting you (`$NERVE_HOME`): they hold real conversations. Slots 2 to 5 are the user's too.
- Never point a driver or capture tool at the user's display.
- Use the scripted model or OpenCode Go. Other providers cost the user real money or quota.
- Stop only what you started, through your background run. Daemons share their program name, so a kill by name or port can hit the live one.

## When it fails

Get the evidence before you change code: the output of `qa serve`, then the stored state with the `nerve-debug` skill on your slot's home (`--home local/slots/N/home`). A client that disagrees with `qa rpc conversation.getSnapshot` (state) or `conversation.getHistory` (messages) has a client bug; if both are wrong, the server has it.

## Done

- The changed behaviour was seen working, and so was the nearest case that must not change.
- For a visible change: you looked at screenshots or a filmstrip at the sizes it affects, and `audit` shows no new findings.
- For a change to agent runs, storage or the protocol: `cargo xtask scenario` passes.
- Everything you started is stopped: `qa serve`, driver sessions (`$D stop`, also named ones), the web client.
- The report says what you ran and saw, the paths of the evidence (kept in the main checkout's `local/qa/<date>-<topic>/`), and what you did not check. Xvfb captures show that a layout works, not that a platform does.

## Improve this skill

This skill improves through use. When it misled you, lacked something you needed, or cost you time, fix it before you finish, so the next agent does not pay again. Keep it small: every agent reads all of `SKILL.md` on every QA task, and the file of the part it checks.

| You learned                                                      | Do                                                                                                                                                              |
| ---------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The driver has a bug or lacks a capability, and the fix is small | Fix `scripts/uidriver.py`, add a test to `scripts/test_uidriver.py`, and update the command table if the interface changed. A fixed tool needs no warning text. |
| Text in this skill is wrong or misled you                        | Correct it in place.                                                                                                                                            |
| A way of using the driver that holds for any view                | One or two sentences in `native-ui.md`.                                                                                                                         |
| A quirk of one view or flow                                      | An entry in [learnings.md](learnings.md), in the format at its top.                                                                                             |
| A way of checking the server or the browser client               | One or two sentences in `backend.md` or `browser.md`.                                                                                                           |
| A defect in the client or the daemon                             | Report it to the user. If agents need a workaround until it is fixed, also add a learnings entry, to be deleted with the fix.                                   |

- Record only what you confirmed by running it, not guesses or failures you could not reproduce.
- Replace before you add: change the sentence or entry that already covers the topic, and delete what has gone stale (a workaround for something now fixed, a sentence the driver no longer matches).
- Budget: `SKILL.md` under 1,200 words (`wc -w`), `native-ui.md` under 1,700, `learnings.md` under 30 entries. At the limit, merge, move or delete something first.
- Ask the user before you change the "Limits", drop a check from "Done", or make a large driver change (a new dependency or subsystem).
- After a driver change, run `python3 .nerve/skills/nerve-qa/scripts/test_uidriver.py` and use the changed command in a session.
- List your changes to the skill in your report. In Nerve the user must re-approve the skill (Settings → Skills) before agents get the new version.
