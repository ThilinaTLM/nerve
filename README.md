# Nerve

[![CI](https://github.com/ThilinaTLM/nerve/actions/workflows/ci.yml/badge.svg)](https://github.com/ThilinaTLM/nerve/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/%40nervekit%2Fdesktop?logo=npm)](https://www.npmjs.com/package/@nervekit/desktop)
[![License](https://img.shields.io/github/license/ThilinaTLM/nerve)](LICENSE)

**Run a team of coding agents. Stay in charge.** Nerve is an open-source, native desktop app for coding with AI agents. Hand a task to a Lead, watch its sub-agents work in parallel, and approve what ships. It is written in Rust, and [GPUI](https://gpui.rs) draws the interface.

[Website](https://nerve.tlmtech.dev/) · [Docs](https://nerve.tlmtech.dev/start/) · [Install](https://nerve.tlmtech.dev/start/install/)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="website/src/assets/readme/overview-dark.webp">
  <img src="website/src/assets/readme/overview-light.webp" alt="Nerve on the desktop and on a phone: a conversation with reports from five sub-agents, a pull request with its checks and reviews, and the same conversation on the phone">
</picture>

## Get started

You need Node.js 24 or newer.

```sh
npx @nervekit/desktop@latest
```

Runs on Linux, macOS, and Windows 11. No account needed. Nerve is in beta.

`@latest` is the stable channel. `@next` is staging: it gets every release first, and may upgrade your data so that stable can't open it. See [Release channels](https://nerve.tlmtech.dev/start/install/#release-channels).

## Why Nerve

- **Use the AI you already pay for.** Sign in with Claude, ChatGPT, or GitHub Copilot, or bring an API key for any major provider or local model.
- **A team, not just a chat.** A lead agent splits the work across sub-agents that run in parallel. Open any of them to watch, or keep working while they run.
- **You stay in control.** Every tool call is checked against your permission rules, and risky steps wait for your approval.
- **Everything around the chat.** Files, Git, pull requests, checks, and dev servers sit next to the conversation, so you can review and merge without leaving it.
- **Plugged into your stack.** GitHub, Jira, Confluence, and MCP servers work out of the box.
- **Works from your phone.** The Android app and the browser client have a layout made for small screens.
- **Yours.** Free under Apache-2.0. No analytics. Your data and keys stay on your machine.

## Shape it by asking

You don't have to learn Nerve's configuration files. Start a conversation with the built-in **Forge** profile, say what you want, and Forge writes the setup, checks it, and reloads Nerve:

- _"Follow our conventions"_ adds a skill or project instructions.
- _"Start the dev server with one click"_ adds a launch.
- _"Show Sentry errors in a side panel"_ builds an extension.
- _"Connect to Linear"_ adds an MCP server.
- _"Stop asking before running the tests"_ adds a permission rule.

No restarts. Anything that could widen what agents can run or reach waits for your approval. Project setup lives in your repo, so your whole team gets it. See [Configure Nerve by chat](https://nerve.tlmtech.dev/guides/configure-by-chat/).

## Run it headless

The server needs no screen. On a Linux machine that stays on, this starts it together with the web client and lets your own devices in over [Tailscale](https://tailscale.com):

```sh
npx @nervekit/web@latest --tailscale
```

Connect from a browser, or from the Android app: the APK is on every [GitHub release](https://github.com/ThilinaTLM/nerve/releases). Each device pairs once. See [Nerve on a Linux server](https://nerve.tlmtech.dev/operations/linux-server/) and [Phone and remote access](https://nerve.tlmtech.dev/operations/lan-mobile/).

## Develop from source

You need rustup (the toolchain is pinned in `rust-toolchain.toml`), Node.js 24 or newer and pnpm.

```sh
pnpm install
cargo xtask js build   # the files the server ships
cargo xtask dev        # desktop app and server on development data
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Support

If Nerve helps you, a GitHub star helps others find it. You can also [support development on Patreon](https://www.patreon.com/cw/thilinatlm).

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Report security issues as described in [SECURITY.md](SECURITY.md).

Model and provider streaming is built on [@earendil-works/pi-ai](https://github.com/earendil-works/pi) by Mario Zechner (MIT).
