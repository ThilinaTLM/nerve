---
title: Configuration and ports
description: "Where Nerve reads settings from: the config file, environment variables, and desktop flags, and which changes need a restart."
sidebar:
  order: 4
---

This page covers the files, environment variables, and flags that configure Nerve. For a tour of the Settings pages, see [Settings at a glance](/guides/settings/).

Program-level configuration has one resolution order:

1. command-line option;
2. environment variable;
3. saved value in `<NERVE_HOME>/config.json`;
4. product default.

The effective value and its source are visible under **Settings → Advanced**. A control is disabled when an environment variable or command-line option owns it; unset that override and restart before editing it in the UI. An explicit boolean `0` or `false` overrides a saved `true` just as `1` or `true` overrides `false`.

Defaults are `NERVE_HOME=~/.nerve`, host `127.0.0.1`, HTTP port `3747`, remote access off, and mobile HTTPS port `3748`.

## Saved settings

**Settings → Advanced** saves to `<NERVE_HOME>/config.json`. It covers:

- bind host, HTTP/HTTPS ports, remote access, and mobile HTTPS;
- application logging and performance diagnostics;
- log level and how long logs are kept;
- automatic model, tool, and command concurrency;

Enabling **Allow devices on this network** (**Settings → Remote**) also changes a loopback bind host to `0.0.0.0`, so the next daemon launch can accept LAN clients. Disabling it restores `127.0.0.1` when the host is a wildcard. You can still enter a specific interface address in the advanced host field.

Resource concurrency is automatic: at startup the server picks limits from the CPU and memory it finds. The page shows the detected and effective values. Work over a limit waits for its turn. A single shell or Python command may use the whole machine, but commands run at low CPU priority and, on Linux and Windows, together leave at least 15 % of the memory to Nerve and other apps.

The page distinguishes active and saved values. Network, diagnostics and limit changes need a daemon restart. The theme and interface size are set under **Settings → Appearance** and stay on the computer you set them on.

## Extension settings and accounts

[Extensions](/integrations/extensions/) keep their configuration apart from agent preferences:

| File                                      | Holds                                                                                                           |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `<NERVE_HOME>/config/extensions.json`     | Your extension switches and settings                                                                            |
| `<project>/.nerve/config/extensions.json` | Project overrides; ignored until you trust the file's exact content                                             |
| `<NERVE_HOME>/data/` (SQLite)             | Accounts (Atlassian, Tavily, and others): fields, state, and the credential encrypted with `secrets/master.key` |
| `<NERVE_HOME>/secrets`                    | The master key and provider credentials                                                                         |

Accounts are stored in the Nerve home's database, not in a configuration file, at user level or project level (never in the repository). Settings choose an account by ID, and each field resolves from the extension's default, then your settings, then the project's, then an applied [profile](/reference/agent-profiles/). Edits in **Settings → Extensions** are trusted automatically; a file edited elsewhere needs review again. Upgrading to 0.41 moves integration accounts and tool options out of `agent.json` into these files and rewrites permission rules that named the removed Jira, Confluence, diagram, and image-generation tools to Quick script operation rules.

## Edit configuration by chat

The built-in **configure-nerve** skill, turned on by the **Forge** profile, lets the agent edit these files, agent profiles, permission rule sets (`<NERVE_HOME>/config/rule-sets/<id>.json`), launch definitions and skills for you, then reload them and report problems. Files it writes, in your home or the project, still need your trust as described below.

## Trust

Files that can widen what the agent does or runs apply only after you trust their exact content, in your Nerve home as well as in the project: `agent.json`, permission files and rule sets, `extensions.json`, agent profiles, skills, MCP server entries, and prompt-suggestion files. Built-in items need none. Each item is **Needs review**, **Trusted**, or **Declined**. You decide on the page where the item is used: **Review** opens one review dialog with **Not now**, **Decline** and **Trust**, a trusted item offers **Revoke**, and a declined one stays declined, even if the file changes, until you choose **Trust**. Until the project's `agent.json` is trusted, conversations use your user settings; a changed user `agent.json` or permission file keeps its last trusted version in effect. Files Nerve writes keep their trust, edits made elsewhere need a new review, and the agent can't decide for you. Trust state lives in `<NERVE_HOME>/data/nerve.sqlite`. See [Settings at a glance](/guides/settings/#items-you-review).

## Desktop flags

```text
--local
--connect <http(s) URL>
--pair-code <CODE>
--home <dir>
--attach
--theme <name>
--size <W>x<H>
--host <host>
--port <1-65535>
--https-port <1-65535>
--allow-remote
--mobile-https
```

With `--connect`, the app uses the remote server and starts none (see [Remote daemon](/operations/remote-daemon/)). Local bind flags configure an owned daemon and lock the corresponding Settings controls for that launch.

## Environment

Common overrides include:

- `NERVE_HOME`
- `NERVE_HOST`, `NERVE_PORT`, `NERVE_HTTPS_PORT`
- `NERVE_ALLOW_REMOTE`, `NERVE_MOBILE_HTTPS`
- `NERVE_PUBLIC_URL`, `NERVE_TRUST_PROXY_PEERS`, `NERVE_ALLOWED_HOSTS` (see [Hosted server](/operations/hosted-server/))
- `NERVE_LOGGING_ENABLED`, `NERVE_PERFORMANCE_DIAGNOSTICS`
- `NERVE_DAEMON_STARTUP_TIMEOUT_MS`
- `NERVE_MAX_CONCURRENT_MODEL_RUNS`, `NERVE_MAX_PARALLEL_TOOLS_PER_RUN`
- `NERVE_MAX_ACTIVE_PROCESSES`

`NERVE_HOME` and the proxy variables are read at launch and are not saved settings. Secret values are never shown in the settings.

See the [complete CLI/environment reference](/reference/cli-environment/).
