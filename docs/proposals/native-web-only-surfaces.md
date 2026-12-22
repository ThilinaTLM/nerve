# Web-only surfaces in the GPUI client

**Status:** Proposed · **Labels:** feature, extensions, access, native, desktop-gpui

> Three things the native client leaves to the web app. Extension pages, panels and previews open in the user's browser at the right place; adding a passkey does too; the report after a storage upgrade becomes plain native UI. No embedded webview. No daemon or database change.

## Problem

In the GPUI client an extension's pages are listed as "available in the web app" with no way to get there, its panels and previews do not appear at all, passkeys can be listed and removed but not added, and a storage upgrade that set conversations aside says nothing.

## Current state

**Extension UI**

- Extensions ship built web files for previews, pages and panels. The web shows each in a sandboxed `iframe` with a `postMessage` bridge (`workbench-app/src/lib/features/extension-ui/`, contracts in `ui-bridge.ts`). The daemon serves them with a strict content security policy (`adapters/http/routes/extension-frame-routes.ts`); see [Extension platform](../architecture/extension-platform.md#ui-contributions).
- `extensions.ui.contributions` lists them per project; the native export has it, and `settings/extensions/page.rs` lists only the pages.
- There is no separate "extension settings page" frame: settings fields are already native, and the frames are pages, panels and previews.

**Passkeys**

- A passkey belongs to the host of `network.publicUrl` (`domains/access/passkey-service.ts`), so it can only be created by a browser showing that origin. Without a public URL the daemon refuses.
- `POST /api/access/pairing-codes` issues a single-use browser pairing code (30–300 s); `POST /api/access/setup-code` (local only) issues the code for the first passkey, without which pairing is refused. The web accepts either from `#pair=<code>`.
- `settings/remote/page.rs` lists and removes passkeys and already creates phone pairing codes.
- The web has no links to a settings page, extension page or file: the only path it reads is `/settings` (`app/providers/WorkbenchProvider.svelte`).

**Upgrade report**

- `GET /api/storage/upgrade-reports` and `POST …/{step}/dismiss`; schema in `contracts/src/domains/status/upgrade-report.ts`, not in the native export.
- Web: `features/storage-upgrade/` (bell entry, details dialog, wording in `upgrade-report-summary.ts`, with tests).
- Native: nothing.

## Goals

1. From the native client, reach any extension page, panel or preview in one action.
2. Add a passkey without hunting for the web app or typing its address.
3. Never put the daemon token in a URL, a command line or a page.
4. Show what a storage upgrade could not convert, with the web's wording, until dismissed.

## Non-goals

- Running extension frames inside the native window.
- Creating passkeys natively (security keys or a platform authenticator).
- Using a browser against a remote daemon the native client cannot reach itself.

## Design

### Browser or embedded webview

|          | Browser                  | Embedded webview                                                                     |
| -------- | ------------------------ | ------------------------------------------------------------------------------------ |
| Linux    | works on Wayland and X11 | `wry`'s child webview is X11 only; `gpui-webview` states that Wayland is unsupported |
| Passkeys | full support             | WebKitGTK has no WebAuthn                                                            |
| Bridge   | the web app's, unchanged | a second host implementation in Rust, or the whole web app inside the view           |
| Look     | leaves the app           | in the app, but drawn above native menus and dialogs                                 |
| Cost     | links and sign-in        | new system libraries and a second rendering engine to secure                         |

**Recommended: the browser.** An embedded view cannot serve the main platform (Wayland) or passkeys. Candidates checked, December 2026: `wry` 0.58 (Apache-2.0 or MIT, maintained), `gpui-webview` 1.1 (Apache-2.0, maintained; built on `gpui-kit`, compatibility with this client not verified), `cef` 158 (Apache-2.0 or MIT; adds Chromium's size). None is recommended.

What the user gives up: a frame that inserts text into the chat, starts a conversation or opens a file does so in the browser's window. The native client sees the conversation and file changes, not the inserted draft.

### Opening the web app

- Native builds a URL on the daemon it is connected to and hands it to the system browser (`cx.open_url`).
- **Deep links (web change):** the web reads `#open=` with a settings page, or an extension page, panel or preview with its project and file, opens it after sign-in and removes it from the address. Unknown or stale targets open the workbench with a message.
- Where they appear: Settings › Extensions page rows; the new-tab menu (pages and panels); a file tab whose type has an extension preview gets "Open in ‹preview› (browser)". All say that they open in the browser.

### Signing the browser in

A browser already paired needs nothing. For a new one, native does not put a code in the link: the web shows its pairing screen, and native offers **Show a sign-in code**, which creates a single-use browser code, shows it with a copy button and a countdown, and discards it from view when used or expired. The user types it once per browser. Nothing secret reaches the browser history or the process list. Each browser appears under Devices and can be revoked.

### Adding a passkey

Remote access gets **Add passkey in browser**:

- With a public URL and at least one passkey: open `<publicUrl>` at the Devices settings. The user signs in with a passkey or the shown code, then adds one.
- With a public URL and none yet: the dialog shows a setup code instead; the web's first-passkey screen asks for it.
- Without a public URL: the button is replaced by one line saying a public URL is needed. The list updates from `access.passkeys_changed`, as it does now.

### Storage upgrade report

Native UI. After connecting, read the reports once. A bell entry ("Upgrade finished" or "Upgrade finished with issues") opens a dialog with the set-aside conversations and settings files grouped by reason, the adjustments, and **Dismiss notice**. Instead of only copying the quarantine folder path, **Open folder** opens it in the file manager when the daemon is local; Copy path remains. Wording and grouping are a port of `upgrade-report-summary.ts` with its tests.

## Contract additions

Export only: `upgradeReportListSchema`. The upgrade, pairing and setup-code routes are plain HTTP, added to `nerve-client/src/http.rs`.

## Work breakdown

1. **Upgrade report:** export, client calls, bell entry and dialog.
2. **Passkeys:** the button, codes and dialog. Opens the site root until step 3.
3. **Web deep links**, with tests in the web app.
4. **Extension links** in the native client, and the sign-in code offer beside them.

## Acceptance

- An upgraded home with set-aside items shows the same groups and counts in both clients; dismissing in one hides it in the other after reload.
- From native, each contribution of a test extension opens in a signed-in browser at that page, panel or file.
- A new browser signs in with the shown code; no URL, log or process argument contains a code or token.
- With a public URL, a passkey added in the browser appears in the native list.

## Open questions

- **Sign-in convenience.** The code could ride in the link (`#pair=`), signing a new browser in with one click. It would then be visible in the process list to other users of the machine and could be left in history. **Recommendation:** show the code.
- **The web change for deep links.** Without it, "open in browser" lands on the workbench and the user finds the page. **Recommendation:** make the change.
- **Are extension panels and previews used enough to matter?** Pages alone are cheaper (step 4 shrinks). **Recommendation:** all three, since the link is the same mechanism.
