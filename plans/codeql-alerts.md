---
status: idea
area: security, server, ci
---

# CodeQL alerts of the Rust server

Nine alerts are open on `main`. None shows a leaked secret or unsafe parsing, but the critical one led to a real fault that CodeQL does not name: some routes read a request of any size into memory.

## Problem

### Requests without a size limit

`body::read` (`crates/nerve-server/src/http/body.rs`) leaves the limit to each route, and these have none:

| Route                                                          | Who can call it           | Code                                   |
| -------------------------------------------------------------- | ------------------------- | -------------------------------------- |
| `POST /api/access/pair`                                        | Anyone who reaches a port | `parse` in `src/http/routes/access.rs` |
| The other access routes that take a body                       | Signed-in clients         | the same `parse`                       |
| `/api/auth/*` and `/api/provider-keys*`                        | Signed-in clients         | `checked` in `src/http/routes/auth.rs` |
| The log route for clients                                      | Signed-in clients         | `client` in `src/http/routes/logs.rs`  |
| Resetting or reloading a settings document                     | Signed-in clients         | `src/http/routes/settings_health.rs`   |
| Saving a file                                                  | Signed-in clients         | `save` in `src/files_git/routes.rs`    |
| `POST /api/speech/synthesize`, `POST /api/transcription/audio` | Signed-in clients         | `router` in `src/workbench/voice.rs`   |

Measured with a 400 MB body: pairing without any credential raised the server's peak memory from 134 MB to 936 MB, reading aloud with a token to 857 MB. The memory is freed after the answer. Several such requests at once can exhaust the machine. Version 0.45.0 (TypeScript) also reads the pairing request without a limit, judging by its code; that was not measured. By default the server listens on this machine only; the risk is for users who open it to their network or run it behind a proxy.

### The alerts

| Alert    | Rule                          | Where                                           | Finding                                                                                                                                       |
| -------- | ----------------------------- | ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| 333      | `rust/unsafe-deserialization` | `src/workbench/voice.rs`, `speak`               | False as named: the JSON becomes plain data, is checked against the contract, and `serde_json` limits nesting. The missing size limit is real |
| 337, 338 | `rust/cleartext-logging`      | `src/cli/secrets.rs`, `print`                   | False: names of API keys and a count of accounts                                                                                              |
| 339, 340 | `rust/cleartext-logging`      | `src/cli/secrets.rs`, `print`                   | False: provider names and minutes until expiry                                                                                                |
| 341      | `rust/cleartext-logging`      | `src/cli/storage.rs`, `copy`                    | False: names of providers and ids of accounts                                                                                                 |
| 334, 335 | `rust/cleartext-logging`      | `crates/nerve-pi/src/accounts/tests/service.rs` | False: an error text in a failed assertion, with made-up accounts                                                                             |
| 336      | `rust/cleartext-logging`      | `src/tunnel/tests/mod.rs`                       | False: made-up tunnel states in a failed assertion                                                                                            |

Paths without a crate are in `crates/nerve-server/`. The commands behind 337 to 341 are developer commands that print to the terminal; no value of a secret reaches them.

## Recommendation

Not agreed with the user yet.

1. **Limit every request.** Make the limit of `body::read` required, so that a route cannot forget it. Use 64 KiB for pairing and the other access and sign-in routes, 1 MiB for client logs, settings documents and reading aloud (the text is at most 20,000 characters), and for audio the 25 MiB the service accepts plus room for the form. For saving a file, use the largest size the editor opens. Above the limit the answer is 413.
2. **Refuse early.** When `Content-Length` is above the limit, answer before reading, as the protocol route does. Move that check into `body::read`.
3. **Dismiss the nine alerts** with the findings above once the limits are in. Tests and command-line output stay in the scan, because excluding them would hide a real leak later.

## Open questions

- CodeQL checks Rust only after a merge, so a pull request does not show new Rust alerts. Is a Rust scan per pull request worth its time?

## Tasks

- [ ] Limit every request and refuse early (1 and 2). Done when: a test sends an oversized body to each route in the first table, with and without `Content-Length`, and gets 413; the measurement above, repeated for pairing, no longer raises the memory by the size of the body.
- [ ] Dismiss the alerts (3). Done when: no CodeQL alert is open on `main`.
