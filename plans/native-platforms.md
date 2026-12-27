---
status: idea
area: native, macos, windows, ci
---

# The GPUI client on macOS and Windows

What it takes to build, check and ship the GPUI client (`crates/nerve-app`, `crates/nerve-desktop`) on macOS and Windows: tests in CI, system notifications that actually post, the app-icon count and a first manual pass. No daemon or database change.

## Problem

The client is developed on Linux, and nobody has opened it on the other two. By reading the code, system notifications cannot work on macOS as shipped.

## Current state

**Built**

- `ci.yml` lints the desktop client and tests `nerve-client` on Windows for pull requests, and on macOS after a merge. The `nerve-app`, `nerve-ui` and `nerve-desktop` tests run on Linux only.
- `release-cut.yml` builds the client for six targets, installs the packages on each platform and starts the binary with `--help`.
- Windows gets an app identity at startup (`crates/nerve-app/src/desktop.rs`), which its notifications need. Whether they post is not verified.
- The count on the app icon is built for Linux and macOS (`crates/nerve-app/src/attention/system.rs`); not seen on a real Mac.

**Never run** (no record of the window being opened there): keyboard shortcuts (unit-tested with a simulated platform), dictation and microphone permission, media playback, file drops and clipboard, the owned daemon, window chrome.

**Notifications** (GPUI 0.3.0 source, 2026-12-23)

- macOS: `gpui_platform_macos` disables them outside an app bundle. The npm package is a bare binary (`docs/runbooks/release.md`: no signed or notarized bundles).
- Windows: `gpui_platform_windows` needs `App::set_app_identity`, which the client calls.

**Not built**

- The app-icon count on Windows.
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

- **CI:** run the desktop client's tests on Windows too, and on macOS after a merge.
- **macOS:** see the open question.
- **Count:** Windows `ITaskbarList3::SetOverlayIcon` through the `windows` crate with a 16 px icon per count and alt text ([Microsoft reference](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist3-setoverlayicon), read 2026-12-23). It needs the native window handle; that GPUI 0.3.0 exposes it for this is not verified.
- **Manual pass:** a checklist in the runbook: install from the tarball, start and stop the daemon, shortcuts including a non-US layout, notification and click, count, dictation, video, drag and drop, quit.

## Open questions

- **How does macOS get an app bundle?** (a) The npm launcher writes a minimal unsigned `Nerve.app` around the binary in a user directory and starts it from there; whether macOS allows notifications and keeps the permission for such a bundle is not verified. (b) Signed, notarized bundles, which need an Apple developer account and release work. (c) Stay without notifications and say so. **Recommendation:** try (a) on a real Mac; fall back to (c).

## Tasks

- [ ] Tests in CI. Done when: a change that breaks a target or a test fails its pull request.
- [ ] The count on Windows. Done when: it matches the number of conversations that need attention.
- [ ] macOS notifications, by the answer to the open question. Done when: on both platforms an approval raises a notification whose click opens the conversation, or the settings page says that it cannot.
- [ ] Manual passes and fixes; needs a person with each machine. Done when: the checklist is filled in once per platform.
