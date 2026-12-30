---
status: active
area: native, macos, windows, ci
---

# Nerve on macOS and Windows

What is left before users are pointed at Nerve on macOS and Windows: a first pass on real machines, notifications on macOS and the app-icon count on Windows. No daemon or database change.

## Current state

The code was read once for both systems (December 2026) and the findings were fixed. CI tests platform code on Windows for pull requests, on both after a merge, and everything nightly and before a release; Release: Cut also opens the app there and keeps a picture of the screen. Nobody has used Nerve on a real machine of either kind.

**Notifications** (GPUI 0.3.0 source, 2026-12-23)

- macOS: `gpui_platform_macos` disables them outside an app bundle, and the npm package is a bare binary. The settings page says so.
- Windows: `gpui_platform_windows` needs `App::set_app_identity`, which the client calls. Whether they post is not verified.

## Decisions

- **Closing the window on macOS keeps Nerve running** (user, 2026-12-28): agents go on, and the Dock icon, a later launch or a notification shows the window again. Windows and Linux quit.
- **Pull requests test only platform code on Windows, and nothing on macOS** (user, 2026-12-28). GitHub is often out of macOS runners, which failed good pull requests. After a merge, platform code is tested on both (a change to one client tests all of them); Release: Cut and the nightly run test everything.
- **The real machines come after the first staging release, 0.46.0** (user, 2026-12-28).

## Non-goals

- Signed installers and auto-update (the release path has none).
- A tray icon or background mode.
- Process containment outside Linux (`nerve-client/src/daemon.rs`).

## Known limits

- macOS: Quit from the Dock and logging out cannot ask first, because GPUI has no hook for it. Scratch notes are sent.
- Windows: Open in Terminal without Windows Terminal cannot start in a network folder, because `cmd.exe` cannot.
- Windows: file tools map `/tmp` to `%TEMP%`, as Git Bash does; a configured MSYS2 or Cygwin shell has another one.
- Path rules do not cover `bash`, `python_exec`, or `grep`, `find` and `ls` over a folder that holds denied files, on any system.

## Open questions

- **How does macOS get an app bundle?** (a) The npm launcher writes a minimal unsigned `Nerve.app` around the binary in a user directory and starts it from there; whether macOS allows notifications and keeps the permission for such a bundle is not verified. (b) Signed, notarized bundles, which need an Apple developer account and release work. (c) Stay without notifications and say so, as now. **Recommendation:** try (a) on a real Mac; fall back to (c).

## Tasks

- [x] Read the code for both systems and fix what is wrong.
- [x] Tests in CI.
- [ ] The count on Windows, through `ITaskbarList3::SetOverlayIcon` ([reference](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist3-setoverlayicon)). It needs the native window handle; that GPUI exposes it is not verified. Done when: it matches the number of conversations that need attention.
- [ ] macOS notifications, by the answer to the open question. Done when: an approval raises a notification whose click opens the conversation, or the user chose (c).
- [ ] Windows pass with the staging release. Done when: each line was tried and its faults are fixed.
  - Install with `npx`; start from the terminal and from Explorer: icon, no console window, none flashing while agents, git and video run.
  - Shut down with Fast Startup while Nerve runs, then start it: no conflict, no crash report.
  - Open in Terminal on a folder with a space and `&`; Show in file manager on a nested file; trash a file.
  - Agent: `pwd`, `node --version`; `echo hi > /tmp/a`, then read it; a background server with `> log 2>&1 &` lives on and ends with Nerve; Python with non-ASCII text.
  - A deny rule `secrets\**` against `secrets\x` and `SECRETS/x`.
  - `npm run dev` as a launch shows its port. Fetch over SSH with a passphrase and over HTTPS.
  - A maximized window restores by double-click; paste a screenshot; dictation; notification and its click; AltGr on a non-US layout.
- [ ] macOS pass with the staging release. Done when: each line was tried and its faults are fixed.
  - Install with `npx`; close the window, also from full screen, and bring it back by the Dock and by a second launch with a folder, under a user name longer than 10 characters.
  - Each menu shortcut runs once; Cmd+V in a save panel; text keys in the composer; Quit from the Dock with a half-typed note.
  - Trash a link to a folder: the folder stays.
  - Agent: `which node python3` in a project with a version manager; `ulimit -n`.
  - A build that writes only ignored files leaves the Git panel still.
  - Dictation and the microphone permission, video, drag and drop.
