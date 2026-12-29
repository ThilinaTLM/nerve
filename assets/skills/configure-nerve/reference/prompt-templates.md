# Prompt templates

A prompt template is text that the user inserts in the composer by typing `/<name>`; they finish the prompt and send it themselves. Use one for wording the user adds to different requests. For a whole prompt that should appear only when it applies, use a prompt suggestion.

## Procedure

1. Settle the text and the name. The user types the name, so keep it to one or two words.
2. Choose the scope: `<home>/agent/templates/<name>.md` for the user, `<project>/.nerve/templates/<name>.md` for the team.
3. `configuration.list({ kind: "prompt-template" })`: the project's wins over the user's with the same name, which wins over the built-in one. Take another name unless replacing it is the goal.
4. Write the file.
5. `configuration.check(scope)`. Hand over: a user template works at once; a project template waits for the user's approval in Settings → Prompt templates.

## File

The file name is the command: lowercase letters, digits and single hyphens, up to 64 characters. The content is only the text, without frontmatter:

```md
Find the root cause before you fix it.

What happens: {{cursor}}

Output:
{{clipboard}}
```

- `{{cursor}}`: where the user continues typing. At most one.
- `{{clipboard}}`: replaced with the text the user copied last.

"This" in a template means the task the user describes around it, so the text needs no introduction.
