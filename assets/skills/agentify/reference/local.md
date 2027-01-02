# `local/`

The project's work in progress on this machine. Git ignores it, so nobody else sees it, and nothing in it can be recovered once deleted.

```
local/proposals/                    designs of work that is not built yet (reference/proposals.md)
local/qa/yyyy-mm-dd-<name>/         evidence from testing: screenshots, recordings, logs, results
local/scratch/yyyy-mm-dd-<name>/    experiments, proofs of concept, temporary scripts and output
local/retros/<skill>.md             notes for improving a project skill, when it uses retros
```

Create a folder when something goes into it. Use the date the work started and a short kebab-case name.

## One copy per project

- **One repository:** `local/` is in the root of the primary checkout, which is the first path of `git worktree list`. A worktree has none of its own. Work in a worktree writes to the primary checkout's `local/`, because the worktree is deleted with everything in it.
- **Workspace of several repositories:** `local/` is in the workspace root, next to the repositories and never inside one. From a worktree of a component, that is the folder above the component's primary checkout.

If you find several `local/` folders, merge them into the right one. Rename on a clash; do not overwrite.

## Ignore rule

Add `/local/` to the root `.gitignore`. A root outside Git needs no rule. Check with `git check-ignore local/x`.

If the project already has a tracked `local/` with another purpose, ask the user which of the two gets another name.

Tracked files (docs, `AGENTS.md`, code) may name the folders of `local/`, and must not link to a file inside it.

## What may be deleted

| Folder            | Rule                                                                                                                      |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------- |
| `local/scratch/`  | Anyone may delete anything at any time. Put nothing here that must last.                                                  |
| `local/qa/`       | Only when the user asks, because a proposal or report may refer to it.                                                    |
| `local/proposals/`| When the proposal is retired, after its lasting content is saved.                                                         |
| `local/retros/`   | The notes that a retro handled.                                                                                           |

No secrets anywhere in `local/`, and none in screenshots or logs: ignored files still get copied, backed up and read by other tools.
