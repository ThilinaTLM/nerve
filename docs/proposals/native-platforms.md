# The GPUI client on macOS and Windows

**Status:** Proposed · **Labels:** native, nerve-gpui, macos, windows, ci

> What it takes to build, check and ship the GPUI client (`packages/nerve-gpui`) on macOS and Windows: CI for every pull request, system notifications that actually post, the app-icon count and a first manual pass. No daemon or database change.

## Problem

The client is developed on Linux. Pull requests check only its browser build, and by reading the code, system notifications cannot work on either other platform as shipped.

## Current state

**Built** (as of 2026-12-23; both workflow parts were removed for 0.45.0, which releases only the Electron app)

- `.github/workflows/gpui-web.yml` runs Clippy on the shared crates for `wasm32-unknown-unknown` on Ubuntu, for every pull request that touches the client. Nothing on a pull request builds the desktop binary or runs the Rust tests: `ci.yml` has no job for `nerve-gpui`, and `scripts/checks` (`pnpm check:focused`) does not run Cargo for it.
- `.github/workflows/release-cut.yml` builds `nerve-gpui` for six targets (Linux, Windows, macOS; x64 and arm64), packs them, and installs them on `windows-latest` and `macos-latest`, where `scripts/release/verify-npm-tarballs.ts` runs `nerve-gpui --help`. A dry run of 2026-12-19 (run 50514586690) passed all of this; 24 commits have changed the client since, not verified on those platforms. Earlier that day both Windows builds failed, which only the release workflow could show.
- No GPUI package is on npm yet (`npm view @nervekit/desktop@next-gpui` finds none, 2026-12-23).

**Never run** (no record of the window being opened there): keyboard shortcuts (unit-tested with a simulated platform), dictation and microphone permission, media playback, file drops and clipboard, the owned daemon, window chrome.

**Notifications** (GPUI 0.3.0 source, 2026-12-23)

- macOS: `gpui_platform_macos` disables them outside an app bundle. The npm package is a bare binary (`docs/runbooks/release.md`: no signed or notarized bundles).
- Windows: `gpui_platform_windows` shows none unless the app calls `App::set_app_identity` or has package identity. The client does neither.

**Not built**

- The app-icon count: `attention/system.rs` has an empty `count` outside Linux and FreeBSD.
- Process containment is Linux only by design (`nerve-client/src/daemon.rs`).

## Goals

1. A broken macOS or Windows build or test fails a pull request.
2. Notifications and the count work on both, or the settings page says they do not.
3. Each platform has had one recorded manual pass before users are pointed at it.

## Non-goals

- Signed installers and auto-update (the release path has none).
- A tray icon or background mode.
- Screenshot QA on macOS and Windows.

## Design

- **CI:** a `gpui` area in the change detection, and a job running `cargo clippy --all-targets -- -D warnings` and `cargo test` in `packages/nerve-gpui`: Ubuntu on every touching pull request (with the Linux packages `release-cut.yml` installs), Windows and macOS when client Rust changes. It needs `pnpm install` for the contracts build. Rust 1.100.1 and a cold GPUI build make caching necessary; duration not measured.
- **Windows:** call `set_app_identity("dev.nerve.gpui", "Nerve")` at startup; GPUI then registers the id in the user's registry.
- **macOS:** see Open question 1.
- **Count:** macOS `NSDockTile.setBadgeLabel` through `objc2-app-kit` 0.3.2 (Zlib, Apache-2.0 or MIT; newest on crates.io 2026-12-23, already in the lock file). Windows `ITaskbarList3::SetOverlayIcon` through the `windows` crate with a 16 px icon per count and alt text ([Microsoft reference](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist3-setoverlayicon), read 2026-12-23). Both need the native window handle; that GPUI 0.3.0 exposes it for this is not verified.
- **Manual pass:** a checklist in the runbook: install from the tarball, start and stop the daemon, shortcuts including a non-US layout, notification and click, count, dictation, video, drag and drop, quit.

## Contract additions

None.

## Work breakdown

1. CI job.
2. Windows identity and both counts, once CI can type-check them.
3. macOS notifications (by the answer to Open question 1).
4. Manual passes and fixes; needs a person with each machine.

## Acceptance

- A change that breaks a target or a test fails its pull request.
- On both platforms an approval raises a notification whose click opens the conversation, and the count matches.
- The checklist is filled in once per platform.

## Open questions

1. **How does macOS get an app bundle?** (a) The npm launcher writes a minimal unsigned `Nerve.app` around the binary in a user directory and starts it from there; whether macOS allows notifications and keeps the permission for such a bundle is not verified. (b) Signed, notarized bundles, which need an Apple developer account and release work. (c) Stay without notifications and say so. **Recommendation:** try (a) on a real Mac; fall back to (c).
2. **Is CI on macOS and Windows worth its minutes while the client is experimental?** **Recommendation:** yes for type-check and tests when client Rust changes; the release cut is too late to find a break.
