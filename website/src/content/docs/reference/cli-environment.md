---
title: CLI and environment reference
description: Desktop and daemon flags, environment variables, defaults, and precedence.
sidebar:
  order: 1
---

## Desktop CLI

| Option                   | Meaning                                                        |
| ------------------------ | -------------------------------------------------------------- |
| `--local`                | Use the local server, not a saved remote one                   |
| `--connect <url>`        | Connect to an existing HTTP(S) daemon origin                   |
| `--pair-code <CODE>`     | One-time pairing code for `--connect`                          |
| `--host <host>`          | Owned-daemon bind host                                         |
| `--port <1-65535>`       | Owned-daemon HTTP port                                         |
| `--https-port <1-65535>` | Mobile HTTPS port                                              |
| `--allow-remote`         | Permit non-loopback binding                                    |
| `--mobile-https`         | Generate/use local-CA HTTPS setup                              |
| `--home <dir>`           | Nerve home (default `$NERVE_HOME` or `~/.nerve`)               |
| `--attach`               | Only connect to a running server; never start one              |
| `--theme <name>`         | `nerve-light`, `nerve-dark`, `melange-*`, `graphite`, `indigo` |
| `--size <W>x<H>`         | Initial window size                                            |
| `--help`, `-h`           | Launcher help                                                  |
| `--version`, `-v`        | Package version                                                |

Pass app options after `--` when using `npx` or `pnpm dlx`.

## Nerve environment

| Variable                             | Purpose / default                                                                    |
| ------------------------------------ | ------------------------------------------------------------------------------------ |
| `NERVE_HOME`                         | Portable state root; `~/.nerve`                                                      |
| `NERVE_NODE`                         | Path of the Node.js 24+ the server uses; the launchers set it                        |
| `NERVE_HOST`                         | Daemon bind host; `127.0.0.1`                                                        |
| `NERVE_PORT`                         | HTTP port; normal default 3747                                                       |
| `NERVE_HTTPS_PORT`                   | Mobile HTTPS port; HTTP+1 unless set                                                 |
| `NERVE_ALLOW_REMOTE=1\|0`            | Enable/disable LAN access; enable implies wildcard host when none supplied           |
| `NERVE_MOBILE_HTTPS=1\|0`            | Enable/disable mobile HTTPS                                                          |
| `NERVE_PUBLIC_URL`                   | Public origin behind a reverse proxy; used in pairing links and the `Host` allowlist |
| `NERVE_TRUST_PROXY_PEERS`            | Proxy addresses or CIDR ranges allowed to set `X-Forwarded-*` headers                |
| `NERVE_ALLOWED_HOSTS`                | Extra DNS names accepted in the `Host` header (comma separated)                      |
| `NERVE_WEB_DIST`                     | Serve the web client from another folder                                             |
| `NERVE_DAEMON_STARTUP_TIMEOUT_MS`    | Owned readiness timeout; 60000                                                       |
| `NERVE_MAX_CONCURRENT_MODEL_RUNS`    | Override automatic primary model-run concurrency; 1–32                               |
| `NERVE_MAX_PARALLEL_TOOLS_PER_RUN`   | Override automatic parallel tools per conversation; 1–16                             |
| `NERVE_MAX_ACTIVE_PROCESSES`         | Override automatic global managed-process capacity; 1–256                            |
| `NERVE_LOGGING_ENABLED=1\|0`         | Enable/disable persistent application logs                                           |
| `NERVE_PERFORMANCE_DIAGNOSTICS=1\|0` | Enable/disable local performance sampling                                            |
| `NERVE_DEBUG_PROXY=1`                | Redacted startup proxy diagnostics                                                   |

Standard `HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY` and `NODE_EXTRA_CA_CERTS` apply to outgoing connections.

Managed application settings resolve CLI → environment → saved settings → defaults. Explicit boolean `0`/`false` values are overrides. Settings shows the effective source and locks CLI/environment-controlled fields. `--allow-remote` or `NERVE_ALLOW_REMOTE=1` implies `0.0.0.0` when no host was supplied. Never place tokens or proxy credentials in committed config/examples.
