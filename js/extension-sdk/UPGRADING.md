# Upgrading extensions

One section per SDK version that breaks extensions, newest first. The SDK shares Nerve's version; a section exists only for versions that change the extension API, the manifest format, and raises Nerve's `oldestCompatibleSdkVersion` in the same change. `test/public-surface.test.ts` fails on any change to the public surface until you decide: additive (update its snapshot), or breaking (raise `oldestCompatibleSdkVersion`, add a section here, update the snapshot).

To upgrade an extension from SDK `A` to SDK `B`: apply every section with `A < version <= B`, oldest first, then bump `@nervekit/extension-sdk` in `package.json` to `B` (exact version), run `npm install` and `npx nerve-ext build`. `npm view @nervekit/extension-sdk dist-tags` shows the stable (`latest`) and staging (`next`) versions; target staging only when the extension needs a Nerve staging host.

## Section format

Copy this block above the previous section when a release breaks extensions.

````md
## X.Y.Z

What changed, in one or two sentences, and who is affected.

**Before**

```ts
// code that worked with the previous version
```

**After**

```ts
// the same code for X.Y.Z
```

Mechanical steps, if the change cannot be read from the code above (renamed files, new manifest fields, changed commands).
````

<!-- Sections start here. Every released SDK version is compatible with the previous one. -->

## Pages, panels, previews and themes

Nerve no longer shows UI from extensions. Tools, `quick_script` namespaces, commands, accounts and settings work as before, and an installed extension that declares `ui` still loads: `ui` is ignored and `nerve-ext build` writes none. Remove `ui`, its sources and `@nervekit/extension-sdk/ui` imports when you next change the extension.
