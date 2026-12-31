# Vendored crates

Copies of published crates with a change of ours, used through `[patch.crates-io]` in the root `Cargo.toml`. They are not workspace members.

## `gpui_platform_linux` 0.3.0

From crates.io (`zed-industries/gpui`, Apache-2.0). The changes are an empty `[workspace]` in `Cargo.toml`, so that its tests run, and in `src/linux/wayland/client.rs`:

- **A held key repeats only while the compositor answers.** On Wayland the app repeats keys itself until it hears of the release. When KWin stalled for 2 seconds, one tap of Backspace deleted 39 characters. Each repeat now waits for an answer to `wl_display.sync`, and repeats missed in a stall are dropped (`NextRepeat`).

When you update GPUI, check whether upstream has fixed this. If it has, delete the copy and its patch entry. If not, copy the new version and apply the change again. Compare with the published crate to see it:

```sh
diff -ru ~/.cargo/registry/src/*/gpui_platform_linux-0.3.0/src vendor/gpui_platform_linux/src
```

Its unit tests need the crate's own manifest:

```sh
cargo test --manifest-path vendor/gpui_platform_linux/Cargo.toml --all-features --target-dir target/vendor -- wayland::client
```
