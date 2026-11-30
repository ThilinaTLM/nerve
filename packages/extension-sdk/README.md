# `@nervekit/extension-sdk`

The one dependency of a Nerve extension project: the extension API, the test helpers and the `nerve-ext` build tool. Its version is Nerve's version.

```sh
npx @nervekit/extension-sdk init csv-viewer --kind integration   # or: nerve-ext init
cd csv-viewer && npm install --ignore-scripts
npx nerve-ext check
```

Without a tag, npm installs the stable SDK, which matches the Nerve version stable users run. To target a Nerve staging version (`npx @nervekit/desktop@next`), use `npx @nervekit/extension-sdk@next init`.

| Command                                                                    | Does                                                                                                                                                                                                                                                                                                             |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `nerve-ext init <id> --kind <kind>[,<kind>...] [--dir <path>] [--install]` | Writes the project for one or more of `preview`, `page`, `panel`, `theme`, `integration`: `package.json` pinned to this SDK version, `src/extension.ts` wiring one folder per part (`src/backend/`, `src/previews/<id>/`, `src/pages/<id>/`, `src/panels/<id>/`, `src/themes/`), tests beside the code, `docs/`. |
| `nerve-ext build`                                                          | Bundles `src/extension.ts` into `dist/backend.js` (and `src/credentials.ts`, when present, into `dist/credentials.js`), writes `dist/manifest.json`, copies `docs/` and the icon.                                                                                                                                |
| `nerve-ext check`                                                          | `svelte-check` (types of `.ts` and `.svelte`), build and validate, `vitest run`. One command for the agent.                                                                                                                                                                                                      |
| `nerve-ext test`                                                           | `vitest run`.                                                                                                                                                                                                                                                                                                    |
| `nerve-ext dev`                                                            | Rebuilds `dist/` when `src/`, `docs/` or `package.json` change.                                                                                                                                                                                                                                                  |

Errors name what is wrong, where, and the fix.

- `@nervekit/extension-sdk`: the one import for extension code; re-exports the public `@nervekit/extension-api` (`defineExtension`, `defineNamespace`, `method`, types). The build rejects a direct `@nervekit/extension-api` import.
- `@nervekit/extension-sdk/testing`: `createFakeContext`, `createFakeBridge`, Vitest's `describe`, `it`, `expect`, `vi`, and Svelte's `mount`, `unmount`, `flushSync`, `tick` for component tests.
- `@nervekit/extension-sdk/ui`: for UI frames: `host` (the bridge to Nerve), `startFrame`, the UI kit's components and every Lucide icon (`import { Plus } from "@nervekit/extension-sdk/ui"`; `Badge` is the component, its icon is `BadgeIcon`).

## Showing logs

`LogView` and `createLogWindow` (from `@nervekit/extension-sdk/ui`) show a line-oriented log in a page or panel: virtualized, ANSI colours, follows new lines while scrolled to the end, pages earlier lines in on scroll. There is no log contribution kind; the frame renders `<LogView logs={createLogWindow(source)} scopeKey="…" ariaLabel="…" />`. The working example is [`examples/log-viewer`](./examples/log-viewer/).

- **The source.** Implement `LogSource` ([types](https://github.com/ThilinaTLM/nerve/blob/main/packages/ui-kit/src/lib/components/composites/log-view/log-source.ts)): `tail(limit)`, `before(cursor, limit)`, `after(cursor, limit)` and `live()`. Put the work in ordinary backend namespace methods taking `{ cursor?, limit }` and returning JSON pages; the frame's source only forwards to `host.backend.call("<namespace>.<method>", args)`. Scripts and the agent then read the same logs through `quick_script`.
- **Cursors are opaque strings.** The viewer stores and returns them and never inspects them: line numbers, offsets or provider tokens all fit. A page's `before` is the cursor for the lines before its first line (`null` at the start) and `after` the cursor for the lines after its last; `after` pages add `more` when newer lines are already waiting.
- **Keys are stable.** `LogLine.key` identifies a line for as long as the source exists (a sequence number, an event id); the window drops duplicates by key and replaces a line returned again with the same key (an unterminated last line that grew). Keys derived from an array index of a page break paging.
- **Live updates poll.** Do not implement `subscribe`: a frame has no push channel. With `live()` returning true the window polls `after` while the frame is visible (`pollMs`, default 1 s, backing off while nothing arrives; use a few seconds for remote logs, since each `backend.call` runs the backend sandbox once). Return `false` from `live()` for a finished log.
- **Mapping a provider.** CloudWatch `GetLogEvents`: `tail` = `startFromHead: false`; a page's `before` = its `nextBackwardToken` and `after` = its `nextForwardToken` (both are tokens, so pass them through; the token repeats at the end, which is an empty page, and `more` stays false). Key = event id or `<timestamp>-<index>`. GitHub Actions job logs are one text body: fetch it with `ctx.http`, split lines, key each by its line number and use the line number as cursor, and `live()` while the job is `in_progress` (re-fetch and return only the lines past the cursor).

The backend is bundled as one IIFE that registers its definition on `globalThis.__nerveExtension`. `@nervekit/extension-api` is not bundled: Nerve's sandbox provides it at runtime. See [UPGRADING.md](./UPGRADING.md) when moving between SDK versions.
