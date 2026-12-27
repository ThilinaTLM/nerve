---
status: ready
area: server, release
---

# Rust server: before and after the first release

The Rust server, desktop client and browser client replaced the TypeScript programs on `main`, but no release contains them yet. Some checks were never done, and faults were copied from the old server on purpose, so that both behaved the same while they were compared.

## Tasks

**Before the first stable release**

- [ ] **Way back.** A home that the Rust server used must open in 0.45.0, the last TypeScript release. Test it with the published package on a copy of a real home: open every conversation and settings page. Until this passed, store nothing in a release that 0.45.0 cannot read (no new SQL version, home step or file version).
- [ ] **macOS and Windows.** Nobody has run the server or the client there. Install a staging release with `npx` on both, see [macOS and Windows](native-platforms.md).
- [ ] **Phones.** Pair and use the browser client from an Android phone and an iPhone.
- [ ] **Release notes.** Name what users lose or must change: no extension pages, panels, previews or themes; no tray; no tour; no offline mode; `--token` is gone; `NODE_TLS_REJECT_UNAUTHORIZED=0` is ignored (`NODE_EXTRA_CA_CERTS` works); proxies come from `HTTP_PROXY` and `HTTPS_PROXY` only; the desktop app asks again for the sign-in to remote servers, because the credentials moved to the system keychain.

**Copied faults to fix**

- [ ] A cookie with a malformed `%` escape answers 500 instead of being ignored (`crates/nerve-server/src/access/cookies.rs`, `gate.rs`).
- [ ] With an IPv6 `--host`, the URL in `daemon.json` lacks brackets (`crates/nerve-server/src/daemon.rs`), and the LAN certificate lists the address as a DNS name (`src/tls/lan.rs`).
- [ ] Converting a very large HTML page to Markdown takes quadratic time in `node-html-markdown`; only the tool's timeout or a cancel ends it.

Permission changes that waited for the release are in [permission changes](permission-followups.md).
