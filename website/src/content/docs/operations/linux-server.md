---
title: Nerve on a Linux server
description: Run Nerve on a Linux machine without a desktop and use it from any browser over Tailscale.
sidebar:
  order: 2.5
---

`@nervekit/web` runs the Nerve server together with its web client, without a desktop app. It needs Linux (x64 or arm64) and Node.js 24 or newer.

```sh
npx @nervekit/web@latest --tailscale
```

It prints the address of the web client, the address of the Nerve server and a pairing code, and one link that contains all three. Open the link on a device that is signed in to your tailnet. Each device pairs once.

Without `--tailscale` the web client answers only on the machine itself, at `http://127.0.0.1:3750`.

:::note[One-time Tailscale setup]
Tailscale needs MagicDNS and HTTPS turned on for your tailnet, and permission for your user: `sudo tailscale set --operator=$USER`. The command says so when one is missing.
:::

## Commands

| Command                                | What it does                                                       |
| -------------------------------------- | ------------------------------------------------------------------ |
| `npx @nervekit/web@latest`             | Nerve server and web client                                        |
| `npx @nervekit/web@latest --no-daemon` | Web client only; enter the address of any Nerve server on its page |
| `npx @nervekit/web@latest pair`        | Prints a pairing code for the server that runs on this machine     |

| Option            | Meaning                                                       |
| ----------------- | ------------------------------------------------------------- |
| `--tailscale`     | Let your other devices in, over Tailscale                     |
| `--port <port>`   | Port of the web client on this machine (default 3750)         |
| `--home <dir>`    | Nerve home (default `$NERVE_HOME` or `~/.nerve`)              |
| `--ttl <seconds>` | With `pair`: how long the code works, 30 to 300 (default 120) |

To run only the server, on Linux, macOS or Windows, use `npx @nervekit/server@latest`. It also serves the browser client itself, on port 3747. `--help` lists its options.

If a Nerve server already runs for the home, for example the desktop app's, the command uses it instead of starting a second one.

## Good to know

- **`--tailscale` turns on remote access through Tailscale** in the server's settings, which stays on for later starts and replaces another chosen method. Turn it off in **Settings → Remote access**. The web client itself is only on your tailnet while the command runs, on port 8443.
- **It runs in the foreground.** Ctrl+C, or closing the terminal, stops the web client and the server it started. Use `tmux` or a systemd service to keep it running.

- **If a storage upgrade fails**, the command says why and keeps running when you can still decide what to do. Open the web client on that machine to try again or restore your previous data. Private access may be off until then; from another computer, forward both ports: `ssh -L 3750:127.0.0.1:3750 -L 3747:127.0.0.1:3747 <host>`, with the server's port as the command prints it.

## Next steps

- [Phone and remote access](/operations/lan-mobile/)
- [Security](/operations/security/)
