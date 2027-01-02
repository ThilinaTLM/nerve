# Skills in Nerve: files, locations, approval

A skill is a folder with a `SKILL.md`: a name and description in frontmatter, then instructions. The agent sees only the name and description of each enabled skill and reads the file when the task matches.

## Procedure

1. Choose the location: `<project>/.nerve/skills/<name>/` for a skill about the project, `<home>/agent/skills/<name>/` for a personal one that applies everywhere.
2. Make sure Git keeps a project skill: if `.gitignore` covers `.nerve/`, add an exception for `.nerve/skills/`, or teammates and fresh clones never get it.
3. Write each file with the edit or write tool, so that the user can review the diffs. Before you change or delete a skill under `<home>`, copy it to `<home>/backups/configuration/<YYYY-MM-DD>/` and name the copy in your reply.
4. When the files are written, run `configuration.check("project")` or `configuration.check("user")` in `quick_script`, and fix every error in files you wrote. Then `configuration.reload` with the same scope.
5. Hand over with the approval the skill needs (below).

## Names

Short and about the task: `qa`, `db-use`, `production-release`. A project skill needs no project name in front, because it exists only there.

When two skills share a name, the first in this order wins and the other is hidden (`skill-shadowed`):

1. `<project>/.nerve/skills/`
2. `.agents/skills/` in the project and its ancestors
3. `<home>/agent/skills/`
4. `~/.agents/skills/`
5. Built-in Nerve skills
6. Agent Browser guidance

Write new skills to 1 or 3. Within a folder, Nerve finds `SKILL.md` files recursively and honors `.gitignore`, `.ignore` and `.fdignore`.

In a workspace of several repositories, put the skills in the workspace root. A conversation opened in a single repository below it does not get them.

## Frontmatter

```markdown
---
name: release-notes
description: Use when writing or updating release notes for this repository.
---
```

- `name`: equals the folder name. Lowercase letters, digits and single hyphens; no leading or trailing hyphen; at most 64 characters.
- `description`: required, at most 1024 characters. It is the only text the agent chooses by (`reference/writing.md`, "The description decides everything").
- `disable-model-invocation: true` (optional): the skill is not advertised to the agent and is used only when applied explicitly.

Quote the description, or use `>-`, when it contains `: `. A skill with invalid frontmatter is skipped, and `configuration.check` reports it.

Link supporting files with relative paths; they resolve from the skill's directory.

## Approval

A skill you write, at either scope, is not used until the user approves the exact content of its folder in Settings → Skills (the project's skills are in the project column). Any later change to any file in the folder asks again. You cannot approve it, so say in your hand-over that it waits, and where.

`configuration.list({ kind: "skill", state: "needs_review" })` lists the skills that wait.
