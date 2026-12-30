---
title: Phone and remote access
description: Use Nerve from your phone with direct access, private Tailscale access or on your local network, pair devices, and get Web Push notifications.
sidebar:
  order: 2
---

Remote access is off until you turn it on in **Settings → Remote access** on the computer running Nerve. There you choose one way for devices to connect. Changes apply at once, and each device pairs once and can be revoked.

| Method                                             | Works from        | Web browser | Android app | Desktop app | Needs                                          |
| -------------------------------------------------- | ----------------- | ----------- | ----------- | ----------- | ---------------------------------------------- |
| [Same network](#on-the-same-network) (default)     | Your home network | Yes         | Yes         | Yes         | Nerve's certificate, installed once per device |
| [Direct (iroh)](#direct-access-for-the-nerve-apps) | Anywhere          | No          | Yes         | Yes         | Nothing                                        |
| [Tailscale](#private-access-with-tailscale)        | Anywhere          | Yes         | Yes         | Yes         | Tailscale on the computer and on each device   |

Choosing another method disconnects the devices of the previous one. Devices paired with **Direct (iroh)** work only with that method, and connect again when you choose it again.

## What the phone shows

The phone layout is for keeping work moving, not configuring Nerve. It has two tabs (Inbox and Projects) and, inside a project, conversations, Git changes, pull requests, issues, launches, files, and notes. Providers, agents, tools, extensions, and project settings are desktop-only. The phone's **Settings** screen has sign out (which revokes this device), **Devices**, **Notifications**, dictation, read aloud and the theme.

<!-- screenshot: mobile-settings -->

## Direct access for the Nerve apps

The Android and desktop apps can connect to your computer from any network, without Tailscale, an account or an open port. It uses [iroh](https://www.iroh.computer/), an open-source library. Browsers can't use it.

1. In Nerve on your computer, open **Settings → Remote access**, turn on **Allow remote access** and choose **Direct (iroh)**.
2. On the phone, open the Nerve app and choose **Scan QR code**. Use the app's scanner: the phone's camera app can't open this address. For another computer, see [Connect to a remote daemon](/operations/remote-daemon/).

Traffic is encrypted between the app and your computer. The two connect directly when their networks allow it, and through a public relay otherwise. The relay sees both IP addresses and how much data passes, never the content. Public relays limit the speed, so large files can be slow on some networks.

Only paired apps can connect, except while a pairing code is waiting to be used. Revoke a device in **Settings → Remote access → Devices** to shut it out.

To use [your own relay](https://docs.iroh.computer/iroh-services/relays/self-hosted), add its address to the settings already in `config/daemon.json` in Nerve's home and restart Nerve:

```json
{
  "network": {
    "remoteAccess": {
      "enabled": true,
      "method": "iroh",
      "iroh": { "relayUrl": "https://relay.example.org" }
    }
  }
}
```

## On the same network

Turn on **Allow remote access** and keep **Same network**. Nerve then listens on port 3748 of every network the computer is on, over HTTPS with its own certificate. To pair a phone:

1. Under **Connect a device**, set **Certificate** to **First time** and scan the QR code with the phone's camera. The page it opens installs Nerve's certificate and then pairs the browser.
2. For the Android app, install the certificate the same way, then scan a new code with the app, with **Certificate** set to **Installed**.

Anyone on the network can reach the port, but only paired devices get in. Over plain HTTP the port offers the certificate and nothing else. Your firewall may ask to allow the connection.

A server without a screen can listen on the network at every start instead: see [Hosted server](/operations/hosted-server/) and the [`--allow-remote` and `--mobile-https` flags](/reference/cli-environment/).

## Trust the local CA

Nerve creates a stable local CA and host-aware leaf certificate under `<NERVE_HOME>/tls`. On POSIX systems the directory/key use restrictive modes, but Windows authorization relies on ACLs rather than POSIX mode bits.

Install the CA only on devices you control and verify the source device. Leaf certificates rotate when host names/addresses change while the CA remains reusable.

## Pairing

Every phone or browser gets its own revocable **device credential**; the daemon token is never put in a URL or QR code. To add a device, open **Settings → Remote access** on a signed-in client (or run `npx @nervekit/server@latest pair` on the host) to get a one-time code. It is shown as text beside the server address and as a QR code whose URL carries the code in the fragment: `https://<lan-ip>:3748/#pair=ABCD-EFGH`. If the host is on more than one network (home router, Tailscale, a VPN), the page lets you choose which address the QR code uses and remembers your choice; `npx @nervekit/server@latest pair` prints all of them. Container and VM bridges are never offered. A network you join later is offered within a few seconds. A code is single use, lasts five minutes (two from the command line), is invalidated after five wrong guesses, and is redeemed only over HTTPS (or on the host itself). Redeeming fails over plain HTTP from the LAN; use the HTTPS address.

The phone must trust the local CA before the HTTPS link works. For a phone that does not trust it yet, set **Certificate** to **First time**: the QR code then opens the HTTP bootstrap page `http://<lan-ip>:3748/mobile-setup#pair=ABCD-EFGH`, which installs the CA and then pairs. The page holds no secret, stays on the network you opened it through, and copies any `#pair=` fragment onto its "Open secure Nerve" link. Devices expire 180 days after pairing, or after 30 days without use, and must then be paired again. Revoke a device from **Settings → Remote access → Devices**; its open connections are closed immediately.

The daemon token works only on the daemon's own machine. Old `?token=` links and `Authorization: Bearer <daemon-token>` calls from other devices no longer work: pair the device or script to get its own credential.

The daemon also checks the `Host` header on every request and WebSocket upgrade (protection against DNS rebinding). Loopback names, the bound address, this machine's addresses while **Same network** is on and the `network.publicUrl` host are accepted. To reach Nerve through another DNS name, list it in `NERVE_ALLOWED_HOSTS` (comma separated); other hosts get `421`.

:::danger[A pairing QR is a short-lived credential]
Do not share a pairing QR or code in screenshots, issue reports or chat while it is valid. A used or expired code is inert. Self-signed HTTPS protects transport on a trusted LAN; it does not make public Internet exposure safe.
:::

Use firewall rules and a trusted network. Turn off remote access when it is no longer needed.

## Private access with Tailscale

<!-- screenshot: remote-tailscale -->

To use Nerve from your phone away from home, choose **Tailscale** in **Settings → Remote access**. Nerve serves itself through [Tailscale Serve](https://tailscale.com/kb/1312/serve) at `https://<machine>.<tailnet>.ts.net`, reachable only from devices on your tailnet. The certificate is a normal trusted one, so the phone needs no CA install, and Nerve itself keeps listening only on this computer.

You need Tailscale installed and signed in on the computer and the phone, with MagicDNS on. The first time, Nerve may ask you to:

- **Enable Serve for your tailnet.** Nerve shows a link to approve it, then **Try again**.
- **Allow Serve without sudo (Linux).** Run `sudo tailscale set --operator=$USER` once, then **Try again**. Nerve never runs `sudo` itself.

The first connection waits for Tailscale to issue the certificate (up to a minute, once). Once it is ready, the page shows a QR code: scan it with the phone's camera to open Nerve on the Tailscale address and pair in one step. The code works once and lasts five minutes; **New code** makes another. Being on the tailnet grants nothing by itself; every phone still pairs and can be revoked.

Port 443 gives an address without a port number. If another service already uses it on Tailscale, Nerve leaves it alone and asks you to pick 8443 or 10000. Nerve only ever removes its own Serve entry, and refuses to run if Tailscale Funnel would make that entry public. Turning it off, choosing another method, or quitting Nerve removes the entry and disconnects phones using it immediately. While it runs, Nerve checks once a minute that the entry is still its own and not public, and stops serving if it is not.

## Notifications on your phone

On a paired phone, open the phone's **Settings**, find **Notifications on this phone** and turn it on. Nerve then notifies the phone when a conversation needs you, fails, is interrupted or finishes, the same events the desktop notifies about. It stays quiet while you are using Nerve on any device, or while notifications are muted. Notifications contain the conversation and project name only, never transcript content.

On iPhone, add Nerve to the Home Screen first and open it from there; Safari only delivers notifications to installed web apps. Use **Send test notification** to check delivery. Revoking the phone in **Settings → Remote access → Devices** stops its notifications.

## Next steps

- [Security model](/operations/security/)
- [Connectivity troubleshooting](/troubleshooting/connectivity/)
