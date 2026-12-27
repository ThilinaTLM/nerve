# Verification

How we prove that nothing was lost. Part of the [Rust migration](README.md).

## Inventory

`cargo xtask inventory` compares the reference checkout with the new code and lists what has no counterpart. It covers:

- operations, events, notifications and stream types
- HTTP routes
- tools with their schemas and descriptions, and `quick_script` namespaces and methods
- settings keys, configuration files, stored files and SQLite tables
- environment variables, command-line flags and subcommands; variables are often read through a passed `env` object (`env.PNPM_HOME`), so searching for `process.env` alone misses them
- built-in skills, profiles, prompt suggestions and other shipped content
- old test cases, each marked ported or not needed with a reason
- **text the model reads:** string literals in tools, projections, prompts, error and result messages. Each must appear unchanged in Rust or on a list of dropped texts with a reason

It reads the lists from the code, not from these documents. Phase 1 ends when nothing is unexplained.

## Homes, models and safety

- **Comparison scenarios use small homes built by the reference server,** so they give the same result every time. A second run uses copies of real homes, to find what small ones do not contain.
- **Real homes are always copies.** QA and model runs use copies of dev slot 3 in unused slots, one per server and per agent. Copy only while slot 3 is stopped (`pnpm storage:copy --from data/storage-3 --slot N` in the reference checkout).
- **Real model runs use the default model of slot 3:** `hy4-flash` from `opencode-go`, free at the time of writing. Check that the copied home still selects it before a run, because a changed default could cost money.
- **Never use a copied OAuth sign-in.** Refreshing a token in a copy can invalidate the original. Only the API-key provider above is used from copies. The copy tool removes OAuth sign-ins from the copy, and test runs set `NERVE_OAUTH_REFRESH=off`. The reference server does not know that variable, so its copies must have the sign-ins removed. OAuth sign-in and refresh are tested against a fake provider, and once by the user with real accounts.
- **Everything repeatable uses a fake provider over HTTP,** configured as a custom provider in both servers. It answers the same way every time and records each request, so the whole path through pi-ai is compared. The scripted bench model is for performance runs; it needs `NERVE_DEV_SCRIPTED_PROVIDER=1` and a dev slot number in `NERVE_DESKTOP_DEV_SLOT`.
- **Slot 1 is off limits:** it hosts live sessions.
- **Copied project paths point at real folders.** Tests that write use temporary projects.

## Levels

| Level         | What                                                                                                                                                                                                                                                                                                                                                                                 | When          |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------- |
| Unit          | Ported cases and cases for each row of the behaviour tables                                                                                                                                                                                                                                                                                                                          | With the code |
| Recorded data | Inputs and outputs captured from the reference: parsers, projections, policy decisions, digests, prompts                                                                                                                                                                                                                                                                             | With the code |
| Comparison    | The same requests to both servers on copies of one home                                                                                                                                                                                                                                                                                                                              | From phase 2  |
| Conversations | Full runs with the fake provider, then `hy4-flash`                                                                                                                                                                                                                                                                                                                                   | Phase 2 and 3 |
| Random order  | The engine with fake ports and a database whose job order the test controls: random prompts, stops, approvals, rule changes, kills and restarts from a seed. Checked after each run: no tool starts after a Stop, every notice and input delivered once, no leftover rows or slots, the same history in memory and database. Thousands of seeds in CI; a failing seed becomes a test | From phase 1  |
| Platforms     | Comparison scenarios for tools, shell, files and startup on macOS and Windows in CI                                                                                                                                                                                                                                                                                                  | Phase 3       |
| Failure       | Kill, restart, full disk, lost network, damaged files, slow client                                                                                                                                                                                                                                                                                                                   | Phase 3       |
| Clients       | GPUI desktop and browser clients through the `gpui-qa` skill                                                                                                                                                                                                                                                                                                                         | Phase 3       |
| Installed     | npm tarballs in an empty directory on six platforms                                                                                                                                                                                                                                                                                                                                  | Phase 3       |

### Comparison runner

Area 12 builds the runner and the fake provider in phase 0b; each area writes its scenarios. `cargo xtask compare <scenario>` starts both servers on separate copies, sends the same requests and compares responses, notices, files and database rows. Ids, times, ports and paths are replaced with placeholders; anything else that differs is a failure or an approved entry in the scenario file. Every operation and route appears in at least one scenario.

### Exact checks

- **Prompts:** system prompt, tool definitions and messages are identical for recorded conversations, in the same order. A difference loses provider caching and costs money.
- **Provider requests:** what the sidecar sends to a fake provider equals what the reference sends.
- **Digests:** stored approvals, trust and extension hashes stay valid.
- **Permissions:** recorded tool calls get the same decision, rule and reason under every built-in rule set.
- **Way back:** see [below](#the-way-back).

**Approved differences** are listed here with a reason, and every scenario entry points to one:

- `agentConfiguration.changed` and `agentProfiles.changed` are sent once per change. The old server repeats them each time it reads a profile again, seven times in one turn; the runner compares the set of changed scopes
- `conversation.asyncBash` is sent once when two equal lists are due at the same moment; the old server sends both
- notices of parallel tool calls interleave by the speed of each call's own work. The runner compares the steps of each call in order, not the order between calls
- in `conversation.changed`, the model, profile, rule set and reasoning level appear sooner after a conversation starts, because the display cache they come from fills sooner. The runner compares these notices per conversation, fills the earlier ones with the first value that follows, and leaves out a notice that changes nothing but a time
- requests of the server itself use `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY`. The old server sets `NODE_USE_ENV_PROXY=1` for this at startup, but Node reads it before the program runs, so its requests went direct unless the user had set it. Requests guarded against private addresses (`web_fetch`, guarded extension requests) stay direct
- wording of regular expression errors that comes from the JavaScript engine
- wording of certificate errors on direct requests, which comes from the TLS library; it still names the reason and the `--use-system-ca` hint
- wording of the reason a settings file is not JSON (the text of the JavaScript engine); the Rust message still says line and column
- the conversation summary cache keeps an entry that the old server loses when it stops, so model, rules and reasoning of a child can show before it is opened; the values are the child's stored ones
- text of operating system errors beyond the codes `nerve-compat` covers
- a broken half of a surrogate pair in text, which Rust replaces with U+FFFD when it decodes a value
- HTML conversion that finishes where the old one timed out
- a stop that was asked for and takes longer than 2 s ends the process and removes `daemon.json`, so the next start reports no crash; the log names the step that was running. The old server reports a previous unclean exit after such a stop. A stop after a fatal error is unchanged
- `storage.info` answers. The old server fails to validate its own reply, so the request never worked
- a crash report of an unclean stop has no `previousRuntime.argv` script path and `runtime.node` is `n/a`: the Rust server is not a Node program
- after a Git mutation the old server raises a "Couldn't read <repository>" notice and retracts it at the next read; the Rust server raises none. The `revision` counters of the Git workspace run higher on the old server for the same reason. The scenarios drop the `activity.updated` notices and compare the final activity list instead
- `storage.usage.get` names conversations by their id, with their titles. The old server puts `conv_` in front of a folder name that already has it, so Storage showed every conversation as untitled
- `logs/startup.jsonl` is created with mode 0600; the old server creates it with the default mode (usually 0644)
- a `conversation.queue` notice that is not yet written is replaced by the next one of its conversation, on both servers, so which states between arrive depends on timing. The runner accepts one side having fewer of them if they are all among the other side's, in order, and end with the same one The same holds for `conversation.toolCall`, per call.

### Performance

Startup, opening a long conversation, streaming, search and git status on a large repository, idle memory, and memory after long use. Each is measured on both servers on the same machine; a result worse than the reference is explained or fixed.

## The way back

A user must be able to return from the Rust server to the last TypeScript release.

- **That release is cut from `rust-migration-base`,** as a new 0.44.x, and is stable before phase 3 ends. 0.44.2 is not enough: later code already stores rows it cannot read. For example, `ask_user` now allows 20 questions with 10 options (0.44.2 allows 5 with 6), and one unreadable tool call makes reading all of them fail.
- **Stored values stay readable for it.** Any approved difference that touches stored data has a test in which the way-back release (0.44.x from the base) reads it. This includes markers in existing JSON columns, because their schemas are strict.
- **Check after every comparison scenario:** the reference reads the complete history and every document of the home the Rust server leaves behind, not only what a user opens.
- **Final check** with the published npm package on a copy of a real home that the Rust server used.
- A branch `release/0.44` keeps its workflows until the Rust release is stable, so that a fix can still be published after the old code is gone.

## Independent review

Each area is reviewed by an agent that did not write it. It starts from the reference code, not from the area's document, and looks for behaviour that neither the document nor the tests mention. Findings go into the behaviour table.

## Fixes made on main

Urgent fixes to the old stack after `rust-migration-base`. Each is ported before phase 3 ends.

| Commit | Fix | Ported |
| ------ | --- | ------ |

Before the base is tagged, `main` gets what the reference and the way back should both contain:

- Pin the x64 Linux release builds to `ubuntu-24.04`; `ubuntu-latest` is 26.04 and may raise the glibc requirement.
- Provide the icon that `nerve-gpui` includes; it is not in git and the release job does not create it (read, not run).
- Release workflows that can also cut from `rust-migration` and `release/0.44`, without a 0.44 fix moving `next` backwards (package 12.0).
- `pnpm storage:copy` removes OAuth sign-ins from the copy unless told otherwise, because the reference is used to make copies.
- The approved fixes F1 to F7 of the [questions](README.md#questions-for-the-user). Rust then copies the base exactly, and every difference found by a comparison is a mistake.

## Known limits

Behaviour of the old server that the Rust server keeps. These are not tasks.

- **An upgrade that fails on a full disk cannot always be rolled back.** A rollback undoes the failed step only: what earlier steps converted or dropped stays. When no failure report could be written, the failure is `STORAGE_FAILED` and no rollback is offered. Freeing space and retrying normally completes the upgrade.

## Sign-off

The old stack is deleted when all of this is true:

- [ ] The inventory has no unexplained item, and the user approved every _drop_.
- [ ] Every comparison scenario passes.
- [ ] All levels above passed on Linux, and unit, installed and process tests on macOS and Windows.
- [ ] The way back was tested with the published 0.44.x package on a copy of a real home.
- [ ] A `next` release cut from the branch was installed with `npx` and used on real Linux, macOS and Windows machines and on Android and iOS phones.
- [ ] Every independent review finding is closed.
- [ ] The client gaps in area 11 are closed or accepted by the user.
- [ ] The user has used the new stack for daily work and agrees.
