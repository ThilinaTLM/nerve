---
status: ready
area: web, mobile, native
---

# What is left for the GPUI web client

The GPUI client runs in the browser, with a phone layout, and is packed as `@nervekit/web`. This lists what nobody checked and what a browser build still lacks. How it works is in the [client README](../crates/nerve-app/README.md).

## Current state

- The layout was checked in an emulated phone browser, and an earlier build was tried on an Android phone.
- Push notifications, alerts while the page is open, alert sounds and read aloud are built, but not tried on real browsers and phones.
- `@nervekit/web` is not on npm yet (checked 2026-12-27). It is Linux only.

Known risks: an iPhone may hide the keyboard right after a tap opens it ([zed#67721](https://github.com/zed-industries/zed/pull/67721)), and may close a page that uses too much memory. The client is single-threaded in a browser, so background work can stall it.

## Tasks

**Check browsers**

- [ ] Firefox and Safari: open a conversation, send a message, see the answer stream, reload, and see the same transcript. Restarting the daemon reconnects without a reload.
- [ ] Typing with an IME, copy and paste, and text selection.
- [ ] For a long conversation, measure download size, time to first frame, draw time while streaming, longest stall, and memory after an hour.
- [ ] Push notifications, alerts while the page is open, alert sounds and read aloud.

**Check real phones** (Chrome on Android and Safari on iOS, over Tailscale; needs a person with each phone)

- [ ] Install, pair, open a conversation, approve a tool call, answer a question, review a plan, send a prompt and watch the answer stream.
- [ ] With the keyboard open, the text field, its caret and Send stay visible, in the browser and installed. Closing it leaves no gap.
- [ ] Nothing is under the notch, rounded corners or home indicator, in both orientations.
- [ ] Select, extend and copy text by finger, in a reply and in a command's output.
- [ ] Push notifications, alert sounds and read aloud.

**Build what a browser lacks**

- [ ] PDF previews, and audio and video players (`crates/nerve-app/src/capabilities.rs`, `src/unavailable/`).
- [ ] Draggable selection handles on touch.
- [ ] Attach files by dropping them on the page. GPUI gets no event for a drop in a browser; the attach button and pasted images work.
- [ ] Screen readers, find in page and browser translation. They do not work, because GPUI draws to a canvas; a fix probably depends on GPUI.
