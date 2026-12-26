---
title: Build an extension with Nerve
description: Ask the agent to build an integration, review what it asks for, allow it, and share it.
sidebar:
  order: 15
---

An extension gives the agent new tools for a service: a Quick script namespace, optional direct tools, and accounts for its credentials. You describe what you want and the agent builds it with the built-in **configure-nerve** skill. It is part of the wider [configure by chat](/guides/configure-by-chat/) workflow.

Extensions cannot add screens to Nerve. File previews, page tabs, side panels and color themes from extensions are no longer shown.

<!-- screenshot: forge-build -->

## Before you start

- **Node.js 24 or newer**, with npm or pnpm, on the computer running Nerve. If one is missing, the agent tells you how to install it.
- Select the **Forge** profile in the composer (or `/profile forge`); it turns on the **configure-nerve** skill. You can also enable the skill in **Settings → Skills**. See [Skills and project resources](/guides/skills-and-resources/).

## Ask the agent

Describe the result, and where it should live if you care:

> Build an extension that checks whether our QA and production environments are up. Keep it for me only.

The agent creates the project with `nerve-ext init`, writes and tests the code, builds it, and reloads it. It asks only when your request leaves something open, such as whether the extension is for you or for the project.

| Where         | Folder                                                    | Available                                         |
| ------------- | --------------------------------------------------------- | ------------------------------------------------- |
| Yours         | `~/.nerve/agent/extensions/<id>/` (under your Nerve home) | In every project                                  |
| The project's | `<project>/.nerve/extensions/<id>/`                       | In that project, and for teammates once committed |

## Review and allow

A new extension does nothing until you trust it. Open **Settings → Extensions**. It appears as **Needs review** with a plain-language list of what it asks for: websites it connects to, accounts it uses, tools it adds. Compare that with what you asked for, then choose **Trust**. The agent can't trust an extension for you.

Turn the extension on if its switch is off. Accounts and API tokens are added by you on the extension's page or under **Accounts**, never in chat. An extension can sign in with static keys or OAuth 2.0 (see [Accounts](/integrations/extensions/#accounts)).

If the extension changes later and gains a permission, Nerve asks again and shows only what is new. See [Extensions](/integrations/extensions/) and [Extension locations and trust](/reference/extensions/).

## Change or upgrade it

Ask for the change in plain words: "also report the response time". The agent edits the extension in place, rebuilds, and reloads it. After a Nerve update that breaks extensions, the extension shows as **Incompatible**, and the bell offers **Ask the agent to upgrade**; the agent upgrades the SDK and rebuilds.

## Share it

- **With your team:** build it as a project extension and commit the sources and lockfile. `dist/` and `node_modules/` stay out of git. A teammate who pulls it sees that it isn't built and asks the agent in a Forge conversation to install and build it, then reviews and allows it on their own computer.
- **With one person:** send the sources without `node_modules/` and `dist/`. They put the folder in their own extensions folder, ask the agent to build it, and allow it.

Accounts and secrets are never part of the folder.

## For developers

The agent builds on the [`@nervekit/extension-sdk`](https://www.npmjs.com/package/@nervekit/extension-sdk) package, and you can use it directly. It is the one dependency of an extension project: the extension API, test helpers, and the `nerve-ext` build tool.

```sh
npx @nervekit/extension-sdk init status-check --kind integration
cd status-check && npm install --ignore-scripts
npx nerve-ext check
```

| Command                                  | Does                                                          |
| ---------------------------------------- | ------------------------------------------------------------- |
| `nerve-ext init <id> --kind integration` | Scaffolds a project                                           |
| `nerve-ext build`                        | Bundles the code into `dist/` and writes `dist/manifest.json` |
| `nerve-ext check`                        | Type-checks, builds, validates, and runs the tests            |
| `nerve-ext test` / `nerve-ext dev`       | Runs the tests; rebuilds `dist/` when sources change          |

Install with `--ignore-scripts`; Nerve never builds or installs an extension itself. The SDK shares Nerve's version and channels: the default install matches stable Nerve, and `@nervekit/extension-sdk@next` matches the [staging channel](/start/install/#release-channels). The package README covers the workflow, its `UPGRADING.md` the changes between versions, and the API is documented in the package's type declarations. [Extension locations and trust](/reference/extensions/) describes what the host enforces.
