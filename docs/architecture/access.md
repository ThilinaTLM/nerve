# Access and authentication

The server can run shell commands and change files, so whoever authenticates owns the machine. There is one owner: no users, roles or per-device scopes. This is access control, not sandboxing; [permissions](permissions.md) govern agents.

## Credentials

One gate (`crates/nerve-server/src/access/gate.rs`) checks every HTTP request and WebSocket upgrade, and yields one of:

- **local**: the token in `secrets/daemon-token`, accepted only from a loopback peer with a loopback `Host` and no forwarding headers. It never goes into a URL or QR code. The desktop program and the CLI use it.
- **device**: a per-device credential (`nd_…`) made by pairing, sent as a bearer (native clients) or an HttpOnly cookie (browsers).

The gate checks in this order: cross-site browser requests are refused, then requests from a public Tailscale Funnel; then the local token; then the failure throttle; then the ticket of a WebSocket; then device credentials. The local token comes before the throttle because all programs on the machine share one address. Device credentials are refused over plaintext off this machine (`TLS_REQUIRED`), and a cookie on a mutating request or WebSocket needs same-origin proof.

A web client that this server did not serve (`nerve-web-serve`) passes the browser check from another origin. It must send its own device credential as a bearer: its cookies and the local token are not accepted. A browser cannot set headers on a WebSocket, so it first trades the credential for a single-use ticket (`POST /api/access/socket-tickets`, 30 seconds).

## Devices and pairing

```mermaid
flowchart LR
  code[Pairing code: CLI or Settings] -->|redeem over TLS| device[New device]
  device --> store[(secrets/devices.json)]
```

- `devices.json` holds device records and only hashes of secrets. A credential expires after 180 days, or 30 days without use, is replaced after a day (the old one works for one more minute) and can be revoked; revocation closes the device's sockets.
- Pairing codes live in memory, work once and are dropped after five wrong guesses. Links carry the code in the URL fragment, so it reaches no log. Codes come from Settings or `npx @nervekit/server@latest pair`. A server reachable from elsewhere with no paired device prints one at start.
- Failures are rate limited. Security events go to `logs/access-audit.jsonl`, rotated at 5 MiB.

Routes are in `crates/nerve-server/src/http/routes/access.rs`; wire shapes in `crates/nerve-contracts/src/domains/access.rs`.

## Network settings

`publicUrl` (`NERVE_PUBLIC_URL`, `--public-url`) is the external origin behind a reverse proxy: it is added to the Host allowlist and to pairing links. Forwarding headers are believed only from a peer in `trustProxy.peers` and only when `publicUrl` is set (`src/http/client.rs`). A forwarded request can never use the local token. `allowRemote` and `mobileHttps` make a server listen on the network at every start, whatever the user chooses below.

## Remote access

`network.remoteAccess` holds one switch, off by default, and one method: `lan`, `iroh` or `tailscale`. One at a time, so that the settings page always shows every way in.

Each method is a `Transport` in `crates/nerve-server/src/remote`. `RemoteAccess::apply` runs at start and after a save: it stops the others, then starts the chosen one, without a restart. All of them end in the same router, pairing and gate, and report one `RemoteAccessStatus` (`GET /api/client-config`, `access.remote_changed`). To add a method: a `RemoteAccessMethod`, a transport, and an entry in the app's `METHODS` (`crates/nerve-app/src/settings/remote/model.rs`), which also names the clients that can use it.

Earlier versions had separate switches; reading `daemon.json` converts them (`convert_remote_access` in `nerve-config`).

### Same network

`remote/lan.rs` listens on every interface with a certificate from Nerve's own CA (`src/tls`), and renews it when the machine's addresses change. The private HTTP listener stays on loopback. The first byte of a connection tells TLS from plain HTTP, which gets only the page that installs the certificate: the app itself is never served in clear.

### Tailscale

`remote/tunnel` serves the server through Tailscale Serve without opening a LAN port. It uses a separate loopback listener, and only connections accepted there count as tunnel traffic, so no header can claim it. They are treated as remote clients: no local token. Funnel (public internet) requests are refused. Nerve adds a Serve entry only when the port is free, never changes another entry, removes its own on stop, and closes the listener if the entry changes or Funnel is turned on.

### Direct access over iroh

`crates/nerve-iroh` connects the desktop and Android apps to a server without Tailscale or an open port: QUIC between two public keys, directly when the networks allow it and through a relay otherwise. Browsers cannot use it.

- **Only the transport is new.** Each iroh stream carries one HTTP/1.1 connection into the same router and gate (`remote/iroh.rs`). The client sends `ureq` and WebSocket traffic over streams and opens no local port.
- **The address is the server's key**: `iroh://<public key>`, from `secrets/iroh-key`. Whoever has that file can pose as the server. A damaged one is an error and not replaced, because a new key would cut off every paired app.
- **Strangers are turned away before HTTP.** Anyone who learns the address can start a handshake, which proves their key. The server closes the connection unless that key belongs to a paired app or a pairing code is waiting; it checks again for each stream.
- **A credential is bound to its key.** A device paired over iroh works only over iroh with the same key, and other credentials never work over iroh. Clients keep their key with their credentials.
- **Requests count as remote**: no local token. The Host allowlist is skipped, since it protects against browsers.

By default iroh uses the relays and the address lookup of number 0, its maker. They see public keys, IP addresses and traffic volume, not the content. The relays are rate limited; `network.remoteAccess.iroh.relayUrl` in `config/daemon.json` names another one. Nerve leaves out iroh's port mapping, so it does not change the user's router.

The [hosted-server guide](../../website/src/content/docs/operations/hosted-server.md) is for operators.
