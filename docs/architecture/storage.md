# Storage architecture

A Nerve home holds everything the server keeps. It is `NERVE_HOME`, else `~/.nerve`; development uses `local/slots/N/home`. `crates/nerve-storage` owns its layout (`paths.rs`), locks, atomic writes, secrets and database.

## Home layout

A file belongs to one area, chosen by who writes it:

| Area                                                                            | Holds                                                                                  | Written by            |
| ------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- | --------------------- |
| `agent/`                                                                        | Authored resources that can be copied between homes and projects                       | User, agent, Settings |
| `config/`                                                                       | Settings documents (JSON)                                                              | Settings, by hand     |
| `data/`                                                                         | Nerve's own state: SQLite, conversation files, images, plans                           | Nerve only            |
| `secrets/`, `tls/`                                                              | Credentials and TLS material                                                           | Nerve only            |
| `packs/`                                                                        | Downloaded models and runtimes (`packs/<id>/<version>/`), verified by hash. Not cache. | Nerve only            |
| `cache/`, `tmp/`, `logs/`, `crashes/`, `backups/`, `migrations/`, `quarantine/` | Operational and recovery files                                                         | Nerve only            |

`manifest.json` names the storage format and the applied home steps. `daemon.json` describes the running server, and `<home>.startup.lock` beside the home excludes a second writer.

## Authored resources

| Kind               | User                    | Project                  |
| ------------------ | ----------------------- | ------------------------ |
| Skills             | `agent/skills/`         | `.nerve/skills/`         |
| Prompt suggestions | `agent/suggestions/`    | `.nerve/suggestions/`    |
| Prompt templates   | `agent/templates/`      | `.nerve/templates/`      |
| Agent profiles     | `agent/agent-profiles/` | `.nerve/agent-profiles/` |
| Extensions         | `agent/extensions/`     | `.nerve/extensions/`     |
| Launch definitions | none                    | `.nerve/launches/`       |

1. A user resource lives at `<NERVE_HOME>/agent/<kind>/` and its project form at `<project>/.nerve/<kind>/`.
2. Permission rule sets are user only and stay in `config/rule-sets/`: they are policy, not portable resources.
3. `.agents/` is for formats shared between tools (skills today, `~/.agents/skills` and `<project>/.agents/skills`).
4. Approval is never a file. It lives in SQLite ([trust](trust.md)).
5. Nerve's own state never goes in `agent/` or `config/`, and authored resources never go in `data/`.

## SQLite, files and memory

SQLite (`data/nerve.sqlite`, WAL, foreign keys on) holds projects, conversations, events, tool calls, queued inputs, background commands, asset metadata, notes, trust decisions and accounts. The released SQL files are in `crates/nerve-storage/sql/`; their checksums are recorded in `schema_migrations`, so a released file never changes. A schema change needs the user's approval ([`AGENTS.md`](../../AGENTS.md)).

Large output is a managed file with a database record; the model gets a smaller projection ([tool-result projection](tool-result-projection.md)).

Running processes, streamed text and live notices are in memory only. A client recovers them through snapshots and replay ([channels](conversation-core/channels.md)), and a command that was running is not resumed or repeated ([async bash](conversation-core/async-bash-and-launches.md)).

## Secrets and accounts

`secrets/master.key` is the key for AES-256-GCM. Model provider credentials are in `secrets/credentials.enc`, sealed with it. Extension accounts are rows of the `account` table: the credential column is encrypted with the account id as associated data, so it cannot be moved to another row, while kind, project, status and expiry stay readable. `crates/nerve-pi/src/accounts` owns it.

A sweep refreshes tokens of `ready` accounts that expire within 10 minutes and were used in the last 30 days ([background jobs](background-jobs.md)). `NERVE_OAUTH_REFRESH=off` turns refresh off, so a copied home leaves its sign-ins alone.

## Settings health

An unreadable settings document does not stop the server. Its bytes are kept, defaults are used in memory, the clients show a notice, and writes to it are refused until the user resets or repairs it. Project configuration is stricter, because a fallback must not grant permission ([configuration](configuration.md)).

## Unreadable conversations

One conversation that no longer parses must not stop startup or the list. It is reported in the bell's list, where the user can delete it; the others keep working.
