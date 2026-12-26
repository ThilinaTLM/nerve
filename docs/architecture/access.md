# Access and authentication

> Written for the TypeScript server. Paths now name the Rust file or crate that owns the subject; names of functions and types, and the statements about them, have not been checked against it.

The daemon exposes shell, tool and file access, so whoever authenticates owns the machine. Access control is single-owner: there are no users, roles or per-device scopes, and a paired device is the owner. It is access control, not sandboxing; [permissions](permissions.md) govern what agents may do once a client is in.

## Principals

Every HTTP request and WebSocket upgrade passes one resolver, [`AccessGate`](../../crates/nerve-server), so the two transports cannot diverge. It yields a `Principal`:

- **`local`**: proof of filesystem access to `secrets/daemon-token`. Accepted only from a loopback peer with a loopback `Host` and no forwarding headers (`ClientInfo.localEligible`). It is never placed in a URL, QR code or settings file. The desktop shell and the CLI use it implicitly (as a bearer or, from a loopback peer, a cookie). From anywhere else it is an invalid credential.
- **`device`**: a per-device credential (`nd_…`) minted by pairing, sent as a bearer (native clients) or an HttpOnly session cookie (browsers).

Gate rule order: browser isolation (cross-site requests without a web origin are refused) → local token from this machine → failure throttle → other credentials. The local token comes before the throttle because all clients on the machine share one address: a browser tab with a stale cookie must not lock out the desktop app. Each device credential candidate is checked for transport first (plaintext off-loopback is refused with `TLS_REQUIRED`), then cookie candidates on mutating requests and WebSockets need same-origin proof, then the credential is authenticated. `Host` is validated earlier, by the host guard and upgrade handler. A web client that this daemon did not serve (`nerve-web-serve`) is let through browser isolation from any `http(s)` origin ([`nerve-server`](../../crates/nerve-server)). It must use its own device credential as a bearer: its cookies are ignored and the local token is refused, because the browser may send the first for any page, and a dev proxy may add the second. For a WebSocket, which takes no headers in a browser, it trades the credential for a single-use ticket (`POST /api/access/socket-tickets`, then `?ticket=`). Routes that do their own authorization (pairing, session probe) are marked public and receive no principal rather than a failure.

## Devices and pairing

```mermaid
flowchart LR
  code[Pairing code: CLI, QR or settings] -->|redeem over TLS| mint[Mint device]
  mint --> store[(secrets/devices.json)]
  store --> cred[Credential: cookie or bearer]
```

Pairing codes are the only way in for another device. Nerve is meant for this machine, a trusted network or Tailscale.

- **Device store** ([`DeviceStore`](../../crates/nerve-server)): the 0600 file `secrets/devices.json` holds device records and only SHA-256 hashes of secrets. Credentials expire after an absolute and an idle lifetime (`DEVICE_ABSOLUTE_LIFETIME_MS`, `DEVICE_IDLE_LIFETIME_MS` in contracts), rotate after 24 hours with a short grace for the previous secret, and can be revoked individually or all at once; revocation closes the device's live sockets ([`nerve-server`](../../crates/nerve-server)). The file is not a database table and does not take part in schema migrations. Earlier releases had passkey sign-in: their files still load, the passkey data is dropped at the next write, and devices with `method: "passkey"` stay valid. The audit log still reads their event types.
- **Pairing** ([`PairingCodes`](../../crates/nerve-server)): in-memory, short-lived, single-use codes with a purpose (mobile, browser, desktop); a code is invalidated after five wrong guesses and redemption is throttled per IP. Clients receive the code in the URL fragment (`#pair=CODE`) so it never reaches logs or referrers. Codes are created from the CLI (`npx @nervekit/web@latest pair`, [`nerve-server`](../../crates/nerve-server)) or by an authenticated client. On the first start of a remotely reachable daemon (non-loopback bind or `publicUrl`) with no active device, it prints a browser pairing code and its links.
- **Throttling and audit** ([`FailureLimiter`](../../crates/nerve-server), [`AccessAuditLog`](../../crates/nerve-server)): failed credentials and pairing are rate-limited per IP and globally. Security events append to `logs/access-audit.jsonl` (0600, rotated once at 5 MiB); audit write failures never affect requests.

[`AccessService`](../../crates/nerve-server) composes these and backs the [`/api/access` routes](../../crates/nerve-server); the gate is mounted by the [auth middleware](../../crates/nerve-server). Wire shapes live in [`contracts/src/domains/access`](../../crates/nerve-contracts/src/domains/access.rs).

## Network settings

`application.network.publicUrl` (`NERVE_PUBLIC_URL`, `--public-url`) and `trustProxy.peers` (`NERVE_TRUST_PROXY_PEERS`) are daemon-restart settings stored per [configuration](configuration.md). `publicUrl` is the external origin behind a reverse proxy: it adds its host to the Host allowlist, is listed in pairing links and turns on trusted-proxy handling. It does not change who may authenticate: remote devices pair with an ordinary code and every other request needs a credential. `trustProxy.peers` lists the peers allowed to supply `X-Forwarded-*`, honored only when `publicUrl` is set; invalid entries are rejected on save and at startup. [`resolveClient`](../../crates/nerve-server) honors forwarding headers only from a trusted peer and only when `publicUrl` is set; it derives the client IP, effective host and whether the transport is secure. Forwarded requests are never `localEligible`, so a reverse proxy on loopback cannot obtain local trust. TLS is terminated by a reverse proxy for hosted servers; the optional mobile HTTPS listener serves LAN phones.

## Private tunnel

The private tunnel ([`TunnelService`](../../crates/nerve-server/src/tunnel/mod.rs), CLI adapter [`tailscale.rs`](../../crates/nerve-server/src/tunnel/tailscale.rs)) serves the daemon through Tailscale Serve without exposing a LAN port. The daemon opens a separate loopback-only listener as the Serve backend ([`nerve-server`](../../crates/nerve-server)); sockets it accepts are marked ([`nerve-server`](../../crates/nerve-server)) and only those requests carry `viaTunnel`, so no header can claim it. `resolveClient` treats them as secure remote clients with the tunnel origin and client IP from Serve's `X-Forwarded-For`: never `localEligible`, never `viaTrustedProxy`, and independent of `publicUrl`. The legacy daemon-token bearer is refused on the tunnel, and requests carrying `Tailscale-Funnel-Request` get 403. The tunnel listener answers only to the tunnel host (HTTP host guard and WebSocket upgrade share one decision, [`isRequestHostAllowed`](../../crates/nerve-server)), and nothing while the tunnel is off. Pairing links list the tunnel first; the host allowlist accepts its host only while it is on.

`application.network.tunnel` applies on save (restart target `none`). Nerve adds a Serve entry only when the HTTPS port is free, never touches anyone else's, and refuses Funnel on any entry that proxies to its listener. The entry does not outlive the daemon: turning the tunnel off and clean shutdown both close the listener first (destroying every socket it accepted, including WebSockets), then remove the entry. A failed removal is reported as a `command_failed` problem, not as off. After a crash the entry remains; the next start recognizes it as its own (it proxies to the saved `listenerPort`, which only the daemon writes, never a client) and removes or reuses it, even when the listener had to fall back to another port. While active, `serve status` is re-checked every minute: a vanished or changed entry (`entry_changed`) or Funnel on our target (`funnel_enabled`) closes the listener. If the certificate does not arrive within two minutes the tunnel reports `command_failed` ("Tailscale could not get a certificate") but stays up; Try again restarts it. The app re-reads the tunnel state whenever the workbench connection reconnects. State is pushed as `access.tunnel_changed` and included in the status response.

## Clients

The web app's [`access` feature](../../crates/nerve-app) owns pairing and device-list UI; the desktop shell reads the local token for its own daemon and stores a device credential for remote ones ([`nerve-desktop`](../../crates/nerve-desktop)). The operator guide is the [hosted-server guide](../../website/src/content/docs/operations/hosted-server.md).
