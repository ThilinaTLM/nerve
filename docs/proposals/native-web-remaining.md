# What is left for the GPUI web client

**Status:** Client built, checks and follow-ups open · **Labels:** web, mobile, native, nerve-gpui

> The GPUI client runs in the browser, with a phone layout, and is packed as `@nervekit/web`. This lists what was not checked, what a browser build still lacks, and what has to happen before the Svelte app can go. How it works is in the [package README](../../packages/nerve-gpui/README.md).

## Not checked yet

**Browsers**

- Firefox and Safari: open a conversation, send a message, see the answer stream, reload, and see the same transcript. Restarting the daemon reconnects without a reload.
- Typing with an IME, copy and paste, and text selection.
- For a long conversation: download size, time to first frame, draw time while streaming, longest stall, and memory after an hour. The client is single-threaded in a browser, so background work can stall it.

**Real phones** (Chrome on Android and Safari on iOS, over Tailscale). So far the layout was checked in an emulated phone browser, and an earlier build was tried on an Android phone.

- Install, pair, open a conversation, approve a tool call, answer a question, review a plan, send a prompt and watch the answer stream.
- With the keyboard open, the text field, its caret and Send stay visible, in the browser and installed. Closing it leaves no gap.
- Nothing is under the notch, rounded corners or home indicator, in both orientations.
- Select, extend and copy text by finger, in a reply and in a command's output.

Known risks: an iPhone may hide the keyboard right after a tap opens it ([zed#67721](https://github.com/zed-industries/zed/pull/67721)), and may close a page that uses too much memory.

## Missing in a browser

- PDF previews, audio and video, read aloud, and alert sounds (`nerve-app/src/capabilities.rs` and `nerve-app/src/unavailable/`).
- System notifications while the page is open: GPUI 0.3.0's web platform has no code for them.
- Push notifications. They need a service worker and their own proposal, and are most of the value of approving from a phone.
- Draggable selection handles on touch.

## Release

`@nervekit/web` is in the release workflow but not on npm yet (checked 2026-12-24). It is Linux only.

## Replacing the Svelte app

Decided 2026-12-23: the Svelte app and the Electron app stay until the GPUI clients have no rough edges. New features go to GPUI only.

- **Before Svelte is removed:** the desktop client has run on real macOS and Windows machines ([native-platforms.md](native-platforms.md)), and the web client has push notifications.
- **Later:** [search in files and go to file](native-search.md), [conversation history](native-history.md), and [application logs and compaction settings](native-logs-and-conversation-settings.md).
- **Unsolved:** accessibility. GPUI draws to a canvas, so screen readers, find in page and browser translation do not work. Fixing this probably depends on GPUI.
