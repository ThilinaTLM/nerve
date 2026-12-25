# 06 Models and accounts

Plan for `crates/nerve-pi` and `js/pi-sidecar`. Part of the [Rust migration](../README.md). Read the [foundation](../foundation.md), [verification](../verification.md), [interfaces](../interfaces.md), [couplings](../couplings.md) and [execution](../execution.md) first; they win over this document.

The code to copy is the tag `rust-migration-base`, checked out in `.nerve/worktrees/reference`. Copy it exactly, including known faults. The approved fault fixes F2 and F3 are in TypeScript (commits `62cd98179` and `b81207392`), so Rust copies the fixed code. The first Rust release changes no stored data: no new table, column, migration, file or layout, and the last 0.44 release must read everything this area writes.

Paths in this document use these prefixes (line numbers are from the reference tree):

| Prefix | Path                                                 |
| ------ | ---------------------------------------------------- |
| `H/`   | `packages/harness/src/models/`                       |
| `WS/`  | `packages/workbench-server/src/`                     |
| `CC/`  | `packages/conversation-core/src/`                    |
| `PI/`  | `node_modules/@earendil-works/pi-ai/dist/` (1.11.0)  |
| `MCP/` | `node_modules/@earendil-works/pi-mcp/dist/` (1.11.0) |

## 1. Scope

In:

- All of `H/`, including `image/` (the per-model image policy, cache and placeholder; not the codec).
- `harness/src/compaction/overflow.ts` (the classification only).
- `WS/domains/{auth,accounts,providers,usage}`.
- `WS/core-host/{model.adapter,text-models,vision-models}.ts`.
- `conversation-core/src/storage/account.repository.ts`: `nerve-pi` becomes the only writer of the `account` table.
- `home/cache/pi-ai-models.json` and `home/cache/usage/*`.
- `remove_oauth_sign_ins(home)` for the storage copy tool (section 4.8).
- Every other use of pi-ai: see the list below.

Other uses of pi-ai and where they go:

| Use                                                                                                                                                                           | New home                                                                    |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Message, usage and content types in `harness` and `conversation-core`                                                                                                         | `nerve-contracts` (area 01)                                                 |
| `streamSimple` in model turns, compaction, titles (`CC/runtime/model-turn.ts`, `harness/src/compaction/compaction.ts:388`, `WS/domains/conversation-titles/title.service.ts`) | Area 05 calls this area's `stream`                                          |
| `normalizeContext` and transcript state                                                                                                                                       | Inside the sidecar                                                          |
| Cache-warming policy (`H/cache-warming.ts`)                                                                                                                                   | Sidecar; timers stay in area 05                                             |
| Session cleanup on conversation delete (`CC/conversations/conversation.service.ts:312`)                                                                                       | Area 05 calls this area                                                     |
| `builtinModels` in `WS/app/runtime/server-runtime.ts:180`                                                                                                                     | Sidecar                                                                     |
| pi-mcp in `WS/domains/mcp/`                                                                                                                                                   | **Area 08, in Rust.** The sidecar does not host MCP. See "MCP" in section 3 |

Neighbours own: `SecretStore` and the master key (03); writing `config/providers.json` (04); titles and their settings test, the cache warmer, retry loop and compaction (05); `UrlGuard` in `nerve-net` (07); the QuickJS runtime for extension credential code and `test` hooks, and image generation (08); the image codec `nerve-media::image`, the HTTP client builder `nerve-net::client` and the project icon resize (`H/image/resize.ts`) (09); dictation, speech and the background job scheduler (10). Image preparation for models is this area: `nerve-pi` decides, `nerve-media` encodes, area 05 calls it.

## 2. How it works today

The daemon loads pi-ai in process. There are **two** model registries:

- The **auth registry** (`server-runtime.ts`): `builtinModels` with Nerve's encrypted credential store and the model cache file. It answers "which credentials for this model" and runs sign-in.
- The **stream registry** (`H/model-registry.ts:25`): `builtinModels` with an empty in-memory credential store. It sends requests. Provider objects of the auth registry are copied into it, so dynamic catalogs are shared. Custom providers and faux providers exist only here.

A model turn resolves a model and credentials once, then passes `apiKey` and `headers` explicitly to the stream (`CC/runtime/model-turn.ts:90`, `:162`). Accounts are a separate system for extension and integration credentials: rows in the `account` table with one encrypted blob each. See [extension platform](../../../architecture/extension-platform.md), [storage](../../../architecture/storage.md) and [background jobs](../../../architecture/background-jobs.md).

## 3. Behaviour to keep

Outcome is **keep** unless the row says otherwise. F numbers are the old faults in the [README](../README.md#the-old-faults-fixed-first), fixed in TypeScript first. Each row gets a named test.

### Model registry and resolution

| Behaviour                                                                                                                                                                                                                                                   | Why                                                                                              | Evidence                                                                                           | Outcome                                       |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| Two registries; the stream path never reads stored credentials. Without an explicit key it uses only the environment and ambient files                                                                                                                      | A stream must not refresh or swap credentials behind the resolved request                        | `H/model-registry.ts:25`, `WS/app/runtime/server-runtime.ts:180`                                   | keep (two registries in the sidecar)          |
| If an `apiKey` is given and the provider has no API-key auth (`openai-codex`), call `provider.streamSimple` directly, skipping `applyAuth`                                                                                                                  | pi would ignore the key. This also skips `applyAuth` header additions; keep that too             | `H/model-streaming.ts:68`, `PI/models.js:447`                                                      | keep                                          |
| A custom or manual model is built from its entry; missing `api`/`baseUrl` come from the built-in model of the same id, else the provider's first model; without both it is not a custom model                                                               | Manual models under built-in providers inherit settings                                          | `H/resolution.ts:27`, `:37`                                                                        | keep                                          |
| `??` semantics on the saved fields. Contract defaults are applied first (cost zeros, `contextWindow` 0, `maxTokens` 0, `input` `["text"]`, levels `["off"]`), so the template's cost or window never replaces a default                                     | Parsed entries always carry these fields                                                         | `H/resolution.ts:37`, `contracts/src/domains/providers/providers.ts`                               | keep                                          |
| `supportedThinkingLevels` rewrites `thinkingLevelMap`: unsupported levels become `null`; supported `null` levels, and unmapped `xhigh`/`max`, map to their own name                                                                                         | pi treats `xhigh`/`max` as unsupported unless mapped                                             | `H/resolution.ts:48`, `PI/models.js` `getSupportedThinkingLevels`                                  | keep                                          |
| Lookup order: custom entry, scripted, dev bench, built-in, else the faux model. The model port then rejects a mismatch with `Model unavailable: <provider>/<id>`                                                                                            | Callers that only need metadata get a safe default                                               | `H/resolution.ts:142`, `WS/core-host/model.adapter.ts:67`                                          | keep                                          |
| Model list order: faux, dev bench (flag `faux`), built-in in provider order, custom. Duplicates keep the first position and the last value                                                                                                                  | Picker order                                                                                     | `H/resolution.ts:205-225`                                                                          | keep                                          |
| Clamp: requested level, else the next higher supported, else the next lower                                                                                                                                                                                 | Same levels on every surface                                                                     | `PI/models.js` `clampThinkingLevel`                                                                | keep                                          |
| A captured configuration resolves header credentials strictly (`Model header credential unavailable`); the catalog path skips a missing one                                                                                                                 | Auxiliary calls must not switch endpoint or headers after capture                                | `WS/core-host/model.adapter.ts:21-40`, `provider-catalog.store.ts:114`                             | keep                                          |
| An auth `baseUrl` replaces the model's `baseUrl` for that request only                                                                                                                                                                                      | GitHub Copilot returns a per-account endpoint                                                    | commit `c2e0261dc`, `model.adapter.test.ts`                                                        | keep                                          |
| `headers` of an explicit request are model headers merged with auth headers; `null` headers are dropped                                                                                                                                                     | pi uses `null` to delete                                                                         | `WS/domains/auth/auth-manager.ts:75`                                                               | keep                                          |
| Unregistered (custom) provider: request auth is just the stored API key. With no key the stream fails `Provider is not configured: <id>`                                                                                                                    | Custom providers exist only in the stream registry, with `envApiKeyAuth` and no variables        | `auth-manager.ts:198`, `H/model-registry.ts:110`                                                   | keep (keyless local servers need a dummy key) |
| `nerve-faux/faux-fast` needs no credentials and echoes the first 240 characters of the last user text                                                                                                                                                       | Development and tests                                                                            | `H/resolution.ts:110`, `H/model-registry.ts:63`                                                    | keep                                          |
| Each resolve queues one faux response; an unqueued call errors                                                                                                                                                                                              | Artifact of pi's faux provider                                                                   | `H/resolution.ts:110`                                                                              | not needed: answer every call                 |
| Dev bench model only when `NERVE_DEV_SCRIPTED_PROVIDER=1` and `NERVE_DESKTOP_DEV_SLOT` is digits. It picks its turn from the transcript and a `qa-sandbox-(bench\|burst\|ask)-*` name, waits before the first token, streams at a fixed rate and token size | Repeatable UI benchmarks; packaged builds clear the variables                                    | `WS/infrastructure/configuration/dev-scripted-provider.ts:11`, `H/dev-bench-provider.ts:35`, `:95` | keep (port as is)                             |
| Scripted provider: `RETRYABLE:` / `NON_RETRYABLE:` errors, `waitForAbort`, 10 000 tokens/s                                                                                                                                                                  | Core tests                                                                                       | `H/scripted-provider.ts`                                                                           | keep in the sidecar, test builds only         |
| pi's OAuth flows and Bedrock must be registered statically when the code is bundled                                                                                                                                                                         | Bundlers cannot follow pi's variable imports; every OAuth sign-in failed in the released package | commit `31f8cfa2f`, `H/pi-ai-bundle-support.ts:11`                                                 | keep                                          |

### Requests and streaming

| Behaviour                                                                                                                                                 | Why                                                         | Evidence                                                                                            | Outcome                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Session id is the conversation id. OpenCode providers, or any `opencode.ai` host, get a fresh UUIDv7 when none is given                                   | OpenCode requires a routing session header                  | `H/model-streaming.ts:18`                                                                           | keep                                                      |
| `openai-codex-responses` payloads get `reasoning.summary = "detailed"` when `reasoning` is present                                                        | Show reasoning summaries                                    | `H/model-streaming.ts:32`                                                                           | keep (inside the sidecar)                                 |
| No host uses `onResponse` or its own `onPayload`                                                                                                          |                                                             | search of `packages/*/src`                                                                          | keep: no callbacks cross the wire                         |
| Model turns pass `apiKey`, `headers`, `signal`, `reasoning`, `sessionId` but **not** `env`. Text, vision and compaction pass `env`                        | reason unknown; Nerve stores no `env`, so it rarely differs | `model-turn.ts:159-162`, `text-models.ts`, `compaction.ts`                                          | keep                                                      |
| `reasoning` is omitted when the level is `off` or the model does not reason                                                                               | pi treats absence as off                                    | `model-turn.ts`, `text-models.ts`, `H/image/explanation.ts`                                         | keep                                                      |
| Auxiliary requests set `disableContinuation: true` (titles, compaction, warming)                                                                          | They must not replace the conversation's provider thread    | `title.service.ts:105`, `PI/cache-warming.js:48`                                                    | keep                                                      |
| Setup failures (no auth, bad module) arrive as an `error` event with `errorMessage`, not as a thrown error; `stopReason` is `aborted` if the signal fired | One failure path for callers                                | `PI/api/lazy.js:45`                                                                                 | keep                                                      |
| Live tool-call deltas carry the call's `providerCallId` and name, read from the partial message; a delta for a non-tool block is skipped                  | Clients label the draft                                     | `model-turn.ts:190`                                                                                 | keep, without sending partials                            |
| Cancel returns at once; the caller does not wait for pi to wind down, and later events are ignored                                                        | Stop must be immediate even if a provider hangs             | `model-turn.ts:209`                                                                                 | keep                                                      |
| Manual retry aborts the request and starts it again with the **same** prepared context and credentials, after an `assistant_reset`                        | Retry must not redeliver input                              | `model-turn.ts:150`, `:231`                                                                         | keep (cancel is processed before the next start)          |
| Provider session state lives in process memory: Anthropic message threads, rejected strict tools, Codex cached WebSocket (5 min) and SSE fallback flag    | Incremental requests and prompt caching                     | `PI/api/anthropic-messages.js:185`, `strict-tool-rejections.js:30`, `openai-codex-responses.js:650` | keep in the sidecar; lost on restart costs one cache miss |
| Deleting a conversation cleans that state for it and all descendants; errors are swallowed                                                                | Bound memory                                                | `H/model-streaming.ts:82`, `conversation.service.ts:312`                                            | keep                                                      |
| Thread continuation compares the request prefix, so message and tool-argument **key order** must survive storage and transport                            | A changed prefix starts a new thread and loses the cache    | `PI/api/anthropic-messages.js` `hashThreadPrefix`                                                   | keep (`preserve_order`, opaque blocks)                    |
| Unknown fields of messages and blocks (`thinkingSignature`, `textSignature`, diagnostics, `providerThinkingLevel`) are persisted and sent back unchanged  | Providers require them for replay                           | `CC/context/`, `PI/types.d.ts`                                                                      | keep                                                      |
| JavaScript strings can hold lone surrogates, and deltas can split a surrogate pair (faux slices by UTF-16 units)                                          | `serde_json` rejects lone surrogates                        | `PI/providers/faux.js:170`                                                                          | keep output valid: sidecar rule in section 4.3            |
| Tool declarations reach pi as plain JSON (`structuredClone` already strips TypeBox symbols)                                                               | So JSON transport is exact                                  | `model-turn.ts` `prepareRequest`                                                                    | keep                                                      |
| Titles require a resolved `apiKey` (ambient-only auth fails `auth`), `maxTokens` > 0, headers `{...model.headers, ...auth.headers}`                       |                                                             | `title.service.ts:78`                                                                               | keep (area 05)                                            |

### Errors and retries

| Behaviour                                                                                                                                                                     | Why                                                                                  | Evidence                                                              | Outcome                |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------- | ---------------------- |
| Permanent first: `NON_RETRYABLE`, usage limit, context length/window, too many tokens, unless the text says `throttling`                                                      | Overflow goes to compaction; Bedrock throttling reuses overflow words                | `H/provider-errors.ts:10`, `:17`                                      | keep                   |
| Then pi's `isRetryableAssistantError`, or `RETRYABLE`, or "error occurred while processing your request"                                                                      | OpenAI generic failure                                                               | `H/provider-errors.ts:20`, commit `0b46b755a`                         | keep                   |
| The runner classifies the text of **any** thrown error, not only provider errors                                                                                              | One retry loop                                                                       | `CC/runtime/conversation-runner.ts:393`                               | keep                   |
| Overflow: pi's `isContextOverflow`, except errors matching `throttling\|service unavailable`. Called **without** a context window, so silent and length-stop cases never fire | pi only recognizes formatted Bedrock throttling                                      | `harness/src/compaction/overflow.ts:10`, `conversation-runner.ts:366` | keep                   |
| Nerve sets no `maxRetries` or `timeoutMs`; pi's defaults apply (Codex retries itself, Anthropic and OpenAI do not). Server delays over 60 s fail at once                      | Retries are Nerve's: `maxRetries` 3, base 2000 ms, doubling, per attempt re-resolved | `conversation-runner.ts:286`, `:395`, `PI/utils/provider-retry.js`    | keep (loop is area 05) |

### Cache warming

| Behaviour                                                                                                                                                                       | Why                                                        | Evidence                                    | Outcome         |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- | ------------------------------------------- | --------------- |
| pi owns the policy: TTL from `model.promptCache` and `PI_CACHE_RETENTION`, delay `min(90%, ttl−10 s)`, savings threshold $0.05, idle probability 0.15, max age 60 min (30 idle) | Shared policy with pi                                      | `PI/cache-warming.js:6`, commit `b6d109b0b` | keep in sidecar |
| Not replayable: reasoning on `anthropic-messages` without `forceAdaptiveThinking`                                                                                               | `max_tokens` changes the thinking budget and the cache key | `PI/cache-warming.js:39`                    | keep            |
| Refresh options: the request's own, `maxTokens` 1, `maxRetries` 0, `disableContinuation`; fresh `apiKey`/`headers`                                                              | Cheapest exact replay                                      | `PI/cache-warming.js:48`, `cache-warmer.ts` | keep            |
| Warmer timers, two concurrent refreshes, cancel before a real request, expiry and model-change drops                                                                            |                                                            | `cache-warmer.ts:102`, `:138`, `:211`       | area 05         |

### Images

| Behaviour                                                                                                                                                                                                                                                                             | Why                                       | Evidence                                           | Outcome            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- | -------------------------------------------------- | ------------------ |
| Images are fitted per request only; stored originals never change                                                                                                                                                                                                                     | The model may change later                | `model-turn.ts:134`, commit `8d263040b`            | keep               |
| Only `user` array content and `toolResult` blocks; no images means the same list is returned                                                                                                                                                                                          |                                           | `H/image/normalization.ts:29`                      | keep               |
| Family: `anthropic*` API or id containing `claude` first; then Bedrock, OpenAI (3 APIs), Google (2), default                                                                                                                                                                          | Claude behind proxies has Claude limits   | `H/image/policy.ts:44`                             | keep               |
| Limits (max side / base64 bytes / accepted): anthropic 8000 (2000 when over 20 images) / 5 000 000 / png jpeg gif webp; bedrock 8000 / 5 000 000 / all; openai 2048 / 10 000 000 / no gif; google 4096 / 5 000 000 / no gif; default 2048 / 4 000 000 / no gif. Output is png or jpeg | Provider limits                           | `H/image/policy.ts:16`, `:68`                      | keep               |
| An image that cannot be prepared becomes `[Image omitted: could not be prepared for this model (WxH <mime≤100>): <reason≤200>]`; size read from PNG, JPEG or WebP headers (not GIF)                                                                                                   | One bad image would fail every later turn | `H/image/normalization.ts:81`, `:148`, `8d263040b` | keep byte for byte |
| Unchanged bytes with a wrong declared type are relabelled; `image/jpg` equals `image/jpeg`                                                                                                                                                                                            | Providers reject a mismatch               | `H/image/normalization.ts:125`, `:154`             | keep               |
| LRU of 64 results and 96 Mi characters, key `sha256(base64):policy`; failures cached too                                                                                                                                                                                              | History is re-sent each turn              | `H/image/normalization.ts:88`                      | keep               |

### Model hosts for extensions

| Behaviour                                                                                                                                                                 | Why             | Evidence                                 | Outcome            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------- | ---------------------------------------- | ------------------ |
| `ready` swallows resolve errors; configuration is cloned per call                                                                                                         | Capture         | `text-models.ts`, `vision-models.ts`     | keep               |
| Text: `DENIED` "No usable text model is selected." with the fix text; `SERVER_ERROR` with the provider message or "The model call failed."; "The model returned no text." | Model-read text | `text-models.ts:74`, `:127`              | keep byte for byte |
| Vision: `DENIED` without image input; `BAD_REQUEST` for bytes that are not JPEG, PNG, GIF or WebP by content; invalid level means `off`                                   |                 | `vision-models.ts:59-71`                 | keep byte for byte |
| Image explanation prompt, `Focus on this request:` suffix, text blocks joined with `\n` and trimmed, error texts; delta callback errors ignored                           |                 | `H/image/explanation.ts:6`, `:30`, `:88` | keep byte for byte |

### Provider credentials and catalog

| Behaviour                                                                                                                                                                                                                                               | Why                                                          | Evidence                                                                                                  | Outcome                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Secrets `provider:<id>:apiKey` (plain key) and `provider:<id>:oauth` (JSON, extra fields kept). OAuth wins; writing one deletes the other; invalid OAuth shape falls back to the key; an empty key is refused                                           | Release 0.44 reads the same names                            | `pi-ai-credential-store.ts:19`, `:40`, `:112`                                                             | keep                                               |
| All provider credential changes are serialized; refresh reads and writes inside one `modify`                                                                                                                                                            | Refresh tokens rotate                                        | `pi-ai-credential-store.ts:72`, `:121`                                                                    | keep (per-provider lease)                          |
| A stored credential owns the provider: no environment fallback after a failed refresh                                                                                                                                                                   |                                                              | `PI/auth/resolve.js:6`                                                                                    | keep (pi)                                          |
| OAuth refreshes when under 5 minutes remain; a started refresh ignores cancel and is bounded at 15 s                                                                                                                                                    | A rotated token must be saved                                | `PI/auth/resolve.js:46-53`                                                                                | keep; never kill the sidecar while a lease is held |
| An explicit `apiKey` never refreshes                                                                                                                                                                                                                    |                                                              | `PI/auth/resolve.js:17`                                                                                   | keep                                               |
| `installation:deviceId`: a UUID created once and passed to OAuth login                                                                                                                                                                                  | OpenAI agent host id; a new one per login broke sign-in      | commit `96ababb7b`, `auth-manager.ts:160`                                                                 | keep                                               |
| After login, every dynamic catalog is force-refreshed before login reports success                                                                                                                                                                      | New account, new models                                      | `auth-manager.ts:142`                                                                                     | keep                                               |
| Startup restores cached dynamic catalogs without network                                                                                                                                                                                                | Offline start                                                | `runtime-lifecycle.ts:31`, `PI/models.js:205`                                                             | keep                                               |
| `cache/pi-ai-models.json`: `{provider: {models, checkedAt}}`, atomic, mode 0600; a damaged file reads as empty                                                                                                                                          | Cache only                                                   | `pi-ai-models-store.ts:26`, `:40`                                                                         | keep                                               |
| Provider list: union of registry, custom ids and stored credentials, code-unit order; hides providers with neither key nor OAuth support; `configured` = stored or environment check; checking never refreshes                                          |                                                              | `auth-manager.ts:213-259`                                                                                 | keep                                               |
| Warning texts for `openai` (always) and `anthropic` with OAuth                                                                                                                                                                                          | Unsupported features, extra billing                          | `auth-manager.ts:45-48`, commit `4848c0191`                                                               | keep byte for byte                                 |
| `envVar` is a hand-written table; it names the variable that pi reads (Google: `GEMINI_API_KEY`)                                                                                                                                                        | Settings must name a variable that works                     | `auth-manager.ts:51`, `PI/providers/google.js`, `test/domains/auth/provider-env-var.test.ts`              | keep (F3)                                          |
| Deleting a custom provider also deletes its two secrets and its models                                                                                                                                                                                  |                                                              | `platform-method-handlers.ts:148`                                                                         | keep, but through the serialized path              |
| Catalog reads expose literal headers only; `{credential}` header references are hidden                                                                                                                                                                  | Secrets stay server side                                     | `provider-catalog.store.ts:190-208`                                                                       | keep                                               |
| A catalog save writes the literal headers it was given and keeps the stored `{credential}` references of the same provider or model. A literal header of the same name (any letter case) replaces a reference. Deleting an entry removes its references | Reads hide the references, so a client cannot send them back | `provider-catalog.store.ts` `storedHeaders`, `test/infrastructure/persistence/settings-mutations.test.ts` | keep (F2)                                          |
| Catalog writes are serialized with settings writes and keep `providers.authentication` (no reader found)                                                                                                                                                |                                                              | `provider-catalog.store.ts:37`                                                                            | keep                                               |
| Changes publish `providers.catalog_changed` then `auth.providers_changed`                                                                                                                                                                               | Core retries blocked turns; voice reconciles                 | `WS/infrastructure/configuration/settings-notifications.ts`, `create-conversation-core.ts:727`            | keep order                                         |

### Credential envelope from clients

| Behaviour                                                                                                                              | Why                                                        | Evidence                          | Outcome       |
| -------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- | --------------------------------- | ------------- |
| Per-process RSA-2048 key with id `credkey_…`; public key as base64 SPKI DER; `RSA-OAEP-256+A256GCM`                                    | Keys stay out of plaintext requests and logs, even on HTTP | `credential-key.service.ts:33`    | keep          |
| Wrong id: 400 `CREDENTIAL_KEY_STALE`; any other failure, or empty plaintext: 400 `CREDENTIAL_DECRYPT_FAILED`; tag is the last 16 bytes | Client refetches after a restart                           | `credential-key.service.ts:53-99` | keep messages |
| `accounts.save` decrypts every secret before writing anything                                                                          | A stale key must not leave half a save                     | `platform-method-handlers.ts:75`  | keep          |
| `PUT /provider-keys` accepts a plain or encrypted key                                                                                  |                                                            | `auth-routes.ts`                  | keep          |

### Sign-in flows

| Behaviour                                                                                                                                                                                                                                                                                     | Why                                                                           | Evidence                                                     | Outcome                                                 |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------- |
| One active flow per provider or account (409 `OAUTH_FLOW_ACTIVE`); ended flows are kept 15 min, pruned on access; unknown flow 404 `OAUTH_FLOW_NOT_FOUND`                                                                                                                                     | Clients poll                                                                  | `sign-in-service.ts:82`, `:226`                              | keep                                                    |
| Flow starts in `starting`; every change publishes `auth.oauth_flow_updated`; events apply in order before the next prompt                                                                                                                                                                     | UI must not regress                                                           | `sign-in-service.ts:447-458`                                 | keep                                                    |
| Account flows end after 10 min ("Sign-in timed out."); provider flows have no timeout                                                                                                                                                                                                         | Account device flows would hang                                               | `sign-in-service.ts:81`, `:266`                              | keep                                                    |
| `manual_code` during a browser step becomes a `manualEntry` on the same screen (`authorization_input`) and replaces the relay entry                                                                                                                                                           | Paste for remote hosts                                                        | `sign-in-service.ts:485`                                     | keep                                                    |
| A prompt has its own cancel signal (the callback won); it rejects "Login prompt cancelled"                                                                                                                                                                                                    | pi races paste against the callback                                           | `sign-in-service.ts:623`, `PI/auth/oauth/callback-server.js` | keep                                                    |
| For an authorization URL with one loopback `redirect_uri` (with port) and one `state`, offer "paste final redirect URL"; another flow on the same origin and path fails `OAUTH_CALLBACK_FLOW_ACTIVE`                                                                                          | Browser and daemon on different machines                                      | `sign-in-service.ts:549`, `oauth-loopback-relay.ts:70`       | keep                                                    |
| Relay validation: ≤8192 characters, same scheme, host, port, path and original query, same `state`, exactly one of `code`/`error`; `localhost` is sent to `127.0.0.1`; one GET, no redirects, 5 s; status ≥400 or failure is 502 `OAUTH_CALLBACK_UNREACHABLE` (retryable)                     | Must not become an SSRF tool; libraries bind IPv4                             | `oauth-loopback-relay.ts:1`, `:127`, `:153`                  | keep; no proxy for this request                         |
| Response errors: `OAUTH_PROMPT_MISMATCH` 409, `OAUTH_OPTION_INVALID`, `OAUTH_RESPONSE_REQUIRED`, `OAUTH_REDIRECT_INVALID` 400. A response to an ended flow returns its info                                                                                                                   |                                                                               | `sign-in-service.ts:337`                                     | keep                                                    |
| Cancel rejects the pending prompt and ends as `cancelled`, not `failed`                                                                                                                                                                                                                       |                                                                               | `sign-in-service.ts:379`                                     | keep                                                    |
| Failure: "The login attempt ended before credentials were saved." with detail plus a TLS or proxy hint chosen by substring. `auth.oauth_login_failed` only for providers                                                                                                                      | Corporate networks                                                            | `sign-in-service.ts:93`, `:628-643`, commit `69effe602`      | keep texts and patterns; pi errors still come from Node |
| Success publishes `auth.oauth_login_succeeded`, `auth.providers_changed`, `providers.catalog_changed`                                                                                                                                                                                         |                                                                               | `sign-in-service.ts:184`                                     | keep order                                              |
| pi callback ports are fixed (OpenAI 1455, Anthropic 53692, Radius 1456) and `PI_OAUTH_CALLBACK_HOST` overrides the bind host. A busy port gives pi's message                                                                                                                                  |                                                                               | `PI/auth/oauth/openai-chatgpt.js:20`, `:202`                 | keep (pi)                                               |
| Account loopback: `127.0.0.1`, port 0, default path `/callback`, path must pass `loopbackRedirectPathSchema`; random 16-byte state. Wrong path or method 404; wrong state 400 and keep waiting; `error` or `code` ends it; idle connections are dropped; the flow closes it. Page texts fixed | A rewritten path would hang; a spare socket must not capture a later callback | `loopback-listener.ts:38`, `:64`, `:83`, commit `81ce39ecf`  | keep byte for byte                                      |
| Desktop release smoke starts and cancels every provider's OAuth flow                                                                                                                                                                                                                          | Catches missing lazy modules                                                  | `scripts/release/bundle-smoke.ts:213`                        | keep as a sidecar packaging test                        |

### Account vault

| Behaviour                                                                                                                                                                                                                                           | Why                                                       | Evidence                                                            | Outcome            |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------- | ------------------ |
| Blob `0x01 ∥ iv(12) ∥ tag(16) ∥ ciphertext`, AES-256-GCM, AAD = account id, JSON `{v:1, secrets, state?, identity?, error?, grantedScopes?, codeHash?}`                                                                                             | A blob cannot move to another row; 0.44 reads it          | `credential-blob.ts:37-59`, `storage.md`                            | keep               |
| `ORDER BY kind, name, id`; ids are random UUIDv4                                                                                                                                                                                                    |                                                           | `account.repository.ts`                                             | keep               |
| One operation per account at a time, in call order. An interactive sign-in takes the lock only to store                                                                                                                                             | Requests keep using the old token while the user signs in | `credential-vault.ts:142`, `:291`                                   | keep               |
| A sign-in that ends without credentials leaves a working account alone; `signIn` of the flow then fails with the provider's message or "Sign-in did not complete."                                                                                  |                                                           | `credential-vault.ts:291`, `accounts.service.ts:484`                | keep               |
| State derivation: unavailable (no definition), needs_sign_in, failed with blob error, unreadable blob, code hash changed, expired without refresh, missing scopes. Availability never refreshes; the blob is opened only when the row cannot answer | Cheap lists                                               | `credential-vault.ts:212`                                           | keep, exact texts  |
| `apply` refreshes when under 60 s remain; a 401 retry reuses a refresh newer than the request start                                                                                                                                                 | One refresh for many requests                             | `credential-vault.ts:496`, `:557`                                   | keep               |
| Refresh writes row state in one statement before the token is used. Transient failure changes nothing (`unreachable`). Missing scopes after refresh: `needs_sign_in`. Non-ready drops `state`, keeps secrets                                        |                                                           | `credential-vault.ts:403`                                           | keep               |
| Sweep every 5 min, timeout 2 min: ready, expiring within 10 min, used within 30 days, one by one; does not touch `last_used_at`; stops on abort                                                                                                     | Unused accounts age out                                   | `credential-vault.ts:39-41`, `:584`, `credential-refresh-job.ts:26` | keep               |
| Sweep notices "<name> needs sign-in" / "stopped working", cleared when ready or deleted; summary string                                                                                                                                             |                                                           | `credential-refresh-job.ts:35`, `:59`                               | keep byte for byte |
| `last_used_at` written at most once a minute                                                                                                                                                                                                        | Write load                                                | `credential-vault.ts:35`                                            | keep               |
| Saving secrets on an interactive provider stores them without changing status; others re-run `signIn`                                                                                                                                               |                                                           | `credential-vault.ts:260`                                           | keep               |
| Duplicate reseals under the new id, name `"<name> (copy)"` cut to 128 UTF-16 units; returns `expiresAt: null`                                                                                                                                       |                                                           | `accounts.service.ts:441-457`                                       | keep               |
| Delete revokes best effort, then removes; returns false for unknown                                                                                                                                                                                 |                                                           | `accounts.service.ts:522`, `credential-vault.ts:387`                | keep               |
| Errors `ACCOUNT_NOT_FOUND`, `ACCOUNT_KIND_NOT_FOUND`, `ACCOUNT_LEVEL_NOT_ALLOWED`, `ACCOUNT_INVALID`, `ACCOUNT_SIGN_IN_UNSUPPORTED`, `PROJECT_NOT_FOUND` with their texts                                                                           |                                                           | `accounts.service.ts:147-159`, `:410`                               | keep byte for byte |
| Project-defined kinds have accounts of that project only; a project sees user accounts and its own; a user-scope setting sees user accounts only                                                                                                    | Trust boundary                                            | `account-levels.ts:24-49`                                           | keep               |
| Required scopes are the union over enabled extensions per level, re-read at most once a second, shared in flight                                                                                                                                    | New extension, new scopes                                 | `platform-uses.ts:54`                                               | keep               |
| Static provider: all declared secrets needed; bearer, header, basic, query; refuses CR, LF, NUL in header secrets; never refreshes                                                                                                                  |                                                           | `credential-provider.ts:135-138`                                    | keep               |

### OAuth2 and extension credential providers

| Behaviour                                                                                                                                                                                  | Why                                 | Evidence                                          | Outcome                                                  |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------- | ------------------------------------------------- | -------------------------------------------------------- |
| Every request: SSRF guard, no redirects, 30 s, body cut at 1 000 000 characters; network error is transient ("The sign-in service at <host> could not be reached.")                        |                                     | `oauth2-provider.ts:39`, `:165-187`               | keep                                                     |
| Token endpoint: 5xx or 429 transient; non-JSON is an error with 120 characters of body; `invalid_grant` needs sign-in; `invalid_client`/`unauthorized_client` failed; other `error` failed | Do not sign users out on outages    | `oauth2-provider.ts:131`, `:270`                  | keep texts                                               |
| Missing `scope` grants the requested scopes (on refresh: the previous ones); missing `refresh_token` keeps the old one                                                                     | RFC 6749 §5.1                       | `oauth2-provider.ts:282-296`                      | keep                                                     |
| Discovery cached per issuer; a failure is not cached. Explicit URLs win; `{field}` templates                                                                                               |                                     | `oauth2-provider.ts:197`                          | keep. A shared fetch must not be cancelled by one caller |
| PKCE S256 with loopback; `authorizationParams` are set first, so standard parameters override them                                                                                         |                                     | `oauth2-provider.ts:349`                          | keep                                                     |
| Device flow: default 5 s interval, `slow_down` adds 5 s, default wait 15 min; texts for expired and declined; several flows ask the user                                                   | RFC 8628                            | `oauth2-provider.ts:395-492`                      | keep                                                     |
| Userinfo identity is optional: dotted paths, strings or numbers ≤200 without CR/LF                                                                                                         |                                     | `oauth2-provider.ts:311`                          | keep                                                     |
| Revoke uses the refresh token when there is one                                                                                                                                            |                                     | `oauth2-provider.ts:565`                          | keep                                                     |
| Extension code: fresh sandbox per operation; `http` only to filled `signInOrigins`, SSRF guard, no redirects, 30 s, 1 MiB; forbidden framing headers                                       | Consent boundary                    | `extension-credential-provider.ts:60`, `:164-227` | keep (sandbox is area 08)                                |
| `apply` output: ≤32 headers, ≤16 query, values ≤8192, no framing or `proxy-` headers or CR/LF/NUL                                                                                          | It may only add authentication      | `extension-credential-provider.ts:54-97`          | keep                                                     |
| A refresh error is transient; `needsSignIn: true` ends the sign-in; an invalid result is transient                                                                                         | Do not destroy tokens on a code bug | `extension-credential-provider.ts:440`            | keep                                                     |
| A credential records the code hash; other code needs sign-in; unknown code hashes as `unavailable`                                                                                         | Consent covers the code shown       | `extension-credential-provider.ts:391`            | keep                                                     |
| Saving without a user maps the "needs user" error to "Sign in from the Accounts page."                                                                                                     |                                     | `extension-credential-provider.ts:411`            | keep                                                     |
| UI texts and URLs from extensions are length-capped                                                                                                                                        |                                     | `extension-credential-provider.ts:264`            | keep                                                     |

### Account health

| Behaviour                                                                                                                                 | Why | Evidence                                                 | Outcome |
| ----------------------------------------------------------------------------------------------------------------------------------------- | --- | -------------------------------------------------------- | ------- |
| Memory only; only kinds with `test`; `ACCOUNT_NOT_TESTABLE`, `ACCOUNT_NOT_FOUND`, `ACCOUNT_NOT_READY` (three texts), `ACCOUNT_INCOMPLETE` |     | `integration-health.service.ts:74`, `account-testers.ts` | keep    |
| A check touches the account; message cut at 2000; result dropped when name or fields change, secrets change, or the account is not ready  |     | `integration-health.service.ts:95-129`                   | keep    |

### Subscription usage

| Behaviour                                                                                                                                                              | Why                                              | Evidence                                                              | Outcome                                       |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | --------------------------------------------------------------------- | --------------------------------------------- |
| Only providers with OAuth credentials: anthropic, openai-codex, github-copilot; snapshots are dropped otherwise                                                        |                                                  | `subscription-usage-service.ts:119-145`                               | keep                                          |
| Request-driven; at most one attempt per provider per 30 s; shared in flight; failures keep the last snapshot; publish only when plan or quotas change; stop waits      |                                                  | `subscription-usage-service.ts:12`, `:99`, `:179`                     | keep                                          |
| Getting the token refreshes it when near expiry                                                                                                                        | Via `getApiKey`                                  | `subscription-usage-service.ts:37`                                    | keep; no refresh when the switch is off (4.6) |
| Cache 30 s in memory and in `<name>-usage.json` (age by mtime); `<name>-usage.lock` `{blockedUntil}` as cross-process backoff (10 s default; unreadable: mtime + 10 s) | Restarts and two daemons must not hammer the API | `cached-usage-fetch.ts:12`, `:48`, `:136`, `:191-206`                 | keep files                                    |
| 5 s timeout; 429 honors `Retry-After` (seconds or date), else 30 s; other failures and unparsable bodies 30 s                                                          |                                                  | `cached-usage-fetch.ts:10`, `:33`                                     | keep                                          |
| Anthropic: header `anthropic-beta: oauth-2025-04-20`; `five_hour`, `seven_day`                                                                                         |                                                  | `anthropic-client.ts:83`                                              | keep                                          |
| Codex: windows classified by length (±5%) before position; snake and camel names; `reset_at` above 1e10 is milliseconds; `user-agent: nerve/0.0.0`                     | Provider swaps windows                           | `codex-client.ts:24`, `:98`, `:221`, commit `1b4e6476a`               | keep                                          |
| Codex account header is read from a flat claim `https://api.openai.com/auth.chatgpt_account_id`, unlike the nested claim used elsewhere                                | reason unknown                                   | `codex-client.ts:14`, `chatgpt-oauth.ts:10`                           | keep                                          |
| Copilot uses the stored GitHub token (`refresh`), VS Code-like headers, `api.<enterprise host>`, redirects are errors                                                  | The quota endpoint rejects the Copilot token     | `subscription-usage-service.ts:43`, `copilot-client.ts:19-36`, `:234` | keep                                          |
| Copilot parsing: unlimited chat hidden, completions ignored, legacy free shape, plan labels, percent clamped                                                           |                                                  | `copilot-client.ts:192`, commit `753f75b0d`                           | keep; port `copilot-client.test.ts`           |

### Process environment

| Behaviour                                                                                                                               | Why                    | Evidence                                    | Outcome                                           |
| --------------------------------------------------------------------------------------------------------------------------------------- | ---------------------- | ------------------------------------------- | ------------------------------------------------- |
| With a proxy variable set: `NODE_USE_ENV_PROXY=1`. Always `NODE_USE_SYSTEM_CA=1` unless set. `NO_PROXY` merged with loopback entries    | Corporate proxy and CA | `WS/main.ts:85`, commit `69effe602`         | keep: set them on the sidecar's spawn environment |
| pi reads provider variables (`ANTHROPIC_*`, `AWS_*`, `GOOGLE_*`, `AZURE_OPENAI_*`, `PI_CACHE_RETENTION`, `*_API_KEY`) and ambient files | Ambient auth           | `PI/utils/provider-env.js`, `PI/providers/` | keep: the sidecar inherits the whole environment  |
| SOCKS and PAC proxies are rejected by pi's WebSocket and Bedrock paths                                                                  |                        | `PI/utils/node-http-proxy.js:115`           | keep (pi)                                         |
| `crypto`, `fetch` and `AbortSignal.any` from Node                                                                                       |                        |                                             | not needed in Rust; use crates                    |

### MCP (for area 08, from pi-mcp)

Area 08 must port these with `WS/domains/mcp/`. Read `MCP/client.js` and `MCP/transports/` for the rest.

| Behaviour                                                                                                                                                                                     | Why                                 | Evidence                                                    | Outcome |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- | ----------------------------------------------------------- | ------- |
| stdio: own process group; on close: close stdin, `SIGTERM` after 500 ms, `SIGKILL` 2 s later; Windows `taskkill /T /F`; group is killed again after the leader exits; all killed on host exit | `npx`/`uvx` wrappers leave children | `MCP/transports/stdio.js`                                   | keep    |
| `cross-spawn` resolves `.cmd` shims on Windows; the daemon environment is inherited plus the entry's `env`                                                                                    |                                     | `MCP/transports/stdio.js`                                   | keep    |
| Falls back to the stateless protocol revision with `server/discover`; cancels on timeout; limits message and stderr size (64 KiB kept by pi, 2000 characters by Nerve)                        |                                     | `MCP/client.js`, `transports/lines.js`, `mcp-server-hub.ts` | keep    |
| Connect 60 s, request 120 s (or entry `timeout`), idle close 10 min; roots only for stdio; session-expired or closed drops the connection; `validateMcpServerConfig` messages reach the user  |                                     | `mcp-server-hub.ts:48-61`, `:534`, `mcp-config.ts:14`       | keep    |

## 4. Rust design

### 4.1 Crate layout

`nerve-pi` depends on `nerve-contracts`, `nerve-compat`, `nerve-storage`, `nerve-protocol` (`OperationRegistry` and `NoticeSink` only), `nerve-net` and `nerve-media` (the `image` module). It builds its HTTP clients, one of them without proxy, with `nerve-net::client`. Every other neighbour is reached through a trait that `nerve-pi` defines (section 5). Services are built with `new` (own dependencies), `bind` (traits of others) and `start` (first calls to others, including the sidecar spawn). Any lock that a database job can take is listed in `lib.rs` and never held while waiting for `Db`.

| Module                                                    | Holds                                                                                                       |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `sidecar/{mod,frame,protocol,supervisor}`                 | Process, framing, typed messages, restart                                                                   |
| `catalog`                                                 | Cached provider and model catalog, custom model building, clamp, listing; the methods behind `ModelCatalog` |
| `models`                                                  | `Models` handle: resolve, stream, classify, warming, cleanup                                                |
| `credentials/{store,lease,envelope,codex}`                | Secret names, per-provider leases, RSA envelope key; the methods behind `ProviderCredentials`               |
| `provider_catalog`                                        | Operations over `providers.json` (through 04)                                                               |
| `signin/{flows,interaction,relay,loopback}`               | All sign-in flows                                                                                           |
| `accounts/{service,vault,blob,repository,levels,uses}`    | Accounts                                                                                                    |
| `accounts/provider/{static,oauth2,extension}`             | `CredentialProvider` implementations                                                                        |
| `health`, `usage/{service,cache,anthropic,codex,copilot}` |                                                                                                             |
| `images`, `hosts/{text,vision}`                           | Policy and cache; the methods behind `ExtensionModels`                                                      |
| `ports`                                                   | The traits `nerve-pi` calls                                                                                 |
| `home_copy`                                               | `remove_oauth_sign_ins`, `copy_credentials`                                                                 |
| `effects`                                                 | The `AccountEffects` trait                                                                                  |

`js/pi-sidecar` is TypeScript in ES modules: `main`, `frames`, `rpc`, `server` (handlers), `registries`, `stream`, `transcribe`, `bridge` (credential and catalog stores), `providers/{faux,devBench,devBenchTurn,scripted,testOAuth}`. `dev-bench-script.ts`, `provider-errors.ts`, `overflow.ts`, `uuid.ts` and `pi-ai-bundle-support.ts` are unchanged copies from `harness`. It pins the same exact pi-ai version as the reference, needs Node ≥ 24, and `node build.mjs [outdir]` bundles it to `main.js` plus lazy chunks. `testProviders` also adds `nerve-test-oauth`, a sign-in against `NERVE_TEST_OAUTH_URL`, because pi's own flows have fixed endpoints.

### 4.2 Tasks, state, cancellation

- **Supervisor task** owns the child, the pending-request map and the restart state. A writer task drains two queues (cancels first, between frames). A reader task never awaits a consumer: each request has its own queue, and the reader merges adjacent deltas of one block when more than 64 events wait.
- **Generation:** `ModelCatalog::generation()` is an atomic counter in memory, because it is read inside a database job. It is raised in the same step that publishes a new catalog, and on a credential set, delete or sign-in. A token refresh does not raise it.
- **Lease table:** one `tokio::sync::Mutex` per provider id. A lease holds the owned guard until `cred.commit` or sidecar exit. Every credential write (API key, delete, custom-provider delete) takes the same mutex. Holding it across the sidecar's refresh is the reason this lock crosses an await.
- **Vault:** per-account async mutex map (tokio mutexes are fair, so call order holds). SQLite calls run on the storage thread.
- **Sign-in:** one task per flow owns its state and event queue; a `CancellationToken` per flow and per prompt.
- **Streams:** `ModelStream` holds a cancel guard; drop or token cancel sends `cancel`. The stream then ends locally at once.
- **Mutations from clients** (saves, deletes, sign-in responses, the relay) run on their own task and finish when the client disconnects.
- **Usage, health, catalog:** plain structs behind `Mutex` or `ArcSwap`; in-flight refreshes shared with a `shared()` future.

### 4.3 Wire protocol (version 1)

**Frame** on stdin and stdout: `u32be jsonLength`, `u32be attachmentLength`, JSON (UTF-8), attachment bytes. The schema is `js/pi-sidecar/protocol/schema.json`; it wins over the tables here. Large strings and binary values travel as attachments: the frame's last member `att` is a list of `{at, len, raw?}`, where `at` is the path of keys and indices from the frame root, the JSON holds `null` at that place (so key order survives), and `raw` marks bytes (absent: a UTF-8 string). Both sides detach the `data` string of every `image` block (the base64 text, not decoded bytes), so large contexts never pass through the JSON parser, and every binary value. Nothing in the JSON is a placeholder, so user data cannot be mistaken for one. Limit 512 MiB per frame; a larger or malformed frame is fatal.

**Envelope.** Both sides may send requests; each direction has its own `id` counter.

```ts
type Frame =
  | { k: "req"; id: number; m: string; p: object }
  | { k: "res"; id: number; ok: unknown }
  | { k: "res"; id: number; err: WireError }
  | { k: "ev"; id: number; e: object } // before the res of request `id`
  | { k: "cancel"; id: number }; // the res still follows; the sender may ignore it
type WireError = {
  code:
    | "bad_request"
    | "unsupported"
    | "auth"
    | "oauth"
    | "provider"
    | "stream"
    | "model_source"
    | "cancelled"
    | "internal";
  message: string;
};
```

`auth` to `model_source` are pi's `ModelsError` codes; `message` is passed through unchanged.

**Custom providers need no calls of their own.** `stream` carries the whole model. When its provider is not registered, the sidecar registers it in the stream registry as `ensureProviderForModel` does (`H/model-registry.ts:119`): `envApiKeyAuth` without variables, every API implementation, and the error `Unsupported pi-ai API for custom provider: <api>`. For a provider that is not in the catalog, `nerve-pi` answers `resolve` from the secret store and does not call `auth.resolve`.

**Server → sidecar**

| Method                   | Params                                                                                                | Result, events                                                                                                                                        |
| ------------------------ | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `hello`                  | `{protocol:1, version, devBench, testProviders, oauthRefresh}`                                        | `{protocol, version, piVersion, warming:{maxAgeMs, maxIdleAgeMs}}`. Restores cached catalogs first                                                    |
| `catalog.get`            | `{}`                                                                                                  | `{revision, providers:[{id,name,supportsApiKey,oauth?:{name,loginLabel?}}], models:[ModelSpec & {supportedThinkingLevels, faux?}]}` in registry order |
| `auth.check`             | `{}`                                                                                                  | `[{provider, type?}]` from `checkAuth`; never refreshes                                                                                               |
| `auth.resolve`           | `{model: ModelSpec}`                                                                                  | `RequestAuth \| null` (`getAuth(model)`; `null` headers removed)                                                                                      |
| `auth.apiKey`            | `{provider}`                                                                                          | `{apiKey?}`                                                                                                                                           |
| `auth.login`             | `{provider, deviceId}`                                                                                | ev `{notify: AuthEvent}`; res `{}` after credential commit and forced catalog refresh                                                                 |
| `stream`                 | `{model: ModelSpec, context:{systemPrompt?, messages, tools?}, options: StreamOptions, mode?:"warm"}` | ev `StreamEvent`; res `{message: AssistantMessage, classification:{retryable, contextOverflow}}`                                                      |
| `errors.classify`        | `{message}`                                                                                           | `{retryable}`                                                                                                                                         |
| `warming.plan`           | `{model, options}`                                                                                    | `{replayable, ttlMs?, delayMs?}`                                                                                                                      |
| `warming.evaluate`       | `{model, promptTokens, phase}`                                                                        | pi's decision object                                                                                                                                  |
| `session.cleanup`        | `{sessionIds}`                                                                                        | `{}`                                                                                                                                                  |
| `ping`                   | `{}`                                                                                                  | `{}`                                                                                                                                                  |
| `shutdown`               | `{}`                                                                                                  | `{}`, then exit                                                                                                                                       |
| `chatgpt.transcribe`     | See section 4.7                                                                                       | `{status, statusText, body}`                                                                                                                          |
| `test.scripted.register` | `{provider, model, steps}`                                                                            | only with `testProviders`                                                                                                                             |

```ts
type RequestAuth = {
  apiKey?;
  baseUrl?;
  headers?: Record<string, string>;
  env?: Record<string, string>;
};
type StreamOptions = {
  apiKey?;
  headers?;
  env?;
  sessionId?;
  reasoning?;
  maxTokens?;
  disableContinuation?;
};
type StreamEvent =
  | { type: "start" }
  | { type: "text_delta" | "thinking_delta"; contentIndex; delta }
  | { type: "toolcall_start"; contentIndex; id; name }
  | { type: "toolcall_delta"; contentIndex; delta; id?; name? }; // id/name only when changed
```

`ModelSpec`, messages and tools are pi's own objects. Rust keeps them as ordered JSON and reads only the fields it needs. Absent fields stay absent. `mode:"warm"` makes the sidecar apply `getCacheWarmingRequestOptions`. No partial message is ever sent; `*_start` and `*_end` events for text and thinking are not sent because no caller reads them.

**Sidecar → server**

| Method                             | Params                                                         | Result                                                          |
| ---------------------------------- | -------------------------------------------------------------- | --------------------------------------------------------------- |
| `cred.read`                        | `{provider}`                                                   | `{credential: Credential \| null}`                              |
| `cred.list`                        | `{}`                                                           | `[{provider, type}]`                                            |
| `cred.lock`                        | `{provider}`                                                   | `{lease, credential \| null}`; waits for the lease; cancellable |
| `cred.commit`                      | `{lease, credential: Credential \| null}` (`null` = unchanged) | `{credential}` after a durable write                            |
| `cred.delete`                      | `{provider}`                                                   | `{}`                                                            |
| `models.read` / `write` / `delete` | `{provider, entry?}`                                           | cache entry or `{}`                                             |
| `prompt`                           | `{login: id, prompt: AuthPrompt}`                              | `{value}`; the sidecar cancels it when pi aborts the prompt     |

`cred.*` serves only the auth registry. The stream registry keeps its empty in-memory store.

**Rules**

- _Ordering:_ frames are processed in arrival order; handlers run concurrently. A `cancel` sent before a new `stream` takes effect before it.
- _Strings:_ the sidecar sends strings unchanged; `JSON.stringify` writes a lone surrogate as a `\udxxx` escape. Rust reads frames with the lenient reader of `nerve-compat`. The sidecar holds a trailing high surrogate of a delta until the next delta of that block, so a pair is never split across two events.
- _Backpressure:_ the sidecar awaits `drain` when stdout is full. The server reader never blocks.
- _Stdout:_ only frames. `main` captures `process.stdout.write` first and redirects `console.*` to stderr. The server logs stderr lines under component `pi-sidecar`.
- _Versioning:_ one package ships both, so `protocol` and `version` must match exactly; otherwise the runtime is unavailable.
- _Refresh switch:_ `hello.oauthRefresh` carries it (section 4.6).
- _Drift:_ `js/pi-sidecar/protocol/fixtures/frames.json` holds frames of every method (binary values written as `{"$base64":…}`), checked against the schema; `encoded.json` holds the exact bytes of some frames. Rust tests decode and re-encode both.
- _Startup:_ the sidecar sends `models.read` and `cred.read` while it handles `hello`, so the server answers requests before `hello` returns.

### 4.4 Errors, crashes, startup

| Case                                     | Result for the caller                                                                                                                                                                               |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Provider, network or setup failure       | Normal `stream` result with `stopReason:"error"` and classification                                                                                                                                 |
| Cancel                                   | Local end at once; the sidecar's `aborted` result is dropped                                                                                                                                        |
| `auth.*` failure                         | `ModelsError` message unchanged; not retryable unless `classify` says so                                                                                                                            |
| Sidecar exits during a request           | `ModelError::RuntimeExited`, message "The model runtime stopped unexpectedly.", **retryable**. Login flows fail; leases are released. Tool calls only run after a final message, so a retry is safe |
| Node missing or too old, handshake fails | `ModelError::Unavailable` with code `MODEL_RUNTIME_UNAVAILABLE` and a message that names `NERVE_NODE`; not retryable                                                                                |

- **Node:** `NERVE_NODE` (set by the launcher), else `node` on `PATH`. The sidecar is `pi-sidecar/main.js` in the server package, found beside the binary or under `NERVE_ASSETS_DIR`.
- **Start:** `start` spawns it after the HTTP server listens; health does not wait. Callers wait up to 30 s for `hello`. Measured here: importing pi and building the registry takes about 80 ms and 77 MB RSS; 43 providers, 1747 models, 1.0 MB of catalog JSON.
- **Restart:** at once, then after 1 s, 5 s, 30 s. Ping every 15 s; no answer for 30 s kills it, but never while a lease is held for less than 20 s. `uncaughtException` and `unhandledRejection` log and exit, as the daemon does today.
- **Shutdown:** `shutdown` (or stdin EOF): abort streams, finish running refreshes, call `cleanupSessionResources()` to close idle sockets, exit. The server serves leases until then, waits 20 s, then kills. The sidecar must not outlive the server.
- **Credential races:** only the sidecar refreshes pi credentials; only the vault refreshes account credentials. A crash after a provider rotated a token and before `cred.commit` loses it, as today; commit is therefore sent immediately and acknowledged after `fsync`.
- **Without Node:** conversations, files, git, accounts (static, oauth2, extension), API key storage, and usage, local voice and image generation with a still-valid token all work. Model calls, the model and provider catalog, provider sign-in, token refresh and ChatGPT dictation do not.

### 4.5 Choices and crates

- The catalog is fetched once and after `auth.login`; custom model building, level listing and clamp are Rust, so synchronous callers need no round trip. A test compares Rust and pi results over the whole catalog.
- Classification stays in the sidecar, because pi's pattern lists change with upgrades.
- Account OAuth2 is hand-written over `reqwest`. The behaviour table is the specification; a generic OAuth crate would not match it.

| Crate                                   | Version checked              | Use                                                                                                                                                                                                                                  |
| --------------------------------------- | ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `tokio`, `tokio-util`                   | 1.55, 0.7.20                 | Process, sync, cancellation. Framing is hand-written                                                                                                                                                                                 |
| `serde_json` (`preserve_order`)         | 1.0.157                      | Opaque pi objects                                                                                                                                                                                                                    |
| `aws-lc-rs`                             | 1.20.0                       | RSA-OAEP-SHA256 decrypt and SPKI export, AES-256-GCM, SHA-256, random. Audited and constant time; docs.rs lists the types; OAEP and SPKI interop with WebCrypto and with the `rsa` crate is not yet tested (package 5 does it first) |
| `reqwest`                               | 0.13.5                       | Clients from `nerve-net::client`, which owns proxy and system certificate rules                                                                                                                                                      |
| `axum`                                  | 0.8.9                        | Loopback listener                                                                                                                                                                                                                    |
| `url`, `base64`, `zeroize`, `thiserror` | 2.5.9, 0.23.1, 1.9.2, 2.0.24 |                                                                                                                                                                                                                                      |

The GPUI client encrypts with `rsa` 0.9, which [RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) covers for private-key operations (fixed in 0.10). The client only uses the public key.

### 4.6 Refresh switch

`nerve-server` reads `NERVE_OAUTH_REFRESH=off` once and hands the flag to `nerve-pi`. Signing in still works. With the switch off, nothing sends a refresh request.

- **Sidecar.** It wraps `oauth.refresh` of every provider in the auth registry. pi calls it from five minutes before expiry.
  - Token not yet expired: the wrapper returns the stored credential. The bridge commits `null`, so nothing is written. The token is used.
  - Token expired: the wrapper throws. `auth.resolve` and `auth.apiKey` fail with code `oauth` and the message "The <provider> sign-in has expired and OAuth refresh is off (NERVE_OAUTH_REFRESH=off)." The handler sends this text instead of pi's "OAuth refresh failed for <provider>". No token endpoint is called. The stored credential stays. There is no environment fallback. The error is not retryable.
- **Account vault.** It never calls a provider's `refresh`, including extension code. An unexpired token is used. An expired token, or a retry after 401, fails as `unreachable` with "OAuth refresh is off (NERVE_OAUTH_REFRESH=off)." The row is not written. The sweep does nothing and raises no notices.
- **Usage and dictation** get the same result through the two paths above. Usage keeps its last snapshot.

The reference server ignores the variable.

### 4.7 Dictation through the sidecar

ChatGPT dictation requests always go through the sidecar (answer P8). Rust never calls ChatGPT's transcribe endpoint itself.

`chatgpt.transcribe`, server to sidecar. Params: `{url, accessToken, accountId, fields: [name, value][], fileName, mimeType, audio}`; the audio is one raw attachment. Result: `{status, statusText, body}` for any HTTP status. `cancel` aborts the request. A network failure is an `err` with code `provider` and the error's message.

The sidecar sends the multipart POST with the headers and part order of `transcribeWithChatGpt` (`WS/domains/transcription/chatgpt-transcription-engine.ts`): `file`, `duration_ms` (one of `fields`), then the other fields. `oai-device-id` is a new UUID per request. It reads and refreshes no credential and does not retry. The proxy and certificate variables of the spawn environment apply.

Area 10 keeps the URL constant, the form fields, the account id check, the status mapping and the response parsing. It passes `url`, so that its tests can use a fake server. It calls a `transcribe` method on `ProviderCredentials`, which `nerve-server` connects to this request. If the sidecar is unavailable or exits, the call fails with the errors of 4.4.

### 4.8 Removing OAuth sign-ins from a copy

`remove_oauth_sign_ins(home) -> Result<{providers, accounts, unreadable}>` returns what it removed. The hidden subcommand `nerve-server storage copy` (registered by 02) has 03 copy the home and release its lock on the copy, then calls this on the copy, never on the source. An explicit flag that keeps the sign-ins skips the call. An error means the copy is not safe: the subcommand deletes it.

**Refusals**, before anything is written:

- The home is in use. It takes `HomeLock` without waiting and holds it to the end. That fails while a daemon starts (the startup lock) and while one runs (a live owner in `daemon.json`).
- The home is `~/.nerve`, after resolving links.
- `secrets/credentials.enc` exists, or an account has a credential, and the master key or the store cannot be read.

**Removes:**

| Where                     | What                                                                                                                                                                                                                                                                                                                                 |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `secrets/credentials.enc` | Every `provider:<id>:oauth` entry, through `SecretStore`                                                                                                                                                                                                                                                                             |
| `secrets/`                | Every file except `master.key`, `credentials.enc`, `daemon-token`, `devices.json` and `vapid-keys.json`. A temp file left by a crash can hold an older store                                                                                                                                                                         |
| `account.credential`      | In every blob with a `state` (the OAuth2 and extension sign-ins): `state`, `grantedScopes`, `codeHash` and `error`. The blob is sealed again with `secrets` and `identity`; with no `secrets` the column becomes NULL. The row gets `status = needs_sign_in` and `expires_at = NULL`. A blob that cannot be opened also becomes NULL |

The rule reads no extension definitions, so it covers disabled and missing extensions.

**Keeps:** provider API keys, `installation:deviceId`, every other secret (MCP and extension values), every account row with its id, kind, level, name and fields, and typed-in account secrets, including OAuth client secrets. A token that the user typed into a secret field is such a secret and stays.

**Afterwards** a changed account shows as `needs_sign_in` without an error text ("unavailable" if its kind is not defined). Sign in works without retyping the client secret. The sweep skips it. A signed-in provider shows as not configured, unless an environment variable or ambient file configures it.

**SQLite.** Old tokens stay, encrypted under the copied key, in free pages and in the WAL (a source that crashed has one). So, even when no row changed: open `data/nerve.sqlite` (this replays the WAL), update the rows if the `account` table exists, `VACUUM`, `PRAGMA wal_checkpoint(TRUNCATE)`, fail if it reports busy, and close. This covers the files of the copy, not disk blocks that the file system has released.

### 4.9 Copying credentials into a test home

`copy_credentials(source_home, target_home, access_tokens)` replaces `.nerve/skills/nerve-qa/scripts/copy-secrets.ts` behind `cargo xtask storage copy-secrets`, which calls a hidden `nerve-server storage` subcommand. Copy the script's rules (its header and code):

- The source is read only. The target must not be in use (same lock as 4.8). Copied entries are merged over the target's; entries and accounts that only the target has stay.
- Provider `apiKey` entries are copied. Accounts are opened with the source key and sealed with the target key, with typed secrets and without provider state, as in 4.8. Project accounts are copied only if the target has the project.
- OAuth provider entries are skipped. With `access_tokens`, they are copied with access token and expiry, and the script's placeholder instead of the refresh token. A refresh token never reaches the target.
- The output names what was copied, with expiry times and no values.
- A source older than the current layout is refused. The script converts it with migration code, which Rust does not have.

### 4.10 Effects

`nerve-pi` declares `AccountEffects`; `nerve-server` implements it in `effects.rs` from the table in [couplings.md](../couplings.md). Every cause is reported through it, whether it comes from a client request or from inside the crate. Services never learn of these changes from client notices. `nerve-pi` awaits the method, which returns when the **now** effects are done, and then publishes the client notices on `NoticeSink` in the order shown.

| Method                                   | Causes                                                                                                                  | Effects in the adapter                                                                                                                                 | Then publishes                                                                                                         |
| ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------- |
| `provider_credentials_changed(provider)` | API key set or deleted, sign-out                                                                                        | Now: credential epoch and admission (04), `tools` and `profiles` completions (10). Later: retry blocked work (05), dictation reconcile (10)            | `secrets.provider_key_set`, `secrets.provider_key_deleted` or `auth.credential_deleted`, then `auth.providers_changed` |
| `provider_signed_in(provider)`           | Sign-in saved and dynamic catalogs refreshed                                                                            | Same                                                                                                                                                   | `auth.oauth_login_succeeded`, `auth.providers_changed`, `providers.catalog_changed`                                    |
| `provider_catalog_changed(provider)`     | Custom provider or model saved or deleted here                                                                          | Same                                                                                                                                                   | `providers.catalog_changed`, `auth.providers_changed`                                                                  |
| `account_changed(kind, id)`              | Save, move, duplicate, clear, delete, finished sign-in, and a sweep that leaves the account `needs_sign_in` or `failed` | Now: credential epoch and admission (04). Later: retry blocked work (05), reconcile the credential notice (a `nerve-pi` method that uses `JobNotices`) | `accounts.changed`                                                                                                     |
| `credential_refreshed(owner)`            | A provider or account token was refreshed                                                                               | None, as today                                                                                                                                         | nothing                                                                                                                |

A successful refresh must not count as an account or provider change: that would retry blocked turns on every refresh. A refresh that fails inside `apply` changes the row and reports nothing, as today. Save, clear, delete and finished sign-in of an account forget its health result before the call (inside `nerve-pi`).

The other direction: when area 04 changes `providers.json` (configuration health resolve), the server calls `reload_provider_config()`, which rebuilds the catalog and raises the generation.

## 5. Needs from others / Provides to others

A trait lives in the crate that calls it, and `nerve-server` holds the adapters ([interfaces](../interfaces.md)).

### Needs

Traits that `nerve-pi` calls are in `ports` (`AccountEffects` in `effects`). `UrlGuard` and `nerve-media::image` are direct dependencies, not traits.

| From | Interface                                                                                                                                                                                                                                                                                                                                                      |
| ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 01   | `ModelMessage`, `AssistantMessage`, content blocks, `Usage`, `ModelTool`, ordered `ModelSpec`, unknown fields preserved; account, auth, provider and usage contracts; `ApiError`                                                                                                                                                                               |
| 02   | `NoticeSink` and `OperationRegistry`; mounting of the auth routes; `effects.rs`; shutdown order that waits for this crate; registration of the hidden storage subcommands; log sink                                                                                                                                                                            |
| 03   | `SecretStore`, `MasterKey`, `Db` for `account` (with `VACUUM` outside a transaction), `HomeLock`, cache paths, atomic JSON write                                                                                                                                                                                                                               |
| 04   | `ProviderConfig`: read and save `providers.json` through the settings queue (the snapshot carries a revision); default model and reasoning level of a project                                                                                                                                                                                                  |
| 05   | `ProjectExists`                                                                                                                                                                                                                                                                                                                                                |
| 07   | `nerve-net::UrlGuard::check(url, allow_private)`                                                                                                                                                                                                                                                                                                               |
| 08   | `AccountDefinitions{all() -> [{kind, projectId?, credentials?:{extensionId, bundle, sha256, operations}}]; extension_of(kind)}`; `PlatformUses{refresh(); uses_for(projectId?)}`; `CredentialRuntime::run(operation, input, services{http, ui, body}, cancel) -> Value` and its "needs user" error; `AccountTest::test(account, cancel) -> {status, message?}` |
| 09   | `nerve-media::image::prepare(bytes, {maxDimension, maxBase64Bytes, acceptedFormats, outputFormats}) -> {data, mime, changed, width, height}` and content MIME detection; `nerve-net::client` builder                                                                                                                                                           |
| 10   | `JobNotices`: registers the refresh job, reports and clears its notices                                                                                                                                                                                                                                                                                        |
| 12   | Fake provider and fake OAuth2 service (`cargo xtask`, package 12.5a); packaging of `pi-sidecar/`; launchers set `NERVE_NODE`; the dev launcher sets the two dev bench variables                                                                                                                                                                                |

### Provides

```text
Models                                  (trait in nerve-core)
  resolve(selection, captured_config?) -> ResolvedModel{model, apiKey?, headers?, baseUrl?, env?}
  stream(model, context, {reasoning, session_id, max_tokens, disable_continuation}, cancel)
      -> events + AssistantMessage + {retryable, context_overflow}
  classify(error_text) -> retryable
  prepare_images(messages, model) -> messages
  info(selection) -> ModelInfo
  warming_plan(model, options), warming_evaluate(model, prompt_tokens, phase), stream_warm(...)
  cleanup_sessions(ids)

ModelCatalog                            (nerve-config)
  resolved_models(), clamp_thinking(model, level), available(model), generation()

Accounts                                (nerve-extensions), scoped to a project or to all
  get(kind, id, user_level_only), list(kind), platform_kinds(platform), state(kind, id),
  problem(kind, id), apply(kind, id, request), refresh_after_rejection(kind, id, started_at),
  touch(kind, id)

ExtensionModels                         (nerve-extensions)
  vision{ready, explain}, text{ready, complete, default_model(project_id)}, codex_access_token(cancel)

ProviderCredentials                     (nerve-workspace)
  openai_codex() -> none | {access_token, account_id?}; may refresh; account_id is the
      nested claim of chatGptAccountIdFromAccessToken
  transcribe(url, access_token, account_id, fields, file_name, mime_type, audio, cancel)
      -> {status, status_text, body}

Plain calls
  refresh_models_offline(), load_provider_catalog(), usage start/stop, shutdown()   (02)
  dev scripted provider registration                                                (02)
  credential refresh job {id, label, interval, timeout, run(cancel) -> summary},
      registered through JobNotices                                                 (10)
  reload_provider_config()                                                          (server)
  remove_oauth_sign_ins(home), copy_credentials(source, target, access_tokens)      (02)
```

Operation handlers, registered on `OperationRegistry`: `model.list`, `auth.providers.list`, `accounts.{list,save,move,duplicate,clearCredentials,signIn,delete,test,health.list}`, `providerCatalog.{get,custom.upsert,custom.delete,model.upsert,model.delete}`, `usage.subscription.get`. The handlers of `WS/adapters/http/routes/auth-routes.ts` are plain functions that the server mounts. MCP and extension secrets use 03's `SecretStore` directly; this area has no vault for them.

## 6. Work packages

Phase 0 comes first. Step 0c writes the traits of [interfaces.md](../interfaces.md) with fakes (`Models`, `ModelCatalog`, `Accounts`, `ExtensionModels`, `ProviderCredentials`, and the traits of section 5) and a skeleton server with a minimal real sidecar and one streaming provider. Packages 1 to 4 extend that code. Waves are those of [execution.md](../execution.md#waves).

| #   | Wave | Package                                                                                                        | Files                                                                   | Depends on                            | Done when                                                                                                      |
| --- | ---- | -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- | ------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| 1   | 1    | Protocol: framing, message types, fixtures; internal `SignInInteraction` and `CredentialProvider` traits       | `sidecar/{frame,protocol}`, `js/pi-sidecar/{frames,rpc,protocol}`       | phase 0                               | Fixtures round-trip on both sides, with string and raw attachments                                             |
| 2   | 2    | Supervisor                                                                                                     | `sidecar/{mod,supervisor}`                                              | 1                                     | Tests with a fake script: crash, restart, hang, cancel, slow reader, missing Node, shutdown                    |
| 3   | 2    | Sidecar runtime: registries, catalog, stream, classify, warming, cleanup, faux, dev bench, scripted            | `js/pi-sidecar`                                                         | 1; 12.5a                              | Ported classification, streaming and dev-bench tests pass; requests to the fake provider equal the reference's |
| 4   | 3    | Models facade: catalog cache, custom models, resolve, stream, list, clamp, generation                          | `catalog`, `models`                                                     | 2, 3                                  | Ported resolution and model adapter tests; full-catalog differential test                                      |
| 5   | 3    | Provider credentials: store, leases, bridge, envelope, keys, provider list, provider catalog, `AccountEffects` | `credentials/`, `provider_catalog`, `effects`, sidecar `auth`, `bridge` | 1; 3 for the bridge                   | Ported store tests; envelope interop; refresh-race, crash and refresh-off tests with a fake OAuth provider     |
| 6   | 4    | Sign-in flows, relay, loopback; `auth.login`                                                                   | `signin/`, sidecar `auth`                                               | 2, 3, 5                               | Ported sign-in, relay and loopback tests; every provider flow starts and cancels                               |
| 7   | 2    | Vault, blob, repository, static and oauth2 providers                                                           | `accounts/{vault,blob,repository}`, `provider/{static,oauth2}`          | 1; `UrlGuard` (a stand-in until 07.9) | Ported vault and oauth2 tests; a blob sealed by the reference opens                                            |
| 8   | 3    | Accounts service, levels, uses, extension provider, sweep, health                                              | rest of `accounts/`, `health`                                           | 7                                     | Ported service, platform, refresh job, extension provider and health tests                                     |
| 9   | 4    | Usage                                                                                                          | `usage/`                                                                | 5                                     | Ported tests; recorded payloads give equal snapshots                                                           |
| 10  | 2    | Images                                                                                                         | `images`                                                                | phase 0                               | Ported normalization tests; placeholder strings equal                                                          |
| 11  | 4    | Model hosts, operations, routes, the methods behind the neighbours' traits                                     | `hosts/`, handlers                                                      | 4, 5, 6, 8, 9, 10                     | Ported text host tests; comparison scenarios 1 to 7 pass                                                       |
| 12  | 4    | Sidecar bundle and release smoke                                                                               | `js/pi-sidecar` build (with 12)                                         | 3, 6                                  | The bundle starts every OAuth flow and loads Bedrock from an empty directory                                   |
| 13  | 4    | Credentials in home copies                                                                                     | `home_copy`                                                             | 5, 7; 03 `HomeLock`                   | The tests in section 7 pass; 03.7 and 12.9 can call it                                                         |
| 14  | 3    | `chatgpt.transcribe` (4.7)                                                                                     | `sidecar/protocol`, `js/pi-sidecar`, `credentials/codex`                | 2, 3                                  | A fake server receives the same request as from the reference; cancel aborts it                                |

A second agent reviews packages 1 to 9, 11, 13 and 14 before they merge, because they touch credentials or process control.

## 7. Tests

| Old test                                                                                                                                                             | Fate                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `harness/test/models/provider-error-classification`, `model-streaming`, `dev-bench-provider`                                                                         | Move to `js/pi-sidecar`                                                                   |
| `harness/test/models/resolution`, `image-normalization`, `image-explanation`, `image-fixtures`                                                                       | Port to Rust                                                                              |
| `server/test/domains/auth/pi-ai-credential-store`, `sign-in-service`, `oauth-loopback-relay`, `loopback-listener`, `integration-health.service`                      | Port                                                                                      |
| `server/test/domains/accounts/{accounts.service,credential-vault,credential-refresh-job,extension-credential-provider,oauth2-provider,platforms,github-device-flow}` | Port. `github-device-flow.example.ts` is manifest data for its test                       |
| `WS/domains/usage/{subscription-usage-service,copilot-client}.test.ts`                                                                                               | Port                                                                                      |
| `WS/core-host/{model.adapter,text-models}.test.ts`                                                                                                                   | Port                                                                                      |
| `server/test/adapters/http/auth.test.ts`                                                                                                                             | Becomes comparison scenarios 1 to 3; area 12 owns the runner                              |
| Scripted-provider use in `conversation-core` tests                                                                                                                   | Area 05 uses an in-memory `Models` fake; `test.scripted.register` serves end-to-end tests |
| MCP tests; `title.service.test.ts`                                                                                                                                   | Areas 08 and 05                                                                           |

New tests for effects, with a recording `AccountEffects`: each cause in 4.10 calls its method once, before the client notice; a refresh calls only `credential_refreshed`.

New tests for `copy_credentials`: the rules of 4.9, and no refresh token in the target.

New tests for the refresh switch, with a fake OAuth provider that records requests: a nearly expired token is used, an expired one fails with the message of 4.6, the token endpoint gets no request from either the sidecar or the vault, and no credential or row changes.

New test for `remove_oauth_sign_ins`. A plain search for the token would prove nothing, because tokens are stored encrypted.

- Fixture: a home with provider OAuth and API keys; a static account; an OAuth2 and an extension account, each refreshed several times; an account deleted after sign-in; an account that lost its `state` after a failed refresh; a leftover temp file in `secrets/`. SQLite runs with `secure_delete` and auto-checkpoint off. Copy the files while the connection is open, so the copy has a WAL.
- Record every token string and every sealed value (blob or store file) that ever held one.
- Scan the raw bytes of **every** file in the home for each token, its base64 form, and every 16-byte window of each recorded ciphertext. Windows catch blobs split over pages.
- Before the call, the scan must find old ciphertext in both the database and the WAL, else the test is void. After it, no hit; no `-wal` or `-shm` file; `PRAGMA freelist_count` is 0.
- Decrypt what remains: no `:oauth` name, no blob with `state`; API keys, typed secrets and every row field other than those in 4.8 are unchanged; the changed accounts read `needs_sign_in`.
- Refusals: a held startup lock, a `daemon.json` with a live owner, and a wrong master key each fail with every file unchanged.

The reference server can only reach `nerve-faux`, dev bench and custom providers. So comparison uses the **fake HTTP provider** of package 12.5a, configured as a custom provider on both, and its fake OAuth2 service for extension account kinds. pi's built-in sign-ins have fixed URLs, so the sidecar tests them with a fake OAuth provider in its registry. Test runs set `NERVE_OAUTH_REFRESH=off`, except the refresh tests against a fake. The reference server ignores the variable, so its copies must have no OAuth sign-ins. Never use real OAuth credentials.

Comparison scenarios (`cargo xtask compare <scenario>`, files in `crates/xtask/scenarios/06/`). After each one, the reference must read every account blob, secret, `providers.json` and cache file that the Rust server left:

1. Provider list, catalog get, upsert and delete of custom providers and models, `model.list`; compare the files, including the dropped `{credential}` headers.
2. Set, replace and delete API keys, plain and encrypted, with a stale key; compare decrypted secret names.
3. Sign-in start, respond with wrong ids and options, cancel, for each error code; compare flow events.
4. Full turn against the fake provider with tools, images over the limit, a manual retry and a custom header credential; compare provider request bytes and stored rows.
5. Provider errors: 429, 500, usage limit, overflow, stream cut; compare retry notices and compaction.
6. Accounts: save, secrets, move, duplicate, clear, delete, test, against the fake OAuth2 service; open each blob with the other server.
7. Usage with stored fake tokens and recorded responses.
8. Kill the sidecar mid-stream and during a refresh (new server only).

## 8. Risks and decisions

Risks handled by the design, to watch in review: cache misses from any change in request bytes; a lost refresh token on an ill-timed kill; lone surrogates in database JSON and model output (`serde_json` rejects the `\udxxx` escape; use the lenient reader of `nerve-compat`); a pi upgrade changing the objects Rust passes through.

No question is open. Decisions taken for this area:

- F2 (commit `62cd98179`): the merge rule in the catalog behaviour row. A client still cannot remove a `{credential}` header except by replacing it with a literal one or deleting the entry.
- F3 (commit `b81207392`): only the Google name changed.
- P8: the request goes through the sidecar from the first version (package 14, wave 3, so that 10.7 can use it). The request description is in 4.7.

## 9. Status

Packages 1 to 14 are written and `nerve-server` wires them: adapters, operations, auth routes, `AccountEffects`, model calls of extensions, ChatGPT dictation, `storage copy-secrets` and `oauth-status`. Images use `nerve-media` directly. Image preparation, usage parsers and cache, account health, levels, platform uses, the scripted and dev bench providers and `home_copy` were compared with the reference by reading; no difference in behaviour was found beyond the dev bench gate and the usage shutdown, both fixed.

To verify (stage 2):

- Clippy, and run the tests of `nerve-pi` and `js/pi-sidecar`: the cases added from the reference are type-checked only (last run before them: 86 passed, 1 ignored).
- `nerve-server` with area 06 wired has never compiled as a whole, so `cli/secrets.rs`, the dev bench gate and the shutdown order are untested.
- Scenarios `crates/xtask/scenarios/06/` against both servers. Under `--self`, `turn` differs between two runs in `database/data/nerve.sqlite/tables/asset/1/digest`; the other six pass.
- The catalog comparison (`src/tests/catalog_differential.rs`) reads `src/tests/fixtures/reference_catalog.json.gz`; regenerate it with `reference_catalog.ts` when pi-ai changes. The `opencode-go`/`hy4-flash` run (`src/tests/live.rs`, ignored) matched the reference; repeat it on the finished server.
- `storage copy-secrets` against the script it replaces (`nerve-qa/scripts/copy-secrets.ts`).
- Second-agent review of the parts the first one did not cover.

### Test checklist

Every case of the reference's test files of this area has a counterpart in `nerve-pi` or `js/pi-sidecar/test`, except:

| Reference case                                                                    | Why not here                                                                           |
| --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `image-explanation`: a throwing progress callback                                 | The Rust callback cannot fail                                                          |
| `text-models`: `defaultModel`                                                     | The adapter in `nerve-server` reads the agent configuration                            |
| `resolution`: the complete OpenRouter list                                        | The catalog comparison covers the whole list                                           |
| `pi-ai-credential-store`: concurrent refresh modifications                        | The lease (`store.rs`) and `refresh.rs` cases                                          |
| `credential-vault`: serialized operations, a failing one does not block           | The account lock is a `tokio` mutex guard; only the waiting is tested                  |
| `github-device-flow`: the example is valid manifest data                          | Manifest schema of area 08                                                             |
| `platforms`: platform consent (two cases)                                         | `nerve-extensions` (`catalog/consent.rs`), area 08                                     |
| `integration-health`: `extensionAccountTester` (two cases)                        | The server's `AccountTests` adapter                                                    |
| `chatgpt-transcription-engine`: request fields; cancel while credentials are read | `nerve-workspace` voice builds the request and reads the credentials                   |
| `auth.test.ts` (HTTP): stored token and mutual exclusion                          | `credentials/tests/store.rs`                                                           |
| `auth.test.ts`: the same device id across processes                               | `signin/tests/provider.rs` checks the stored id; it is read back from the secret store |
| Image generation tests                                                            | Area 08                                                                                |

Ports the server implements:

| Trait                                                                      | Needs                                                                                                    |
| -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `ports::{HeaderSecrets, ProviderKeys, Notices}`, `effects::AccountEffects` | secrets, client notices                                                                                  |
| `accounts::service::AccountHost`                                           | extension kinds (08), projects, `validateField` (`nerve_config`)                                         |
| `accounts::uses::PlatformUseInputs`                                        | extension enablement (04, 08)                                                                            |
| `accounts::extension::CredentialRuntime`                                   | the credential sandbox (08); it computes body digests from the bytes and validates `ui.loopback` options |
| `accounts::health::AccountTests`                                           | the `test` hook (08); maps `ACCOUNT_INCOMPLETE` to 400                                                   |
| `accounts::refresh::JobNotices`                                            | background job notices (10)                                                                              |
| `hosts::CurrentProviders`, `provider_catalog::ProviderConfig`              | `providers.json` (04); `update` is one serialized, validated settings mutation                           |

Decisions taken while implementing:

- `nerve-pi` passes provider, model and kind data as ordered JSON and does not depend on `nerve-contracts`.
- Parameter and `providers.json` schemas are applied outside the crate; `provider_catalog` only edits.
- `ExtensionModels.text.default_model` is the adapter's: it reads only the agent configuration. `accounts/account-ports.ts` has no Rust counterpart: `AccountsReader` already has those methods.
- A sign-in request the SSRF guard refuses reaches credential code as `DENIED` (the reference throws a plain error with the same message).
- The scripted bench model exists only with `NERVE_DEV_SCRIPTED_PROVIDER=1` and a numeric `NERVE_DESKTOP_DEV_SLOT`, as in the reference (`sidecar::dev_bench_enabled`).
