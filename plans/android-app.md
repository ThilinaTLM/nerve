---
status: active
area: native, android
---

# The Android app

The GPUI client as an Android app (`crates/nerve-android`), a client of a Nerve server on another machine with the phone layout the browser already has. A prototype runs on an emulator. Every release has its APK, from 0.46.0. This lists what is left before someone can use it daily.

## Decisions

- **Android only for now.** iOS may follow.
- **`itsbalamurali/gpui-mobile` as GPUI's backend**, pinned to a commit. GPUI 0.3.0 has none for Android. It uses the `gpui` version Nerve pins and is Apache-2.0. The official backend is in review ([gpui#861](https://github.com/zed-industries/gpui/pull/861)) and comes from the same code; switch when a GPUI release has it.
- **Another server means another process.** The workspace starts connections and tasks that outlive its view, so changing the server restarts the app, as the browser client loads its page again.

## Findings

- `gpui-mobile` does not start twice in one process ([#121](https://github.com/itsbalamurali/gpui-mobile/issues/121), fix in [#127](https://github.com/itsbalamurali/gpui-mobile/pull/127)). The manifest therefore handles every configuration change itself, and Back on the first page puts the app in the background.
- The pinned commit is pull request [#128](https://github.com/itsbalamurali/gpui-mobile/pull/128), which reports the keyboard as an inset. Move to `main` when it is merged.
- `cargo xtask android` can be tested with a camera: an emulator started with `-camera-back virtualscene` shows a picture on a wall (`adb emu virtualscene-image wall FILE`).
- Gradle needs a JDK it supports: 21 works, 27 fails at `jlink`. Set `JAVA_HOME`.
- `Platform::open_url` of `gpui-mobile` only logs.
- `gpui-mobile` ignores `Window::request_virtual_keyboard`, so `nerve_ui::phone::set_keyboard_opener` stands in. Remove it when the backend answers the request.

## Tasks

- [ ] A pass on a real phone over Tailscale. Done when: pairing, typing with suggestions and swipe, scrolling a long conversation, streaming, and an hour in the background were tried, and the problems are listed here.
- [ ] Links open in the browser. Done when: tapping a link in a reply opens it.
- [x] Dictation. Done when: the microphone button asks for the permission and records.
- [ ] Notifications while the app is in the background for long or closed. Today they arrive while Android lets the app run; it froze the app within 95 seconds of leaving it with the screen off (emulator, Android 16), and nothing arrived. The server sends Web Push; [UnifiedPush](https://unifiedpush.org/developers/intro) can receive it on Android. Done when: a question reaches a locked phone, and tapping it opens the conversation.
- [ ] Attach photos and files from the phone. Done when: a picture from the gallery is sent with a prompt.
- [ ] Same-network addresses in the app. They use Nerve's own certificate, and it is not known whether the app accepts it once the phone has installed it. Done when: pairing with such an address was tried, and works or the app says why not.
- [ ] Files and web pages that the desktop opens with another app. Done when: each such button works or is left out (`capabilities.rs`).
- [ ] CI checks the Android build. Done when: a change that breaks it fails its pull request.
- [x] Release: signing key, version code, licence notices, and publishing on the GitHub release (user, 2026-12-28).
- [ ] Play Store, if the user wants it: a target SDK it accepts.
