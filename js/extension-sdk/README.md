# `@nervekit/extension-sdk`

The one dependency of a Nerve extension project: the extension API, the test helpers and the `nerve-ext` build tool. Its version is Nerve's version.

```sh
npx @nervekit/extension-sdk init my-service --kind integration
cd my-service && npm install --ignore-scripts && npx nerve-ext check
```

- `@nervekit/extension-sdk`: what `src/extension.ts` and `src/credentials.ts` import.
- `@nervekit/extension-sdk/testing`: the fake `ctx` and Vitest, for `*.test.ts` files.

`src/schema/` is a copy of Nerve's manifest schemas; the daemon checks `dist/manifest.json` itself.
