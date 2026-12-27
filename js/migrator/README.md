# Migrator

The released home migrations (`0001` to `0008`) of the TypeScript server, frozen into one
bundle that the Rust server runs with Node 24. It ships as `migrator/` in the server package.

- `entry.ts`: the protocol and supervision. The only hand-written code.
- `build.mjs --reference <worktree>`: bundles it with a built reference checkout, which it
  only reads. Run it after changing `entry.ts`, or when a released step is fixed in the
  reference. `@nervekit/native` is replaced by a stub.
- `dist/`: the committed artifact. Never edit it by hand.
- `migrations.lock.json`: the steps in the bundle, which the server plans from.
- `source.json`: the reference commit and tool versions.
