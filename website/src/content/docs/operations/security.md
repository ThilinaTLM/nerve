---
title: Security model
description: Understand local-first boundaries, tokens, permissions, credentials, and network risks.
sidebar:
  order: 6
---

Nerve is a powerful local coding harness, not a sandbox. It can read and write source, execute local processes, use configured credentials, and contact providers or integrations.

## Default boundary

The daemon binds to loopback by default and requires a local token for API and WebSocket access. The desktop app is a native program that reads that token from your Nerve home; it talks to the daemon over HTTP and Nerve Protocol, as other clients do.

## Permission policy

Read-only, Supervise, Auto, and Draft are the built-in permission rule sets governing agent tool dispatch. Read-only allows local inspection and external reads (web, Jira and Confluence reads) and denies the rest; external writes need Supervise approval or Auto. Draft is for planning: it allows reads and plan files and denies other changes. These reduce authority and create review points; they do not isolate commands or Python from the operating system.

User overrides are stored under `<NERVE_HOME>/config/permissions.json`; project overrides use `.nerve/config/permissions.json`. Project allow rules require exact-content trust, so externally edited rules must be reviewed again. A sub-agent has its own profile-selected read-only or autonomous rule set; enabling Developer grants unattended shared-worktree mutation, not merely another read tool.

Direct user-initiated Git/PR/editor actions have their own UI confirmations and are not agent tool approvals.

## Resource containment

Managed commands have bounded-output, concurrency, and tree-termination controls. Foreground Bash timeout behavior depends on auto-promotion settings; background Bash has no time limit. Linux desktop additionally runs the daemon in a delegated cgroup v2 scope and applies aggregate CPU, memory, and process/thread limits to Git and launch trees, and one shared memory limit to all agent commands. Windows 11 uses Job Objects with equivalent job-level limits. macOS has no direct equivalent, so hard tree-wide CPU, memory, and process-count limits are reported unsupported.

Resource containment protects daemon availability; it is not a security sandbox. Commands still run as the same user and retain filesystem, network, credential, and same-user process access. On Linux, `NERVE_ALLOW_UNCONTAINED_PROCESSES=1` explicitly disables the default delegated-scope requirement for compatibility and should be used only when that weaker behavior is understood.

## Credentials and external data

Provider, Tavily, Atlassian, and other secrets, including extension account credentials (API tokens, OAuth tokens), use encrypted storage where implemented; accounts are encrypted in the Nerve home's database with the local master key. Project files select an extension account by ID and never contain its secret. At execution time, the selected service or child process necessarily receives credentials. Logs, artifacts, prompts, imported project instructions, and external tool output can still expose sensitive information.

Network-capable paths include model calls, OAuth, Git remotes, web tools, Jira/Confluence, the Kroki diagram server, image generation and explanation, voice transcription, badges in Markdown previews, and commands/Python. Local-first is not offline-only.

Opening a Markdown file in a preview loads pictures from the project only. The exception is status badges (a CI run, a package version): the server requests an HTTPS address that names a badge, from public hosts only and without anything about you, and shows the answer if it is a small picture. Other web pictures, and pictures an agent embeds in its replies, appear as chips that load nothing until you click them. Scripts, styles, and frames in a file's HTML are ignored.

## Remote access

Non-loopback binding requires explicit opt-in. Each phone, browser, or remote desktop gets its own revocable device credential, obtained with a short-lived, single-use pairing code that travels in the URL fragment; the daemon token never appears in a URL or QR code. Devices expire after 180 days or 30 idle days, and you can revoke them in **Settings → Devices**. **Private access with Tailscale** serves Nerve to your tailnet through a loopback-only listener: Nerve itself isn't bound to the network, requests on it are treated as remote clients that must still pair, and Funnel requests are refused (see [Private access](/operations/lan-mobile/#private-access-with-tailscale)). **Direct access** lets the desktop and Android apps connect over iroh, end-to-end encrypted: apps that are not paired are disconnected before they can send a request, except while a pairing code is waiting, and a credential works only with the key of the app it was made for (see [Direct access](/operations/lan-mobile/#direct-access-for-the-nerve-apps)). Behind a reverse proxy with `publicUrl` set, devices pair the same way; prefer Tailscale or a trusted network to a public address. A `Host` allowlist protects against DNS rebinding, and pairing is refused over plain HTTP from other machines. Access events are logged to `logs/access-audit.jsonl`. Self-signed mobile HTTPS protects transport on a trusted LAN but is not an Internet-exposure solution. See [LAN and mobile HTTPS](/operations/lan-mobile/) and [Hosted server](/operations/hosted-server/).

## Quick script sandbox

[Quick script](/guides/quick-script/) runs agent-written JavaScript in an embedded QuickJS sandbox with no filesystem, network, or Node access and limits on memory, time, output, and calls. Its only effects are SDK calls, and each call is checked against your permission policy, so a script can't exceed what the tool call was approved for. Extensions reach the network only through their declared origins, and credentials are added by Nerve rather than visible to the script. This limits what a script can reach; it doesn't make the services it talks to, or the content they return, trustworthy.

## Project trust

`AGENTS.md`, `.nerve/APPEND_SYSTEM.md`, skills, prompt-suggestion JavaScript, and other repository content can influence behavior. Review unfamiliar projects before enabling executable predicates or broad permissions.

Configuration that changes agent behavior, in your Nerve home or the project (`agent.json`, permission files and rule sets, `extensions.json`, profiles, skills, prompt suggestions, MCP server entries, and the project's prompt templates), is ignored until you trust its exact content. Each item is **Needs review**, **Trusted**, or **Declined**, and you decide it in Settings; agent tools, Quick script, and extensions can't reach those decisions. Configuration Nerve writes for you through Settings stays trusted. See [Configuration](/operations/configuration/#trust).

[MCP servers](/integrations/mcp/) can start programs and send data to URLs. Each entry needs your trust, and a started stdio server isn't checked as a Bash command; calling one of its tools counts as destructive in a Quick script. Installed [extensions](/reference/extensions/) run sandboxed and load only after you review and allow them.

:::danger[Beta]
Use recoverable Git workspaces, least authority, and trusted networks. Report vulnerabilities privately through the repository [security policy](https://github.com/ThilinaTLM/nerve/blob/main/SECURITY.md).
:::

## Next steps

- [Agent controls](/guides/agent-controls/)
- [LAN/mobile access](/operations/lan-mobile/)
- [Persistence and security architecture](/developers/persistence-security/)
