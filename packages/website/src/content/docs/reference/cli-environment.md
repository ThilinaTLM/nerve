---
title: CLI and environment reference
description: Desktop and daemon flags, environment variables, defaults, and precedence.
sidebar:
  order: 1
---

## Desktop CLI

| Option                   | Meaning                                                 |
| ------------------------ | ------------------------------------------------------- |
| `--local`                | Run/select an owned local daemon; default agent profile |
| `--connect <url>`        | Connect to an existing HTTP(S) daemon origin            |
| `--pair-code <CODE>`     | One-time pairing code for `--connect`                   |
| `--token <token>`        | Deprecated: remote daemon token                         |
| `--host <host>`          | Owned-daemon bind host                                  |
| `--port <1-65535>`       | Owned-daemon HTTP port                                  |
| `--https-port <1-65535>` | Mobile HTTPS port                                       |
| `--allow-remote`         | Permit non-loopback binding                             |
| `--mobile-https`         | Generate/use local-CA HTTPS setup                       |
| `--help`, `-h`           | Launcher help                                           |
| `--version`, `-v`        | Package version                                         |

Pass app options after `--` when using `npx` or `pnpm dlx`.

## Nerve environment

| Variable                               | Purpose / default                                                                         |
| -------------------------------------- | ----------------------------------------------------------------------------------------- |
| `NERVE_HOME`                           | Portable state root; `~/.nerve`                                                           |
| `NERVE_HOST`                           | Daemon bind host; `127.0.0.1`                                                             |
| `NERVE_PORT`                           | HTTP port; normal default 3747                                                            |
| `NERVE_HTTPS_PORT`                     | Mobile HTTPS port; source desktop default 3748, server fallback HTTP+1                    |
| `NERVE_ALLOW_REMOTE=1\|0`              | Enable/disable LAN access; enable implies wildcard host when none supplied                |
| `NERVE_MOBILE_HTTPS=1\|0`              | Enable/disable mobile HTTPS                                                               |
| `NERVE_DAEMON_TOKEN`                   | Deprecated token for `--connect`; secret                                                  |
| `NERVE_PUBLIC_URL`                     | Public origin behind a reverse proxy; used in pairing links and the `Host` allowlist      |
| `NERVE_TRUST_PROXY_PEERS`              | Proxy addresses or CIDR ranges allowed to set `X-Forwarded-*` headers                     |
| `NERVE_ALLOWED_HOSTS`                  | Extra DNS names accepted in the `Host` header (comma separated)                           |
| `NERVE_ALLOWED_ORIGINS`                | Origins whose web client may connect, besides pages on your own machine (comma separated) |
| `NERVE_WEB_DIST`                       | Override built Workbench asset directory                                                  |
| `NERVE_DAEMON_STARTUP_TIMEOUT_MS`      | Owned readiness timeout; 60000                                                            |
| `NERVE_DAEMON_MAX_OLD_SPACE_MB`        | Owned Node heap cap; 4096 default, values below 512 are raised to 512                     |
| `NERVE_MAX_CONCURRENT_MODEL_RUNS`      | Override automatic primary model-run concurrency; 1–32                                    |
| `NERVE_MAX_PARALLEL_TOOLS_PER_RUN`     | Override automatic parallel tools per conversation; 1–16                                  |
| `NERVE_MAX_ACTIVE_PROCESSES`           | Override automatic global managed-process capacity; 1–256                                 |
| `NERVE_API_TARGET`                     | Vite UI development daemon target                                                         |
| `NERVE_LOGGING_ENABLED=1\|0`           | Enable/disable persistent application logs                                                |
| `NERVE_PERFORMANCE_DIAGNOSTICS=1\|0`   | Enable/disable local performance sampling                                                 |
| `NERVE_ELECTRON_OZONE_PLATFORM`        | Linux: `x11`, `wayland`, `auto`                                                           |
| `NERVE_ELECTRON_FONT_RENDER_HINTING`   | Linux: `system`, `none`, `slight`, `medium`, `full`; default slight                       |
| `NERVE_ELECTRON_REMOTE_DEBUGGING_PORT` | Desktop: expose Chrome DevTools Protocol on `127.0.0.1:<port>`                            |
| `NERVE_ELECTRON_USER_DATA`             | Desktop: absolute Electron profile path outside `NERVE_HOME`                              |
| `NERVE_DEBUG_PROXY=1`                  | Redacted startup proxy diagnostics                                                        |

The DevTools port gives any local process full control of the desktop window, so set it only for automation or debugging, such as connecting an automation tool. Without a valid port the variable is ignored with a warning.

Standard `HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY`, `NODE_EXTRA_CA_CERTS`, `ELECTRON_GET_USE_PROXY`, and `ELECTRON_MIRROR` apply to proxy/download scenarios.

Managed application settings resolve CLI → environment → saved settings → defaults. Explicit boolean `0`/`false` values are overrides. Settings shows the effective source and locks CLI/environment-controlled fields. `--allow-remote` or `NERVE_ALLOW_REMOTE=1` implies `0.0.0.0` when no host was supplied. Never place tokens or proxy credentials in committed config/examples.
