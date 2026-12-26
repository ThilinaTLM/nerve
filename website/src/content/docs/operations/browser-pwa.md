---
title: Browser and PWA use
description: Run the same Nerve workbench in a browser and understand what the PWA contains.
sidebar:
  order: 1
---

The workbench is a browser application served by the Nerve daemon. The desktop client is native; the same interface also runs in a browser (`npx @nervekit/web`) and can be installed as a Progressive Web App.

Installing the PWA caches the web interface; it does **not** install or host the daemon.

## Local browser development

From a source checkout, `cargo xtask web --slot 2` builds the browser client, serves it with that dev slot's daemon and prints a sign-in link.

## Mobile and responsive use

The UI switches to drawer-based compact navigation below 1024px and a phone layout below 640px. The phone layout focuses on work: conversations, Git changes, pull requests, launches, files, and notes, in three tabs (Inbox, Projects, Activity). Providers, agents, tools, extensions, and project settings stay on the desktop; links into them open an "Available on desktop" screen. The phone's own **Settings** screen offers sign out (which revokes that device), Devices, Notifications, theme, and the read-only status of private access.

An installed PWA can receive [Web Push notifications](/operations/lan-mobile/#notifications-on-your-phone) from the daemon when a conversation needs you, fails, is interrupted, or finishes. The service worker handles the push and opens the conversation when you tap it. To access it from another device, pair it through [Tailscale private access](/operations/lan-mobile/#private-access-with-tailscale), which needs no LAN binding, or let the daemon bind beyond loopback with explicit permission. Follow [LAN and mobile HTTPS](/operations/lan-mobile/) rather than exposing a development server casually.

## Next steps

- [LAN and mobile HTTPS](/operations/lan-mobile/)
- [Remote daemon mode](/operations/remote-daemon/)
