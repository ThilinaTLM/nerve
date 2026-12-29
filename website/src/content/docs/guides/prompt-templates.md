---
title: Use prompt templates
description: Save text you reuse, insert it in a prompt by typing / and its command, and share it with your team.
sidebar:
  order: 12
---

A prompt template is text you reuse, with a short command. Type `/` and the command in the composer to insert the text, then keep writing. Inserting a template never sends the prompt.

## Insert a template

1. Type `/` at the start of the prompt or after a space.
2. Keep typing to narrow the list, or move with the arrow keys.
3. Press `Enter` or `Tab`, or click a template.

You can use several templates in one prompt. A path such as `/usr/bin` stays as you typed it, and `Escape` closes the list.

Nerve comes with these templates:

| Command          | What it asks for                                                         |
| ---------------- | ------------------------------------------------------------------------ |
| `/brainstorm`    | Compare approaches and wait for your decision before changing code       |
| `/wireframe`     | A clickable HTML mock-up before the implementation                       |
| `/worktree`      | Work in a separate Git worktree on a new branch                          |
| `/pr`            | Open a pull request and get its checks to pass, without merging          |
| `/merge-with-pr` | Open a pull request, get its checks to pass, then merge it               |
| `/debug`         | Find the root cause first, and add a test that fails without the fix     |
| `/verify`        | Try the result like a user and show evidence, such as a screen recording |

## Save your own

1. Select text in the composer, right-click it, and choose **Save as template**. On a phone, press and hold. Without a selection, the whole prompt is saved.
2. Change the suggested command if you like.
3. Choose where it is available: **All projects**, only for you, or **This project**, shared with everyone who works on it.
4. Select **Save**.

You can also create a template under **Settings → Prompt templates**.

## Add the cursor and copied text

Two buttons under the text place a placeholder at the caret:

- **Cursor** is where you continue typing after the template is inserted. A template has one.
- **Clipboard** is replaced with the text you copied last, such as an error message.

If the clipboard has no text, or your browser doesn't allow reading it, the rest of the template is inserted and the composer tells you.

## Edit or delete a template

Each template in the `/` list has an edit button, and your own and the project's have a delete button. **Undo** brings a deleted template back. **Settings → Prompt templates** has the same actions for all templates.

Editing a built-in template saves your own copy. Delete the copy to get the built-in one back. When several templates have the same command, the project's is used first, then yours, then the built-in one.

## Share templates with your team

Each template is a Markdown file named after its command. The file contains only the text, with the placeholders written as `{{cursor}}` and `{{clipboard}}`.

| Available in | File                                             |
| ------------ | ------------------------------------------------ |
| All projects | `agent/templates/<command>.md` in the Nerve home |
| This project | `.nerve/templates/<command>.md` in the project   |

Commit the project's files to share them. A project template you didn't save yourself shows **Needs review** and can't be inserted until you approve its exact text. If the file changes outside Nerve, it asks again. Templates in your Nerve home need no approval.

## Next steps

- [Write prompts](/guides/composer/)
- [Prompt suggestions](/guides/prompt-suggestions/), for prompts that appear when they apply
