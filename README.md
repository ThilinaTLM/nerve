# Nerve

[![CI](https://github.com/ThilinaTLM/nerve/actions/workflows/ci.yml/badge.svg)](https://github.com/ThilinaTLM/nerve/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/%40nervekit%2Fdesktop?logo=npm)](https://www.npmjs.com/package/@nervekit/desktop)
[![License](https://img.shields.io/github/license/ThilinaTLM/nerve)](LICENSE)

**The open-source AI coding workbench that builds itself around your project.** Tell it what you need and it sets itself up. Then hand off a task, watch a team of agents work on it, and approve what ships.

[Website](https://nerve.tlmtech.dev/) · [Docs](https://nerve.tlmtech.dev/start/) · [Install](https://nerve.tlmtech.dev/start/install/)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="packages/website/src/assets/screenshots/desktop/conversation-dark.webp">
  <img src="packages/website/src/assets/screenshots/desktop/conversation-light.webp" alt="The Nerve desktop workbench with a tool-call transcript, subagent assignments, prompt composer, and Git changes panel">
</picture>

## Get started

You need Node.js 24 or newer.

```sh
npx @nervekit/desktop@latest
```

Runs on Linux, macOS, and Windows 11. No account needed. Nerve is in beta.

## Shape it by asking

You don't have to learn Nerve's configuration files. Start a conversation with the built-in **Forge** profile, say what you want, and Forge writes the setup, checks it, and reloads Nerve:

- _"Follow our conventions"_ adds a skill or project instructions.
- _"Start the dev server with one click"_ adds a launch.
- _"Show Sentry errors in a side panel"_ builds an extension.
- _"Connect to Linear"_ adds an MCP server.
- _"Stop asking before running the tests"_ adds a permission rule.

No restarts. Anything that could widen what agents can run or reach waits for your approval. Project setup lives in your repo, so your whole team gets it. See [Configure Nerve by chat](https://nerve.tlmtech.dev/guides/configure-by-chat/).

## Why Nerve

- **Use the AI you already pay for.** Sign in with Claude, ChatGPT, or GitHub Copilot, or bring an API key for any major provider or local model.
- **A team, not just a chat.** A lead agent splits the work across sub-agents that run in parallel. Open any of them to watch, or keep working while they run.
- **You stay in control.** Every tool call is checked against your permission rules, and risky steps wait for your approval.
- **Everything around the chat.** Files, Git, pull requests, checks, and dev servers sit next to the conversation, so you can review and merge without leaving it.
- **Plugged into your stack.** GitHub, Jira, Confluence, and MCP servers work out of the box.
- **Step away.** Get a notification when an agent needs you, and answer from your phone.
- **Yours.** Free under Apache-2.0. No analytics. Your data and keys stay on your machine.

## Develop from source

You need Node.js 24 or newer, pnpm, and rustup.

```sh
pnpm install
pnpm desktop:dev
```

Dev runs use separate data under `data/`, so your real `~/.nerve` stays untouched. See the [development guide](https://nerve.tlmtech.dev/developers/development/) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Support

If Nerve helps you, a GitHub star helps others find it. You can also [support development on Patreon](https://www.patreon.com/cw/thilinatlm).

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Report security issues as described in [SECURITY.md](SECURITY.md).

Model and provider streaming is built on [@earendil-works/pi-ai](https://github.com/earendil-works/pi) by Mario Zechner (MIT).
