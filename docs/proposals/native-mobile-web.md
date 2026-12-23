# Phone and touch support for the GPUI web client

**Status:** Built 2026-12-24, checked in an emulated phone browser, not yet on a real phone · **Labels:** feature, web, mobile, touch, native, nerve-gpui

> Makes the GPUI web client usable from a phone: touch gestures, a phone layout for remote access, and installing it on the home screen. No daemon or database change expected.

## Problem

The Svelte app has a phone layout and can be installed as an app. The GPUI web client, which is meant to replace it, has only the desktop layout. On a touchscreen its context menus cannot be opened, and text cannot be selected.

## Is it possible?

Yes. Zed's Delta, an agent app built with GPUI, [runs in phone browsers](https://delta.dev/docs/collaboration/delta-on-the-web) with a phone layout, bottom sheets, a composer that works with the on-screen keyboard, and installing from Safari on iPhone and Chrome on Android. GPUI's web backend has the parts this needs, and we use the same one. So there is no trial on a phone first: problems of single devices are fixed after building.

Known problems to deal with:

- **iPhone keyboard:** [zed#67721](https://github.com/zed-industries/zed/pull/67721) reports that the keyboard hides again right after a tap opens it. Neither our version (0.3.0) nor GPUI's main branch has that fix (2026-12-23). It is about 20 lines; if it happens to us, patch the crate until GPUI fixes it.
- **Uneven slow scrolling by finger:** [gpui#971](https://github.com/zed-industries/gpui/issues/971), open. Cosmetic.
- **Size:** see Risks.

## State before this work

Read from the source.

- **GPUI 0.3 on the web** (`gpui_platform_web`, `gpui/src/gestures.rs`) turns a tap into a click and a swipe into scrolling with momentum. It offers `LongPressEvent` (after 500 ms) and `TouchDragEvent` to elements that claim them. Tapping a text field opens the on-screen keyboard. Only one finger is tracked at a time.
- **Our code** handles neither event. Menus open on the right mouse button, and selection in `TextArea` and the transcript follows mouse drags.
- **Other platforms:** GPUI handles touch on iOS, but not on Linux, Windows or macOS.
- **Svelte phone layout** (`workbench-app/src/lib/app/shell/mobile/`): below 640 px, three root tabs (Inbox, Projects, Activity), each with its own stack of full-screen pages (`mobile-routes.ts`). Desktop-only areas show a page saying so. Its manifest is in `vite.config.ts`, its icons in `public/`.
- **Size:** the release build is about 14 MB with Brotli and over 90 MB unpacked, growing (2026-12-23). About 20 MB of that is debug names, which browsers do not need.
- **Installing:** `nerve-web` has no manifest or icons. `nerve-web-serve` puts everything but `index.html` in a directory named after its contents.

## Goals

1. Everything in the phone layout can be done by touch alone.
2. From a phone, the user can follow a run, answer approvals and questions, and send a prompt.
3. The client can be installed and opens without browser controls.

## Non-goals

- Matching the desktop client on a phone.
- Native iOS or Android apps, and touch in the desktop client.
- Offline use: the client needs the server.
- Push notifications. The Svelte app has them, so they are needed before it is removed; they get their own proposal.
- Pinch zoom, except where GPUI already provides it.

## Design

### Touch gestures

| Gesture                            | Result                                                                    |
| ---------------------------------- | ------------------------------------------------------------------------- |
| Tap, swipe                         | Click and scroll, as GPUI does now                                        |
| Long press on an item or message   | Opens its context menu; for a message it includes Select text             |
| Select text, then long press       | Selects the word; dragging extends it; lifting the finger opens the menu  |
| Long press on text in a text field | Selects the word and opens the editing menu; in an empty field, for Paste |
| Tap outside                        | Closes the menu; a second tap clears the selection                        |

- **One helper in `nerve-ui`** opens a menu from a right-click or a long press. Every existing right-click handler moves to it, so no view handles touch by itself.
- **Selection** reuses the controllers in `TextArea` and `views/transcript/select/`; a long press feeds them like a double click followed by a drag. Dragging near an edge scrolls, as with the mouse. Draggable selection handles are left out at first.
- **Hover:** anything shown only on hover needs another way to reach it on touch.
- The editing menu and selection in tool cards come from [native-keyboard-and-composer.md](native-keyboard-and-composer.md).

### Phone layout

The agreed design is the clickable wireframe [`packages/nerve-gpui/docs/mobile-wireframe.html`](../../packages/nerve-gpui/docs/mobile-wireframe.html). Its transcript is a stand-in; everything else shows the intended layout and behaviour.

- Used below 640 px window width, like the Svelte app, and in browser windows lower than 480 px, so that a phone held sideways keeps it.
- **Shared with the desktop:** models, the transcript with its tool cards and markdown, prompt editing, and the contents of menus and pickers. The transcript is made to fit narrow widths, not written twice.
- **New for phones:** the shell with its page stack, page header, tab bar, list row, bottom sheet and answer panel. A menu or picker opens as a bottom sheet on a phone, so its entries are defined once.
- **Two tabs:** Inbox (Needs you, Running including launches, Recent) and Projects. There is no Activity tab.
- **Server switcher** in the header of both tabs. One server is connected at a time; it uses the per-server credentials the connect page already keeps.
- **Chat header** is one row: back, title with project and branch, a button with the number of changed files, and the menu. That button opens a page with Changes, Files and Pull requests; the transcript has no tabs above it and no review card.
- **Shape:** the desktop's corner radii (`nerve_ui::style::radius`): `MD` for controls, `LG` for cards and sheets. No pills or round buttons; they are Material's look, not Nerve's.
- **Composer:** the full-width bottom of the screen, not a floating card. It is one line until focused, then it shows model and settings. Enter starts a new line. There is no Attach button on a phone. While dictating, the toolbar becomes Cancel, a waveform and Done; a browser records through Web Audio (`voice/browser.rs`) and needs HTTPS or localhost for the microphone. While a run is active, a line above it says what is running and opens the agents and commands.
- **Answer panel:** a question, approval or plan review replaces the composer. It can be folded to one line to read the transcript. Questions are answered one at a time, with full-width options.
- **Pages:** project, chat, changes with diffs, files (read only), pull requests, plan, launch output, and a short Settings. Areas the phone does not offer show a page saying so, as in the Svelte app.
- The browser's Back button and gesture close a sheet or go back one page. Scroll position and drafts survive.
- Density follows the desktop client, not Material: full-width rows are 34 px high, buttons that stand alone 38 to 42 px. Hierarchy comes from background colour, not from space or lines.

### Screen edges and the on-screen keyboard

GPUI reports both. When the keyboard opens, the canvas keeps its size and `window.fully_visible_bounds()` shrinks to the part that is neither under the keyboard nor in a safe area; GPUI redraws when that changes. In a browser the keyboard shows only in `visual_viewport_bounds()`; `insets().ime` stays empty. `window.insets().safe_area` gives the safe areas alone.

- **Page:** `nerve-web/index.html` adds `viewport-fit=cover`. Without it browsers report no safe areas.
- **One owner:** the phone shell reads the bounds once per frame and lays out header, page and composer inside them. Pages never add their own padding for edges or keyboard.
- **Backgrounds** still reach the screen edges: the header's behind the status bar, the composer's behind the home indicator.
- **Keyboard open:** the composer or answer panel sits directly on the keyboard, without the home indicator's padding. The tab bar is hidden. The transcript gets shorter and keeps following if it was at the end; otherwise its reading position stays.
- **Little height left** (landscape, or a long question): the answer panel scrolls inside itself, and its focused field and buttons stay visible.
- **Overlays:** sheets, dialogs and menus use the same bounds. `modal.rs`, `select.rs` and others in `nerve-ui` and `nerve-app` use `viewport_size()` today, which ignores the keyboard.
- **Opening the keyboard:** GPUI does this when a text field gains focus or is tapped again. Because of that, opening a conversation must not focus the composer.
- **Keeping it open:** Send, Attach and the model picker do not take the focus from the text field.
- **A question or approval arriving while typing** shows as one line above the composer. It replaces the composer only when tapped or once the keyboard is closed; the draft is kept.
- **Not covered:** floating and split keyboards take no space from the page, so they can cover the composer; the user can move them.

### Installing

- `nerve-web` gains a manifest (`display: standalone`) and the existing Nerve icons, served by `nerve-web-serve` from fixed paths, since an installed app keeps referring to them.
- No service worker: without offline use or push, nothing needs one.
- Updates: `index.html` is always asked for again, and the rest lives in a directory named after its contents, so every start runs the current build. An app that stays open compares builds when it is shown again and every 30 minutes, and offers to reload.
- Installing needs HTTPS, which `nerve-web-serve --tailscale` provides.
- On iOS an installed app may not share storage with Safari. The phone then has to be paired again after installing, so the connect page should say to install first.

## What was built

| Part                                               | Where                                                                                  |
| -------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Whether it is a phone, visible part, sheets, sizes | `nerve-ui/src/phone.rs`                                                                |
| Long press for menus and selection                 | `nerve-ui/src/touch.rs`, `views/transcript/select/touch.rs`                            |
| Header, page and dock; page stack and Back         | `shell/workspace/phone.rs`, `shell/workspace/phone/nav.rs`                             |
| Inbox, Projects, Settings                          | `views/phone/`                                                                         |
| Answer panel                                       | `views/transcript/answer.rs`; what each request shows is in `tools/interactive.rs`     |
| Known servers and switching                        | `nerve-app/src/servers.rs`                                                             |
| Manifest and icons                                 | `nerve-web/manifest.webmanifest`, copied with the Svelte app's icons by `build-web.ts` |

Left out: the notice for areas a phone does not offer (its pages do not link to any), and draggable selection handles. `wasm-opt` was tried and dropped: it took 11 minutes and made the compressed download larger.

## Contract additions

None expected.

## Work breakdown

Built in one pull request together with steps 3–5 of [native-keyboard-and-composer.md](native-keyboard-and-composer.md), which come first; one commit or more per step.

1. **Smaller download:** drop the debug names from the release build and try `wasm-opt`.
2. **Touch gestures:** the menu helper, then selection in text fields and the transcript.
3. **Phone shell:** screen edges, keyboard, page stack, Back and sheets.
4. **Phone layout:** Inbox, Projects, chat with composer and answer panel, server switcher; then changes, files, pull requests, launches and settings.
5. **Installing.**
6. **Use it on real phones** and fix what is found.

## Acceptance

- On an Android phone and an iPhone, over Tailscale: install, pair, open a conversation, approve a tool call, answer a question, send a prompt and watch the answer stream, without a mouse or hardware keyboard.
- With the keyboard open, the text field, its caret and Send are visible, in the browser and installed, on both phones. Closing the keyboard leaves no gap.
- Nothing is under the notch, rounded corners or home indicator, in both orientations.
- A long press opens the right menu everywhere a right-click does in the phone layout.
- After Select text, a word in a reply and in a command's output can be selected, extended and copied by finger.
- Right-click, mouse selection and the desktop layout behave as before.

## Risks

- **Size and memory.** Phones have less memory for a page than computers, and iPhones close pages that use too much. Delta fits in 23 MB by its authors' figure; ours is larger unpacked. If phones close the page, features a phone does not offer are left out of its build.
- **GPUI's web platform is young.** Its phone keyboard code changed as late as November 2026, so expect fixes and updates.
- **Accessibility:** GPUI draws to a canvas, so phone screen readers do not work; see [native-web-client.md](native-web-client.md#replacing-the-svelte-app).

## Open questions

1. **Which phones must work?** **Recommendation:** current Chrome on Android and Safari on iOS.
2. **Are push notifications needed in the first phone version?** They are most of the value of approving from a phone, but need a service worker. **Recommendation:** right after installing works, in their own proposal.
