---
title: Install Nerve
description: Launch the Nerve desktop app from npm.
sidebar:
  order: 2
---

Nerve requires **Node.js 24 or newer**. Nerve's server is a native program, but it uses Node to run the library that talks to model providers.

`npx @nervekit/desktop` runs on Linux, macOS and Windows, on x64 and arm64. Linux needs glibc (Alpine and other musl systems are not supported) and the X11 or Wayland, xkbcommon, fontconfig, Vulkan and ALSA libraries. The macOS and Windows builds are tested far less than the Linux one.

## Launch from npm

Choose the command for your package manager.

**npm**

```sh wrap
npx @nervekit/desktop@latest
```

**pnpm**

```sh wrap
pnpm dlx @nervekit/desktop@latest
```

The first launch downloads the desktop program and the server for your operating system and CPU. Later launches use the package manager cache. Nerve ships through npm; there are no native installers.

On launch, the desktop app starts a local server (the daemon) on `127.0.0.1:3747`, or uses one that is already running for your Nerve home.

Closing the window quits Nerve and stops the daemon it started. Nerve asks first when that would stop a running agent, command or launch. There is no tray icon and no background mode. A daemon that was already running, or a remote one, is left alone.

## Other ways to run Nerve

- `npx @nervekit/server@latest` runs only the server, on the same systems.
- `npx @nervekit/web@latest` runs the server and the browser client, on Linux: see [Nerve on a Linux server](/operations/linux-server/).
- The Android app is a file on each [GitHub release](https://github.com/ThilinaTLM/nerve/releases), `nerve-android-<version>.apk`, for arm64 phones with Android 8 or newer. It connects to a server on another machine. Android asks you to allow installing apps from your browser.

## Update

Quit Nerve, then run the `@latest` command again. **Settings → About** says when a newer release exists and has the command to copy.

The Android app works only with a server of the same version. Its connect page links to a newer stable release. When the server is newer than the app, the page has a button that downloads the app for the server's version, also for a pre-release. Install it over the old app; your pairings stay.

## Where Nerve keeps your data

Nerve stores settings, credentials, conversations, and logs in `~/.nerve`. Your code stays in your project folders. Set `NERVE_HOME` to use a separate home, for example when testing.

:::note
Nerve upgrades an older home when it starts, without asking. Back it up first: read [Back up, move, and upgrade data](/operations/storage-migration/).
:::

## Release channels

Every release is published to the **staging** channel (npm `next`) first and is later promoted to the **stable** channel (npm `latest`), once it has had time to show bugs. The commands above install stable. To try new versions early, launch `@next`. The same tags apply to the other packages, such as the `@nervekit/extension-sdk` that [extensions](/guides/build-extensions/) build on. To try them early, launch `@next`:

```sh wrap
npx @nervekit/desktop@next
```

`npm view @nervekit/desktop dist-tags` shows which version each channel points at.

:::caution
A home opened by a staging version may be migrated to a storage format that the current stable version cannot open, and there is no way back. Use a separate home for staging, with its own port so it can run next to stable:

```sh wrap
NERVE_HOME="$HOME/.nerve-staging" NERVE_PORT=3757 npx @nervekit/desktop@next
```

:::

Want to run Nerve from source? See [Development setup](/developers/development/).

## If installation fails

Behind a corporate proxy, see [Install and proxy troubleshooting](/troubleshooting/install-and-proxy/). For window problems on Linux, see [Platform troubleshooting](/troubleshooting/platform/).

## Next steps

- [Connect a provider](/start/providers/)
- [Open your first project](/start/first-project/)
