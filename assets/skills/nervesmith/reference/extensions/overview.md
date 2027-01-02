# SDK extensions at a glance

A map of what an SDK extension can do and which file explains each part. Read it once per extension task, then open only the files the feature needs. Exact types: `reference/extensions/api.md`.

## What the user gets

An SDK extension adds capabilities for the agent; it brings no screens of its own (panels: `reference/extensions/panels.md`). It cannot run commands or start programs on the user's machine; for a CLI, use a skill. Choose the parts with the user (`reference/extensions/build.md`, step 2).

| Part             | The user gets                                                                    | Fits                                             | Read                                                  |
| ---------------- | -------------------------------------------------------------------------------- | ------------------------------------------------ | ----------------------------------------------------- |
| Script namespace | Agents call `<namespace>.<method>()` in `quick_script`                           | Agent access to a service, combinable in scripts | `reference/extensions/backend.md`                     |
| Direct tool      | A tool the agent calls without a script, optionally with its own result card     | The one or two calls agents need most often      | `reference/extensions/backend.md` ("Direct tools")    |
| Account kind     | Accounts in Settings → Accounts that the extension's requests are signed in with | A service that needs credentials                 | `reference/extensions/backend.md` ("An account kind") |

## Where code runs

|               | Backend (`src/extension.ts`, methods)                      | Credential provider (`src/credentials.ts`)                                            |
| ------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| Runtime       | QuickJS sandbox, no Node.js built-ins or timers            | Its own QuickJS sandbox per operation, no timers                                      |
| Network       | `ctx.http` to `permissions.network` only                   | `ctx.http` to `signInOrigins` only, in `signIn`, `refresh`, `revoke`; none in `apply` |
| Credentials   | Never sees them; `auth` on a request adds them             | Sees the account's secrets and state                                                  |
| Asks the user | Never; Nerve asks for approval from `risk` and `authorize` | `ctx.ui` during `signIn`                                                              |
| Keeps data    | `ctx.store`                                                | The `state` it returns; the host encrypts it                                          |
| Read          | `reference/extensions/backend.md`                          | `reference/extensions/backend.md` ("An account kind")                                 |

## Accounts and sign-in

The user adds accounts in Settings → Accounts; the extension declares an account kind and an `account` setting that selects one. Take the first row that fits:

| The service signs in with                                                                  | Declare                                     | Code you write                                         |
| ------------------------------------------------------------------------------------------ | ------------------------------------------- | ------------------------------------------------------ |
| A token, password or API key the user types in                                             | `secret` or `secrets`, and `auth`           | None                                                   |
| Standard OAuth 2.0 (authorization code or device code)                                     | `provider: { type: "oauth2", ... }`         | None                                                   |
| Anything else: request signing (AWS SigV4), a token exchange, SSO with a loopback redirect | `provider: "extension"` and `signInOrigins` | `src/credentials.ts`; the user sees it as broad access |
| Accounts another extension already defines                                                 | `uses: [{ platform }]`                      | None                                                   |

Credential code has no timers, so it cannot poll; use `ctx.ui.loopback` for a browser redirect, or the `oauth2` provider for device-code flows. Details: `reference/extensions/backend.md` ("An account kind"); types: `AccountKindData` in `reference/extensions/api/extension-api/settings.d.ts`, `defineCredentialProvider` in `reference/extensions/api/extension-api/credentials.d.ts`.

## Examples and tests

In a scaffolded project the SDK is at `node_modules/@nervekit/extension-sdk/`. Read files there by path; the folder can be a symlink, which `find` does not follow without `-L`.

- The scaffold's sample, with its tests, is the starting point.
- `examples/aws-sigv4/`: an account kind whose requests are signed in `apply` (typed-in AWS keys).
- `examples/github-app/`: a credential provider that exchanges a signed JWT for a token in `signIn` and `refresh`.

Test helpers come from `@nervekit/extension-sdk/testing`:

| Test                                         | Helper                                                                 | Declared in                                           |
| -------------------------------------------- | ---------------------------------------------------------------------- | ----------------------------------------------------- |
| Backend methods: `parse`, `authorize`, `run` | `createFakeContext`                                                    | `reference/extensions/api/extension-api/testing.d.ts` |
| Credential operations                        | `createFakeCredentialContext`; scripted `http` and `ui`, no `loopback` | `reference/extensions/api/extension-api/testing.d.ts` |

## Other topics

| Topic                                                                          | Read                                       |
| ------------------------------------------------------------------------------ | ------------------------------------------ |
| Definition decisions, icons, agent-facing text limits, states                  | `reference/extensions/manifest.md`         |
| What the user reviews before allowing it, least privilege                      | `reference/extensions/security.md`         |
| User or project scope, sharing, updates                                        | `reference/extensions/sharing.md`          |
| Writing namespace summaries, method doc comments, tool descriptions and errors | `../prompt-engineering/reference/tools.md` |
