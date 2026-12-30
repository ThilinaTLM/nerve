---
status: active
area: access, native, android
---

# Direct access over iroh

The desktop and Android apps reach a Nerve server from other networks over iroh, without Tailscale. It works and is off by default; `docs/architecture/access.md` describes it. This lists what is left before it can be recommended to everyone.

## Decisions

- **One of three methods, one at a time** (user, 2026-12-30): same network (the default), iroh or Tailscale, behind one switch that is off by default.
- **Desktop and Android only** (user, 2026-12-30). A browser would always go through a relay, and whoever hosts its page would control the keys.
- **The public relays for now** (user, 2026-12-30). Revisit before direct access is promoted to everyone: they are rate limited and promise no uptime. A relay of Nerve's own would cost a server and show Nerve its users' IP addresses.

## Findings

- The public relays throttled an Android emulator while the app loaded (2026-12-30). iroh's makers do not recommend them for production.

## Tasks

- [ ] A pass on a real phone. Done when: pairing by scanning, a long conversation, switching between Wi-Fi and mobile data, and an hour in the background were tried, and the problems are listed here.
- [ ] Say on the settings page whether an app is connected directly or through a relay. Done when: a slow connection can be explained from the page.
- [ ] The Windows and macOS apps. Done when: one of each connected to a server on another network.
