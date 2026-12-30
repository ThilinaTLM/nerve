---
title: Connectivity, ports, and tokens
description: Diagnose daemon startup, port collisions, authentication, LAN certificates, and remote reconnects.
sidebar:
  order: 3
---

## Local daemon does not become ready

Check `<NERVE_HOME>/logs`, then confirm whether 3747 is already in use. The desktop app uses a healthy running daemon; an unrelated listener or stale daemon metadata can prevent readiness. Use an explicit `--port`/`NERVE_PORT` for isolation rather than killing an unknown process.

The app waits up to 60 seconds for a daemon it starts (`NERVE_DAEMON_STARTUP_TIMEOUT_MS`). It checks the daemon every 5 seconds and restarts its own after three failed checks, a limited number of times. A daemon started elsewhere and a remote one are never restarted.

## Saved port appears ignored

Configuration precedence is CLI → environment → saved settings → defaults. Inspect the environment the app is started from, and use an explicit override.

## Browser shows unauthorized

A browser or phone that is not paired sees the pairing screen. Create a code in **Settings → Remote access** on a signed-in client, or run `npx @nervekit/server@latest pair` on the host, and enter it (or open the link with `#pair=CODE`). Codes are single use, expire after about two minutes, and are locked after five wrong guesses; `RATE_LIMITED` means wait and retry. Pairing over plain HTTP from another machine is refused (`TLS_REQUIRED`); use the HTTPS address shown in **Settings → Remote access**. If a device was revoked, expired (180 days, or 30 idle), or its cookies were cleared, pair it again. If no paired device is left, run `npx @nervekit/server@latest pair` on the host. A `421` response means the `Host` header is not allowed; use the machine's address or add the name to `NERVE_ALLOWED_HOSTS`.

## Access from the same network fails

Install the generated local CA on the device, not merely the leaf certificate (with **Certificate** set to **First time**, the pairing QR code opens a setup page that does this). A network you join later is offered within a few seconds. Host changes can rotate the leaf. Confirm the address is included in the generated certificate and that Cloud/firewall rules permit the HTTPS port.

## Remote desktop reconnects forever

Confirm the daemon independently, URL origin, certificate trust, and that this desktop is still paired (revoked devices need a new `--pair-code`). The app never restarts a remote daemon; restart it where it runs.

:::danger
Redact tokens from commands, URLs, screenshots, browser history, and logs before asking for help.
:::
