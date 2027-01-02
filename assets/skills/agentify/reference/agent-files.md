# `AGENTS.md` files

Agents load these files on every task, so each line costs tokens every time. What earns a line and how to word it: `../prompt-engineering/reference/instruction-files.md`. This file says which files exist and what goes where.

## Which files

Nerve reads the `AGENTS.md` of the project folder that was opened, and of each folder from there down to the conversation's working directory. It does not read files above the opened folder or in sibling folders. So:

- **The root file** holds what applies everywhere, and says where the docs, `local/` and the components are.
- **A component file** (`api/AGENTS.md`) holds the component's own commands, rules and gotchas. In a monorepo, write one only for a component that has something to say beyond the root file.
- **In a workspace of several repositories,** every repository has its own file, committed there. People and agents also open that repository alone, so its file must work without the root file. It names only paths inside its own repository: no `../`, and no pointer to the workspace's `docs/`. State the rule itself with its reason instead ("Keep the `{items}` shape: partner shops read it"). A rule that every repository needs is then stated in each, in one line; this is the one allowed repetition.
- The root file must send the agent to the component files, because they are not loaded when the conversation works from the root.

Paths are code spans relative to the folder of the file.

Other instruction files (`CLAUDE.md`, `.cursorrules`, `.github/copilot-instructions.md`): merge what is still true into `AGENTS.md`. Someone on the team may use those tools, so the plan asks whether to delete each of them or reduce it to a pointer to `AGENTS.md`.

## Root blocks

The root file is the only place where later agents learn these rules, because they do not load this skill. Adapt the wording and keep the meaning of every line.

Every project:

```markdown
**Docs and work folders**

- Before a design change, read `docs/README.md`, then the page of the area you touch. When a change makes a statement there false, or settles something the code cannot show, update the page in the same change. Docs describe only what is built; keep them short.
- `local/` is ignored by Git and exists once, in the primary checkout (the first path of `git worktree list`). From a worktree, write there and create no second one.
- `local/proposals/<name>.md`: designs of work that is not built yet. Start with `# <Title>` and `**Status:** Draft`, `Accepted` or `Active`; only the user accepts one. When the work has shipped, move lasting decisions to `docs/` and delete the proposal.
- `local/qa/yyyy-mm-dd-<name>/`: evidence from testing. Delete only when the user asks.
- `local/scratch/yyyy-mm-dd-<name>/`: experiments and temporary files. Anyone may delete them at any time.
```

If proposals are tracked, name `proposals/` instead.

In a workspace of several repositories, replace the second line with this one:

```markdown
- `local/` exists once, in this folder and never inside a repository. From a worktree of a repository, use the `local/` beside that repository's primary checkout (the first path of `git worktree list`).
```

and add this block:

```markdown
**Repositories**

Each folder is its own Git repository. Read its `AGENTS.md` before you work in it.

- `api/`: <what it is, in a few words>
- `web-app/`: <…>
```

Put contracts between the repositories here too, such as which one owns the API schema and what to change together.

Project skills need no line. Nerve shows their descriptions to the agent.

## Improving existing files

1. Read all of them together.
2. Remove what is obvious, discoverable or stale; correct commands and paths; move each rule to the file it belongs to, and design content to `docs/`.
3. Keep the meaning of every hard rule. Changing one is a question for the user.
4. Report for each file the words before and after, and what was removed, moved or corrected.
