# Instruction files

An instruction file is text an agent tool loads on every task in a repository: `AGENTS.md`, `CLAUDE.md`, `.cursorrules` and similar. Every agent pays for every line on every task, including tasks the line has nothing to do with. The general rules are in `SKILL.md`; this file adds what is specific to always-loaded project instructions.

Edit the file the project already has and add no parallel one. If two exist with overlapping content, ask which is canonical and make the other a one-line pointer.

## What earns a line

Include only what an agent cannot cheaply discover and would otherwise get wrong:

- exact commands: build, test (single file and focused variants), lint, format, typecheck, and what must pass before work counts as done;
- conventions that the code does not make obvious;
- forbidden or dangerous actions, each with a short reason;
- gotchas: generated files, required environment variables, slow or flaky steps, ports, contracts between components;
- where to look for something, when names do not reveal it.

Leave out:

- project descriptions and directory tours that a listing reveals;
- rules a formatter, linter or CI already enforces (keep only the command to run);
- generic good practice the agent follows anyway;
- architecture and design content (point to the doc);
- history and status.

## Form

- **Flat imperative bullets.** Group related rules under a bold lead-in word. Use headings only when the file has several large groups. No introduction or closing.
- **One reading per rule.** Name the exact command, path or symbol. "Run the focused tests" has many readings; `pnpm test:unit <file>` has one.
- **Add the reason as a short clause** when it is not obvious, so the agent applies the rule to cases the text does not name.
- **Say what to do.** "Use the repository's temp-dir helper" works better than "do not call `mkdtemp`".
- **Plain emphasis.** A reason does more than capitals, and capitals make the agent over-apply the rule.
- **Verify every command, path and name** against the repository before writing it, and run the cheap commands. A wrong command in this file misleads every task.

## Pointers to detail

When guidance is long or applies to one kind of task, move it to a doc or a skill and leave a pointer that says when to read it: "Before changing the schema, read `docs/migrations.md`". A bare link gives the agent no reason to open it.

## Layers

- A file in a subfolder adds to or overrides the root file and repeats nothing from it. Mark an override: "Overrides root: …".
- Put a rule in the file of the narrowest folder it applies to, so tasks elsewhere do not pay for it.
- When the tool also reads user-level or profile instructions, say which layer wins where they can conflict.
- Where files go in a repository with several components, or in a workspace of several repositories, is covered by the built-in `engineering-docs` skill: `../engineering-docs/reference/agent-files.md`.

## Changing an existing file

1. Read the root file and every nested file together.
2. Compress the wording, remove what is obvious, discoverable or stale, fix wrong commands and paths, and move each rule to the layer it belongs to.
3. Keep the meaning of every hard rule. Removing, relaxing or adding one is the owner's decision, so ask first.
4. Report per file: lines before and after, and what was removed, moved or corrected.

## Check

- Would an agent on an unrelated task lose anything if this line were gone? If not, the line belongs in a narrower file or a doc.
- Does every command run as written?
- Is any rule stated in two files?
