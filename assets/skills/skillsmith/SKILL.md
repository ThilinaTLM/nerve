---
name: skillsmith
description: Use when creating, improving, reviewing, splitting or generalizing a skill (`SKILL.md` and its files), running a retro on one, or turning a repeated task or a finished conversation into a skill. To turn skills on or off, or for any other Nerve configuration, use configure-nerve.
---

# Skillsmith

Make skills that let an agent finish a recurring task correctly with fewer steps than it needs today. A skill earns its place by what it saves: commands the agent would have to find, mistakes it would repeat, questions it would ask again. Everything else in it is cost.

Paths are relative to this skill's directory. `<home>` is the Nerve home and `<project>` the project directory; `configuration.describe()` in `quick_script` gives both.

| You are about to                                              | Read                         |
| ------------------------------------------------------------- | ---------------------------- |
| Write or restructure any skill text                           | `reference/writing.md`       |
| Create the files: location, frontmatter, approval             | `reference/nerve-format.md`  |
| Add retro notes to a skill, or run a retro                    | `reference/retros.md`        |
| Word a hard passage, or test a skill that misbehaves          | `../prompt-engineering/SKILL.md` |

## Create

1. **Settle the trigger.** Which task should make the agent reach for the skill, and what should it do differently from today? Get this from the conversation and the project; ask the user only what those leave open.
2. **Check that a skill is the right answer.** Take the first that solves the problem:
   - one rule that applies to most work: a line in `AGENTS.md`;
   - a fixed sequence of commands: a script, with a line in `AGENTS.md` that names it;
   - a prompt the user keeps retyping: a prompt template or suggestion (configure-nerve);
   - a task with steps, judgment or several files that comes back: a skill.
3. **Look for an existing one.** `configuration.list({ kind: "skill" })`, and read those that come near. Extending one beats adding a second with an overlapping trigger. Never replace a skill without the user's confirmation.
4. **Choose the scope** (next section).
5. **Do the task once yourself** before you write about it. Run the commands, and note what you had to look up, what failed first and what you had to ask. Those notes are the content; what went smoothly without help can stay out. When the source is a finished conversation, take the same things from it and confirm that they still hold.
6. **Write it** by `reference/writing.md`. Put steps that must be the same every time into a script in the skill's folder.
7. **Test it** (below), then check and hand over by `reference/nerve-format.md`.
8. **Offer retros** when agents will keep meeting new quirks in the task, as with QA or debugging. They are off unless the user wants them.

Agree the design with the user first when the skill has real alternatives (one skill or several, what it may do without asking). Otherwise build it and report what you chose.

## Scope

- **Project skill**, for one project. Use its exact commands, paths, ports and names. Exactness is what makes it short: no branches for other setups, no advice on how to find things.
- **General skill**, for several projects. It holds no fact of a single project. Say what to find out, where such facts usually are (`AGENTS.md`, manifests, CI files), and what to do when they are missing.

To generalize a project skill, replace each project fact with the way to find it, and drop what was true only there. Then test it in a second project. When most of the value was in the facts, keep it a project skill and tell the user why.

## What a skill may do

- **Secrets:** name where a credential lives (a variable, a secret manager entry), never its value.
- **Shared systems:** read-only by default outside local development. Anything that changes production, publishes, sends or spends needs the user's confirmation in that run; write this into the step that does it.
- **Processes:** stop only what the skill started, by the process ID it kept or through the tool that started it, never by name or port. Then check that it is gone: the ID of a wrapper or a subshell (`cd api && npm start &`) is not the server's, which can keep running.
- **Unverified steps:** mark a step you could not run as unverified, with the reason.

## Improve, review or split

1. Read the whole skill and, if it misbehaved, the conversation where it did. Find the cause before editing.
2. Check in this order: facts that are wrong or stale (run the cheap commands), a description that triggers at the wrong time, steps with two readings, then words that can go.
3. Keep what works and the meaning of every limit. Loosening or removing a limit is the user's decision.
4. Split only when two tasks share little text and have different triggers. Within one trigger, move detail to a supporting file instead.
5. Report what changed materially and why.

## Test

- **Trigger:** write five requests that should load the skill and five nearby ones that should not, and settle each from the description alone.
- **Work:** give a fresh agent a real task that needs the skill, without hints from this conversation. A sub-agent works: a new skill is not offered before its approval, so tell it to read the `SKILL.md` by path. Watch which files it opens, where it hesitates and what it gets wrong, then fix the cause. Remove the files and stop the processes that the test left.

If you cannot run it, say that the skill is untested.

## Done

- The commands in it ran as written, or are marked unverified.
- `SKILL.md` is under about 1,200 words, and every supporting file is listed in it with when to read it.
- `configuration.check` shows no error for it.
- The user knows what was written, where, what was tested, and that the skill waits for approval in Settings → Skills.
