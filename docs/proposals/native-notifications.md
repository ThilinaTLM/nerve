# Native notifications (GPUI client)

**Status:** Built on Linux (macOS and Windows: notifications cannot post as shipped and there is no app-icon count, see [native-platforms.md](native-platforms.md)) · **Labels:** feature, notifications, native, desktop-gpui

> Tell the user when an agent needs them or finishes while they are not looking: system notifications, sounds, a count on the app icon, and profile updates in the bell. Ports the web's delivery policy. No daemon or database change.

## Problem

The GPUI client (`packages/desktop-gpui`) shows waiting work only inside its window, in the bell and its island. With the window behind another one, an agent can wait for an approval for hours unnoticed.

## Current state

As before this work, unless noted. Built: delivery, system notifications, sounds, the Linux app-icon count and profile updates in the bell. Delivery lives in `packages/desktop-gpui/crates/nerve-app/src/attention/` (`policy`, `delivery`, `system`, `sounds`; `profiles` and `profile_diff` for the bell), with the review dialog in `views/profile_review.rs`; its models are owned by the `Hub`. A daemon drops a client's presence report with its connection, at the latest about 100 s after a suspended client goes silent (protocol heartbeat), as for the web.

- **Policy, web** (`packages/workbench-app/src/lib/application/`), with tests to port:
  - `packages/contracts/src/domains/core/attention.ts`: which conversation changes deserve attention (input needed, finished, failed, interrupted), shared with the daemon.
  - `activity/conversation-attention.ts` (and `.svelte.ts`): quiet baseline on load and reconnect, unseen results, no announcement after the user's own Stop, what counts as viewing, the badge count (conversations waiting for input).
  - `notifications/attention-policy.ts`: watching, elsewhere or away (unfocused, or no input for 60 s); one sound per 4 s; one-hour mute.
  - `notifications/attention-delivery.svelte.ts` (the most urgent event in a 100 ms window picks the sound) and `presence-reporter.ts`.
  - `notifications/state/notification-sounds.ts` and twelve MP3s in `workbench-app/public/sounds/`.
  - Sub-agents notify only when they need input. See [Conversation state and attention](../architecture/conversation-state-and-attention.md#presence-delivery-and-surfaces).
- **Electron** (`packages/desktop-shell/src/`): `ipc/notifications-ipc.ts` (notification; a click only shows the window; `app.setBadgeCount`), `tray/tray.ts` (Show, Hide, daemon target, Restart daemon, Open in browser, Restart UI, Quit), and `app/desktop-runtime.ts` (`closeWindowOrQuit` hides the window when `desktop.closeToTray` is on; the owned daemon keeps running).
- **Daemon:** `access.presence.report` (`contracts/src/domains/access/push.ts`) tells `push-service.ts` whether to push to paired phones. It pushes only when no connected client is active or muted. `desktop.closeToTray` (default off) and `notifications` are user settings.
- **Native export:** `settings.update` and the conversation summaries are there; `access.presence.report` is not.
- **GPUI client:**
  - `hub.rs` loads every project's conversations and applies `conversation.changed`, so all the input the policy needs is already in the app. `conversation_list.rs` tracks unseen results.
  - `attention/` holds the bell list and the island, which announces new input requests and finished long-running work.
  - Settings › Notifications (`settings/notifications_page.rs`) saves the real settings but says this app does not act on them. It has no test button or preview. Appearance leaves out close to tray.
  - `rodio` and `symphonia` play media already. `main.rs` quits when the last window closes and creates the `Hub` inside the window.
  - `desktop_identity.rs` registers the app id `dev.nerve.gpui` and a desktop entry.
- **Platform support:** GPUI 0.3 posts system notifications and reports clicks on Linux (`notify-rust`), macOS (`UNUserNotificationCenter`, only inside an app bundle) and Windows (only with an app identity, which the client does not set). Its Linux code cannot replace or withdraw a notification. It has no tray or badge API, cannot hide a window on Linux, and ignores app activation there.

## Goals

1. A system notification and a sound, by the web's rules, when the user is away.
2. Clicking a notification shows the app and opens the conversation or sub-agent that raised it.
3. The app icon shows how many conversations wait for input.
4. A conversation whose agent profile has changed since it was applied says so in the bell.
5. Every control on the Notifications page works, including sound previews and a test.

## Non-goals

- **A tray icon or background mode** (decided December 2026). Closing the window quits the app and stops the daemon it started; alerts run only while the window is open. The Electron app keeps its tray and `desktop.closeToTray`; this client does not offer that setting.
- Web Push and phones: the daemon does this already.
- Starting at login.
- Do-not-disturb schedules, per-project rules, custom sound files.
- Deduplicating alerts between two desktop clients (see Open questions).

## Design

### Delivery

A Rust port of the edge tracker, presence classification and delivery decision, owned by the `Hub`. List loads and reconnects only set the baseline. The web's tests come with it.

- **Watching** (focused, recent input, that conversation in the active tab): nothing.
- **Elsewhere:** a sound only. Input requests already arrive on the island; finished and failed work shows as the unseen mark and in the bell.
- **Away:** a sound and a system notification.
- **Muted:** nothing. The bell gains the web's "mute for one hour", for this app only.
- **Presence** is reported to the daemon on change, on a 5 s idle check and after reconnecting, so a phone is not pushed while the user is here. The existing policy does nothing more: two open desktop clients can both alert.

**No toasts.** The web and Electron show a pop-up when the user is elsewhere in the app, and when system notifications are off. Native keeps its current rule: the island announces what needs input, everything else is on the page, in the status bar or in the bell. A second pop-up surface would repeat these.

### System notifications

- Title and body as on the web: what happened, then project and conversation.
- Tag per conversation. Answering a request or opening the conversation withdraws its notification where the platform can.
- **Linux:** a small notifier that talks to the notification service over D-Bus (`zbus`, already in the build through GPUI) instead of GPUI's call, to replace and withdraw by conversation, set urgency and name the desktop entry so the right icon shows. macOS and Windows use GPUI's API.
- A click opens the target through `Hub::open_agent`, switching project, and raises the window. On Wayland the compositor may only mark the window as wanting attention, because GPUI cannot pass the notification's activation token. Not verified.

### Sounds

The web's twelve files are compiled into the binary and played with `rodio` on the default output. Read aloud plays through `nerve-app/src/audio.rs` (`AudioOutput`), which opens its own output per reading, so neither blocks the other. The Settings tone list gets the web's Play button on each entry (a small addition to `nerve-ui`'s `Select`).

### Count on the app icon

| Platform | How                                                     | Where it does not show               |
| -------- | ------------------------------------------------------- | ------------------------------------ |
| Linux    | `com.canonical.Unity.LauncherEntry` signal over `zbus`  | Plain GNOME without a dock extension |
| macOS    | dock tile badge (`objc2-app-kit`)                       | —                                    |
| Windows  | taskbar overlay icon (`windows` crate, `ITaskbarList3`) | —                                    |

The count is the top-level conversations of every project that wait for input, muted or not. It is cleared when the app quits, and while the daemon is away or the lists are not all loaded.

### Profile updates in the bell

A conversation keeps the copy of the agent profile that was applied to it. When the profile has changed since, the bell lists it; there is no notice in the conversation or the composer (decided December 2026, unlike the web's `ProfileUpdateNotice.svelte`).

- **When:** a conversation with an applied profile opens, and on `agentConfiguration.changed` for the open conversations, the client requests a preview (`conversation.previewAgentProfile`). A different digest adds one entry per conversation; an equal one removes it, and so does a profile that cannot be applied now (such as one waiting for review). The daemon does not watch files: a hand-edited profile counts once it is saved in Settings, reloaded or the daemon restarts, as in the web. Requests go one conversation at a time. No sound, system notification or island announcement: nothing is waiting for the user.
- **Entry:** which profile changed and in which conversation, with **Review**. It is not counted as needing the user.
- **Review** opens a dialog with the changed fields, unchanged requirements and the target definition. **Apply** sends `conversation.setAgentProfile` with `reapply` and keeps the conversation's own choices. If the daemon asks for a refresh, the dialog shows the new preview and applies nothing. A configuration change while the dialog is open disables Apply until reviewed again. A running conversation can be applied too, as in the web: the daemon accepts it and later model requests use it.
- Sub-agents have no entry. The web's `profile-transition-diff.ts` and `profile-review-requests.ts` are ported with their tests.

## Contract additions

Export only, in `packages/contracts/scripts/export-native-client-schema.ts`: the `access.presence.report` operation.

## Work breakdown

1. **Delivery:** policy port with tests, sounds, mute, presence report. Test notification and previews on the Notifications page.
2. **System notifications:** Linux notifier, click to open, then the page's note is removed.
3. **App-icon count**, per platform.
4. **Profile updates in the bell.**

Steps 1–3 are Linux first; macOS and Windows parts follow where the native client is built and packaged.

## Acceptance

- With the window unfocused, an approval raises one notification and one sound; clicking it opens that conversation. With the conversation in view, neither happens.
- A sub-agent's question notifies; its completion does not. Stop raises nothing. Restarting the daemon raises nothing.
- The count matches the conversations waiting for input and clears at zero.
- Editing a profile file adds one bell entry for each open conversation that uses it, once the daemon has read the file; applying the update, or undoing the edit, removes it.

## Open questions

- **Two clients open** (native and web or Electron) can alert twice. Fixing it needs the daemon to choose one client. **Recommendation:** accept it, as web windows do today.
- **Finished or failed while elsewhere in the app:** sound and unseen mark only, or also an island announcement? **Recommendation:** sound only; add the announcement if users miss results.
