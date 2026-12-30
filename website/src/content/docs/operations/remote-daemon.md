---
title: Connect to a remote daemon
description: Point the desktop app at a server that runs somewhere else.
sidebar:
  order: 3
---

Use remote mode when a daemon already runs on another host or in a separately managed local profile.

```sh
npx @nervekit/desktop@latest -- \
  --connect https://nerve-host.example:3748 \
  --pair-code ABCD-EFGH
```

To reach a daemon from a phone or another browser instead of the desktop app, see [Private access with Tailscale](/operations/lan-mobile/#private-access-with-tailscale) and [LAN and mobile HTTPS](/operations/lan-mobile/). Use `@next` in place of `@latest` to run the [staging channel](/start/install/#release-channels); a daemon and its clients should run the same version.

Create the one-time code on the daemon's side: **Settings → Remote access** in a signed-in client, or `npx @nervekit/server@latest pair` on the host. The desktop redeems it once and stores a device credential for that origin, in the operating system's credential store. Where there is none, the app keeps it until you quit and needs a new code next time. Later launches only need `--connect <url>`. If the device is revoked or expires, the desktop asks for a new code.

`--connect` accepts an HTTP(S) origin, or the `iroh://` address that **Settings → Remote access** shows with [Direct (iroh)](/operations/lan-mobile/#direct-access-for-the-nerve-apps) chosen, which needs no VPN or open port. The device credential then works from this app only; WebSocket URLs are rejected and paths are normalized to the origin. The old `--token` flag is gone: pair with a code.

In remote mode the desktop app connects and reconnects, and never starts, restarts or stops the remote server. The client and the server must be the same Nerve version.

The app also leaves alone a local server that was already running. Quitting stops only a server that the app started.

## Failure behavior

A server the app started is restarted when it exits, a limited number of times. A server started elsewhere shows as reconnecting; fix or restart it where it runs.

:::caution
A pairing code grants daemon API and WebSocket access. Protect it in process lists, shell history, environment inspection, and support logs. Device credentials are refused over plain HTTP from other machines, so use HTTPS or a secure network tunnel. For a server behind a reverse proxy, see [Hosted server](/operations/hosted-server/).
:::

## Next steps

- [Configuration and ports](/operations/configuration/)
- [Connectivity troubleshooting](/troubleshooting/connectivity/)
