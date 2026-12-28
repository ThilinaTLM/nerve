# Extension platform

An **extension** is a unit of capability with its own settings, accounts and permissions. It adds `quick_script` namespaces and optionally direct tools. Only a [personal extension](#personal-extensions) brings screens of its own.

Built-in extensions (Web Search, Atlassian, Diagrams, Image generation, Image explanation) live in `crates/nerve-extensions/js/extensions/` and are compiled into the program. Installed extensions are folders the user builds or receives. Both use [`@nervekit/extension-api`](../../packages/extension-api/src/types.ts) and run in QuickJS. The doc comments of that package describe the API; this page covers design and security rules. Related: [code mode](code-mode.md), [permissions](permissions.md), [configuration](configuration.md#extension-settings).

| Concern                                   | Code                                                               |
| ----------------------------------------- | ------------------------------------------------------------------ |
| Definition, runtimes, `ctx`, direct tools | [`host/`](../../crates/nerve-extensions/src/host/mod.rs)           |
| Installed extensions and consent          | [`catalog/`](../../crates/nerve-extensions/src/catalog/mod.rs)     |
| Accounts, credential vault, sign-in       | [`nerve-pi`](../../crates/nerve-pi/src/accounts/mod.rs)            |
| Server adapters                           | [`adapters/extensions/`](../../crates/nerve-server/src/adapters)   |
| Build tool for installed extensions       | [`packages/extension-sdk`](../../packages/extension-sdk/README.md) |

## Rules

1. **Extension code imports the API (built-ins) or `@nervekit/extension-sdk` (installed) and its own files.** No host objects, `fetch` or file system. _Why:_ `ctx` stays the only way out.
2. **Only the built-in list and conversions of old settings name an extension** outside its folder. The `extension-naming` policy check ([`extension_naming.rs`](../../crates/xtask/src/policies/extension_naming.rs)) enforces this; its exception list only shrinks. Rule sets select extension operations by risk, not by name.
3. **`ctx` exchanges plain data:** JSON values, bytes and handles. Large files stay on the host and move as handles.
4. **The extension declares; the host decides.** Permissions, approvals, network policy and limits are host code.
5. **`parse` and `authorize` get no `ctx`,** so authorization happens before any I/O and the script scan can run them.
6. **Account kinds, namespace ids and tool names are unique** across extensions.

## Sandbox adapter

Each extension has one QuickJS runtime per run ([`code.rs`](../../crates/nerve-extensions/src/host/code.rs)), opened on first use. A runtime without session state is freed after it has been idle for a second; the others end with the run.

- The bundle is one classic script. A runtime library evaluated first supplies the API object, so extension and host share one `ExtensionError`.
- Every `ctx` service is a host call bound to the current invocation. The host accepts a fixed set of method names ([`context.rs`](../../crates/nerve-extensions/src/host/context.rs)).
- `availability` and configuration hooks may read the selected account, model readiness and write logs. The account `test` hook may also use `ctx.http`.
- Built-in and installed extensions have different runtime limits; see `code.rs`. Error messages from installed code are cut before the agent reads them.
- Cancelling the run cancels its invocations.

## Context security

- **Secrets never reach extension code.** `ctx.accounts.selected` returns non-secret fields and the identity the service reported. The host adds the credential to each request itself. A new `ctx` service must never return or echo a secret.
- **Credential origins are checked on every hop.** A credential goes only to the account kind's `origins`; for a platform use, only to the declared origins the definition also covers. Redirects are followed by the host, which adds the credential again only where it is allowed.
- **The network is an allowlist.** `ctx.http` reaches only the manifest's origins: `*` for one host label, `*` alone for any public origin, or a template over an account field or setting. User-supplied destinations may be private; the others pass the SSRF guard on every hop ([`http.rs`](../../crates/nerve-extensions/src/host/http.rs)).
- **Files are authorized.** A method reads a workspace file only through a handle its `authorize` declared.
- **Models are the user's choice.** A `ctx.models` call must name the provider and model of one of the extension's own model settings or, for text and vision, the default model. Anything else is `DENIED` ([`models.rs`](../../crates/nerve-extensions/src/host/models.rs)).
- **`ctx.authorize` cannot raise risk.** It works only inside a method call and is refused above the method's declared risk. The script scan depends on this ([code mode](code-mode.md#permissions)).
- **`riskFromArgs`.** A method whose risk depends on argument values (a raw `request`) declares it. The scan then needs literal arguments; otherwise the script counts as destructive.

## Availability

The extension's switch, the namespace's `enabledBy` settings, `requires` (the selected account exists and is ready) and the optional `availability(ctx)` hook decide what a conversation can use. Reasons and fixes are generated from the manifest ([`availability.rs`](../../crates/nerve-extensions/src/host/availability.rs)). Account ids are local to a Nerve home, so a project file naming an unknown account leaves the extension unavailable; it never falls back to another account.

The Accounts page, account dialog and Test button are generated from the manifest; see [settings](../ui/settings.md).

## Accounts

An **account** is a credential an extension's requests use. The host owns storage, refresh, sign-in, consent and origin checks.

```mermaid
flowchart LR
  B["Extension code<br/>(no credentials)"] -->|request + account| H[ctx.http]
  H -->|apply| V[Credential vault]
  V -->|extension provider| C["Credential sandbox<br/>(sees credentials)"]
  H -->|signed hop, allowed origin only| N[Service]
```

### Account kinds and providers

An account kind declares non-secret fields, typed-in secrets, how requests send them, the allowed origins and a provider ([`settings.ts`](../../packages/extension-api/src/settings.ts)):

- **none** (static): the typed-in secrets, sent as declared.
- **`oauth2`**: OAuth 2.0 run by the host, with authorization code and PKCE or a device code. The client id is an account field; Nerve ships no OAuth apps.
- **`extension`**: the extension's own [credential code](#credential-sandbox).

An account belongs to one kind for life, and its credential is only given to that kind's provider.

### Levels

A **user-level** account is available in every project, a **project-level** one in a single project. Both live in the Nerve home. A kind defined by a project's own extension allows only project-level accounts of that project ([`levels.rs`](../../crates/nerve-pi/src/accounts/levels.rs)). _Why:_ two repositories can define the same kind name with different origins and code.

An `account` setting saved at user scope selects user-level accounts only. Accounts can be moved or duplicated between levels. A copy shares the sign-in, so a rotating refresh token can leave one of the two needing sign-in.

### Platforms and uses

A kind may name a **platform** (`github`). Another extension can declare `uses: [{ platform, scopes?, origins? }]` and offer every account of that platform whose kind covers the origins, and uses `oauth2` if scopes are asked for ([`platforms.rs`](../../crates/nerve-extensions/src/host/platforms.rs)). A use narrows access, never widens it.

Sign-in asks for the scopes of the kind plus those of every enabled user of the platform. When that set grows, the account needs sign-in again.

### Credential vault

[`CredentialVault`](../../crates/nerve-pi/src/accounts/vault.rs) is the only reader and writer of stored credentials ([storage](storage.md#secrets-and-accounts)).

- States are `ready`, `needs_sign_in` and `failed`; `unavailable` is derived when the defining extension is gone or off.
- A request refreshes a token that is about to expire, and once more after a 401, then retries.
- A [background job](background-jobs.md#account-credential-refresh) refreshes accounts that expire soon and were used in the last 30 days.
- One operation runs per account at a time.
- A rejected refresh needs the user; a network or server error changes nothing.
- A credential written by other credential code is not handed to the new code.

One sign-in service ([`signin/`](../../crates/nerve-pi/src/signin/mod.rs)) serves model providers and extension accounts: browser link, device code, choices, a loopback redirect and a relay for remote clients. No agent tool or extension API can start a sign-in ([trust](trust.md)).

### Credential sandbox

Credential code is built from `src/credentials.ts` into `dist/credentials.js`, and the manifest records its hash. Each operation runs in a fresh runtime that shares nothing with the extension's other code ([`credentials.rs`](../../crates/nerve-extensions/src/host/credentials.rs)).

| Operation           | Has                                                                     |
| ------------------- | ----------------------------------------------------------------------- |
| `signIn`            | `crypto`, `http` to the declared sign-in origins, `ui`                  |
| `refresh`, `revoke` | `crypto`, `http` to the declared sign-in origins                        |
| `apply`             | `crypto`, the request with `body.digest()` / `body.bytes()`, no network |

`apply` can only add headers and query parameters, so whatever it sees can only go to the origin the request was already going to. The backend and agent never see provider errors in full. A service that echoes request headers can still leak what `apply` added; users accept the origins when they consent.

## Direct tools

A manifest can add tools for frequent work, such as `web_search` and `explain_image` ([`tools.rs`](../../crates/nerve-extensions/src/host/tools.rs)). A tool is offered only while its extension is on and its requirements are met.

A tool describes its card with a declarative `view`, not UI code; `present` splits a result into agent text and card sections. `ctx.progress` streams into a live `text` or `markdown` section of the running tool. The registry rejects a view that names unknown arguments or repeats section ids.

## Installed extensions

An installed extension is a folder `<root>/<id>/` with sources and a built `dist/`. Nerve reads only `dist/` and never builds or installs anything.

- **Roots:** `<project>/.nerve/extensions/` and `<Nerve home>/agent/extensions/`. For one id, project wins over user; a built-in id cannot be taken. For account kinds, namespaces and tool names, built-ins come first, then user, then project, so a repository cannot take a kind the user already has.
- **Format:** `manifest.json` (the plain data of the definition, plus `version` and `sdkVersion`), `backend.js` and optionally `credentials.js`.
- **Loading:** the host reads the manifest without running code, checks names, sizes, text limits and the SDK version, asks for consent, then runs `backend.js` in a throwaway runtime and refuses the extension if what it registers differs from the manifest ([`installed.rs`](../../crates/nerve-extensions/src/catalog/installed.rs)).
- **Names:** tool names start with the id (hyphens as underscores) and `_`; account kinds start with the id.
- **Compatibility:** `sdkVersion` must lie between `OLDEST_SDK` in `installed.rs` and the running Nerve version. There are no adapters: an older extension is rebuilt, following [`UPGRADING.md`](../../packages/extension-sdk/UPGRADING.md). `public-surface.test.ts` in the SDK fails on any change to the public surface.

### Consent

Nothing installed runs before the user allows it in Settings → Extensions. Consent covers a hash of every file under `dist/`; **any change asks again**, and the review of an update lists only what is new. It is stored as a trusted-resource record ([trust](trust.md#extension-consent)). No agent tool, script namespace or extension can grant it. The review lists network origins, accounts and scopes, models, tools and namespaces ([`consent.rs`](../../crates/nerve-extensions/src/catalog/consent.rs)).

A manifest may still declare `ui` contributions, and the review lists them, but the app shows none.

### Building by conversation

The built-in `configure-nerve` skill (`assets/skills/configure-nerve/`) scaffolds, checks and upgrades extensions with `nerve-ext`. Its scripts run as agent commands under the permission engine. A dev slot points them at this checkout's SDK through `NERVE_EXTENSION_SDK_SPEC`. The scripts `extensions.reload` and `extensions.status` close the loop ([code mode](code-mode.md)).

## Personal extensions

A folder in the same roots with an `index.ts` instead of a manifest is a personal extension: TypeScript that the user's own agent writes and Nerve runs without a build. Today it can show dock panels and ask models; the rest is in [the plan](../../plans/personal-extensions.md).

- **Consent** covers a hash of every file in the folder, and the review opens the source. Hidden files, `node_modules` and links are neither covered nor importable. The approval also covers what buttons do, without further prompts.
- **Code** runs in QuickJS from the approved files in memory ([`personal/`](../../crates/nerve-extensions/src/personal/mod.rs)). The API it gets is [`runtime.js`](../../crates/nerve-extensions/js/personal/runtime.js); agents read it as [`panel-api.d.ts`](../../assets/skills/configure-nerve/reference/extensions/panel-api.d.ts), so change both together. Code that cannot be parsed is refused before the user is asked. Its runtime stays alive, so the state of a panel survives closing the client, but not a restart of the server.
- **Panels** are data: `render` returns a tree of components ([`extension_panels.rs`](../../crates/nerve-contracts/src/domains/extension_panels.rs)) and the client draws them with Nerve's own ([`panels/extension.rs`](../../crates/nerve-app/src/panels/extension.rs)). The server holds the state. A notice says that a panel changed, and clients that show it read it again.
- **Typing** never waits for the server: a field keeps what the user typed until an answer that includes it arrives ([`session.rs`](../../crates/nerve-app/src/extension_panels/session.rs)).
- **Place:** the layout remembers where the panel of an extension was while it is not there, such as in another project or before a new approval.

## Change risk

| Change                                         | Risk                                                                   |
| ---------------------------------------------- | ---------------------------------------------------------------------- |
| New `ctx` service or `http` option             | Security boundary: secrets stay on the host. Update the testing fakes. |
| Credential injection, origins, redirects       | Credential leak. Test each hop.                                        |
| Credential sandbox                             | Test each channel: results, network, errors.                           |
| Declared risk, `ctx.authorize`, `riskFromArgs` | Silent permission widening.                                            |
| Model selection check                          | Credit spent on, or data sent to, a model the user did not choose.     |
| Account kind, account id, credential format    | Needs a migration step ([storage](storage.md#secrets-and-accounts)).   |
