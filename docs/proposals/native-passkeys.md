# Adding a passkey (GPUI client)

**Status:** Deferred: the user wants alternatives looked into before any of this is built · **Labels:** feature, access, native, desktop-gpui

> The GPUI client (`packages/desktop-gpui`) lists and removes passkeys but cannot add one. This records what is known and the options, so the work can start from here.

## Problem

Someone who uses only the native client has to find the web app at Nerve's public address to add a passkey.

## Current state

- A passkey belongs to the host of `network.publicUrl` (`workbench-server/src/domains/access/passkey-service.ts`), so a browser can only create it on that origin. Without a public URL the daemon refuses.
- `POST /api/access/setup-code` (local only) issues the code for the first passkey; without one, pairing is refused. `POST /api/access/pairing-codes` issues a single-use browser pairing code. The web accepts either typed or from `#pair=<code>`.
- Native: `settings/remote/page.rs` lists and removes passkeys, updates on `access.passkeys_changed`, and tells the user to add one in a web browser.
- WebKitGTK has no WebAuthn, so an embedded web view cannot do this on Linux.

## Options

| Option                       | What the user does                                                                                  | Known limits                                                                                                                 |
| ---------------------------- | --------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Open the browser             | Presses **Add passkey in browser**, signs in there with a code the app shows, then adds the passkey | Leaves the app; needs the web links of [native-web-only-surfaces.md](native-web-only-surfaces.md) to land on the right page  |
| Native security key          | Touches a USB key while the app asks for it                                                         | Not researched: crates, PIN entry, device permissions, and acceptance by the daemon's origin check                           |
| The platform's passkey store | Confirms in the system's dialog                                                                     | Not researched: availability on Linux; macOS and Windows tie apps to a domain, which a user's own public URL may not satisfy |
| Leave it to the web app      | As today                                                                                            | None                                                                                                                         |

Whatever is chosen, no code or token goes into a URL, a command line or a log.

## Before this starts

1. Research the two native options on Linux, macOS and Windows, and whether the daemon would accept such a passkey unchanged.
2. Decide between them and the browser with the user, then write the design here.
