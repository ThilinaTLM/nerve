---
title: Extension model
description: Add protocol operations/events, tools, skills, and suggestions at their owning layers.
sidebar:
  order: 7
---

## Protocol operations and events

1. Add domain request/result or event schemas in `crates/nerve-contracts`.
2. Register method/event metadata in the centralized catalog.
3. Add server handler, authorization, routing, and persistence behavior in the owning crate and `nerve-server`.
4. Add client behavior in `nerve-app`.
5. Negotiate capability where needed.
6. Test schema rejection, role/routing, replay/recovery, and security boundaries.

Protocol v1 does not accept aliases, raw/private frames, or breaking changes disguised as optional fields. Additive evolution must preserve strict parsing and negotiated behavior.

## Agent tools

Define tool name/schema/risk/execution mode in the owning manifest, implement a bounded executor or host adapter, integrate availability/policy, add presentation when generic rendering is insufficient, and test destructive/concurrent/error boundaries. Shared tool names belong in contracts.

## Built-in extensions

An extension is a unit of capability with its own settings, accounts, and permissions. It contributes `quick_script` namespaces and optionally direct tools. The built-ins are Web Search, Atlassian, Diagrams, Image generation, and Image explanation; users manage them under [Extensions](/integrations/extensions/). Users and projects can also install their own extensions as folders; see [Extension locations and trust](/reference/extensions/). The extension API is documented in the type declarations of the [`@nervekit/extension-sdk`](https://www.npmjs.com/package/@nervekit/extension-sdk) package, and the built-in **configure-nerve** skill (required by the Forge profile) builds extensions by chat.

Each is a definition written with `@nervekit/extension-api` and method code that reaches the world only through its `ctx`. For the built-ins, the source is in `crates/nerve-extensions/js/extensions/<id>` and the server embeds the built files from `crates/nerve-extensions/assets/extensions/<id>`. The definition declares:

- **Settings** as a small typed schema, from which the Settings page, scope rules (user, project, profile), defaults, and trust handling are generated.
- **Accounts** by kind: fields, typed-in secrets (one or several), how they are sent (bearer, basic, header, or query parameter), credential origins, and a provider. Providers are typed-in secrets (the default), standard OAuth 2.0 (authorization code with PKCE, or device code, refreshed before it expires), or the extension's own **credential provider** for request signing (AWS SigV4), token exchanges (GitHub Apps), and other sign-in flows. Extension code never sees a credential: `ctx.http` adds it on the host side, only for the account's own origins, on every redirect hop. A credential provider is code in its own sandbox with no free network access (it reaches only its declared sign-in origins), and changing it asks you to allow the extension again. An extension can also declare that it **uses** a platform's accounts (for example every GitHub account), whichever extension defined them, with its own consent for the platform and scopes.
- **Namespaces**: a method table with a declared risk, operation name, and targets per method, plus declarations and doc topics that `sdk.describe` and `sdk.docs` serve to the agent.
- **Direct tools** such as `web_search` and `explain_image`, with a declarative card view.
- **Permissions**: the network origins it may reach, the model services it uses (`models`: `image`, `vision`, `text`).

The built-in list is in `crates/nerve-extensions/src/host/builtins.rs`. Permission rule sets select extension operations by risk (`external_read`, `external_write`), not by name. Settings live in `config/extensions.json` and accounts in the home's database, encrypted ([configuration](/operations/configuration/#extension-settings-and-accounts)). Declarations of every field and `ctx` service are in `packages/extension-api/src` (`definition.ts`, `settings.ts`, `authorization.ts`, `credentials.ts`, `host.ts`); the runtime and nested authorization are described in the repository's `docs/architecture/code-mode.md` and `extension-platform.md`.

## Content extensions

Skills and `AGENTS.md`/`APPEND_SYSTEM.md` resources extend instructions without code changes. Official built-in Nerve skills live in `assets/skills/` ( all off by default; the `forge` profile requires `configure-nerve`, `skillsmith` and `prompt-engineering`); skill loading and prompt formatting are in `nerve-config`, and executable capabilities in `nerve-tools`. Prompt suggestions add contextual reusable prompts and optional explicitly trusted predicates. These content sources require clear precedence and trust documentation.

## Package boundaries

Put transport-neutral contracts below hosts. Keep the design system (`nerve-ui`) free of application logic. Prefer one owning source over adapter-level compatibility shims.

## Next steps

- [Protocol extension details](/developers/protocol/v1/extension-model/)
- [Contributing](/developers/contributing/)
