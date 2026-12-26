JavaScript that ships with Nerve or is published for it. Everything else is Rust, so add JavaScript only for what has no Rust form.

- `pi-sidecar/`: the model library (pi-ai) as a child process of the server.
- `launcher/`: `npx @nervekit/desktop` and `web`.
- `migrator/`: the released home migrations as a committed bundle. Never edit `dist/`; its `README.md` says how to rebuild it.
- `extension-api/`, `extension-sdk/`: published for extension authors; `extension-api` is also what the built-in extensions are written against.
- `generated/`: written by `cargo xtask gen-ts` from `crates/nerve-contracts`; change the Rust type, not the output.
- `compat-bundle/`: dependencies of the bundle the tools run; `libraries/`: the libraries a `quick_script` can use; `tools/`: repository scripts.

`cargo xtask js check` type checks the sidecar, `js test` tests the sidecar and launchers, `js build` stages the server's files in `target/assets`. Rust tests that load bundles need `js build` after a change here.
