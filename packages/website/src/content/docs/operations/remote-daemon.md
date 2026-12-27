---
title: Connect to a remote daemon
description: Point the Electron workbench at an existing authenticated daemon.
sidebar:
  order: 3
---

Use remote mode when a daemon already runs on another host or in a separately managed local profile.

```sh
npx @nervekit/desktop@latest -- \
  --connect https://nerve-host.example:3748 \
  --pair-code ABCD-EFGH
```

To reach a daemon from a phone or another browser instead of a desktop shell, see [Private access with Tailscale](/operations/lan-mobile/#private-access-with-tailscale) and [LAN and mobile HTTPS](/operations/lan-mobile/). Use `@next` in place of `@latest` to run the [staging channel](/start/install/#release-channels); a daemon and its clients should run the same version.

Create the one-time code on the daemon's side: **Settings → Devices → Pair a device** in a signed-in client, such as the desktop app on the host. A daemon run from source also has [`node dist/main.js pair`](/operations/hosted-server/#first-sign-in-pairing). The desktop redeems it once and stores a device credential for that origin, encrypted with the operating system's keychain (Electron `safeStorage`). Later launches only need `--connect <url>`. If the device is revoked or expires, the desktop asks for a new code.

`--connect` accepts an HTTP(S) origin; WebSocket URLs are rejected and paths are normalized to the origin. The older `--token <token>` flag and `NERVE_DAEMON_TOKEN` are deprecated and work only when the address is on this computer, such as an SSH port forward: a daemon refuses its token from other machines. Use `--pair-code` instead.

Remote mode is **monitor-only**. The desktop shell health-checks and reconnects but never spawns, restarts, or stops the remote daemon. Local legacy-home migration is skipped because the shell is not taking ownership of remote storage.

The shell also treats a healthy pre-existing local daemon as unowned. Quit stops only a child the current Electron process started.

## Failure behavior

Owned daemons receive bounded automatic restart attempts after failed health checks. Existing and remote daemon failures become reconnecting states instead; fix or restart the daemon at its owner.

:::caution
A pairing code or token grants daemon API and WebSocket access. Protect it in process lists, shell history, environment inspection, and support logs. Device credentials are refused over plain HTTP from other machines, so use HTTPS or a secure network tunnel. For a server behind a reverse proxy, see [Hosted server](/operations/hosted-server/).
:::

## Next steps

- [Configuration and ports](/operations/configuration/)
- [Connectivity troubleshooting](/troubleshooting/connectivity/)
