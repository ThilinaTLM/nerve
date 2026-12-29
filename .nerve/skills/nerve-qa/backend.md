# The server

How to check behaviour that has no screen: conversations, tools, permissions, sub-agents, recovery, settings, the protocol. Commands run from the repository root.

## Talk to a running server

`cargo xtask qa ask` and `cargo xtask qa rpc` use the only QA server that runs; pass `--slot N` when there are several.

```sh
cargo xtask qa ask "qa:read"                          # new conversation; prints messages, calls, results
cargo xtask qa ask "and now?" --conversation conv_…   # continues one
cargo xtask qa ask "qa:write" --rules supervised      # rule set of a new conversation
cargo xtask qa rpc conversation.getSnapshot '{conversationId: "conv_…"}'
```

The live agent runs commands with the user's own logins (`gh`, cloud CLIs), and the QA project has no remote: asked for a pull request, it searches the user's GitHub account for a repository. Do not send prompts that open, push or publish something unless the user named a repository for it.

`ask` returns once the conversation and its sub-agents rest. Its exit code says how: 0 idle, 1 failed or interrupted, 3 waiting for an answer (it prints what for, and the commands that approve and deny), 2 the command itself failed, also when `--timeout` (180 s) passed while the agent still ran. A background command does not keep it waiting; its report arrives later in the same conversation.

`rpc` sends any protocol operation. `conversation.getSnapshot` gives the state (status, open calls, queue, sub-agents) and `conversation.getHistory '{conversationId: "conv_…", limit: 50}'` the messages. Names are in `crates/nerve-contracts/src/catalog.rs`, parameters in `crates/nerve-contracts/src/domains/`. For HTTP routes use `curl` with `Authorization: Bearer $(cat local/slots/N/home/secrets/daemon-token)` on the port `qa serve` printed.

## Script the model

The scripted model answers by rules: the first whose `when` matches replies. The standard script, `crates/xtask/scenarios/_qa.json5`, reacts to these words in a prompt; anything else gets "Noted.":

| Prompt          | Produces                                                     |
| --------------- | ------------------------------------------------------------ |
| `qa:read`       | Thinking, text and a `read` call                             |
| `qa:write`      | A file change; waits for approval under `--rules supervised` |
| `qa:slow`       | A command that prints a line a second for 10 s               |
| `qa:background` | A background command that reports back after 3 s             |
| `qa:question`   | An `ask_user` question                                       |
| `qa:delegate`   | Two sub-agents that report back                              |
| `qa:long`       | Markdown of every common kind, streamed for about 6 s        |
| `qa:error`      | A failed run                                                 |

For anything else, copy that file to `local/scratch/`, add rules and start with `qa serve --script FILE`. Saving the file reloads it, so you need no restart. What a rule can do (any tool call, pauses, a cut connection, HTTP errors, a raw stream) is documented in `crates/xtask/src/fake_provider/script.rs`. A rule for a tool's follow-up uses `toolResultFor`, or the last rule answers it.

`target/qa/slot-N/requests.jsonl` holds every request the scripted model got since the home was new, one JSON object per line with the full `body`. Read it to check what Nerve sends: the system prompt, tool definitions, results, history after compaction.

## Restart and recovery

Stop `qa serve` and start it again with `--slot N --resume`: it keeps the home. For a crash, `kill -9` the `pid` in `local/slots/N/home/daemon.json` of your own QA slot; `qa serve` keeps running then, so stop it before you resume.

## Scenarios: the checks that stay

`cargo xtask scenario [NAME…]` plays `crates/xtask/scenarios/*.json5`, each against a server of its own with a scripted model and no network. All of them take about 10 seconds, and CI runs them.

Run them after changing `nerve-core`, `nerve-server`, `nerve-storage`, `nerve-tools`, `nerve-pi`, `nerve-protocol` or `nerve-contracts`. When you add or fix behaviour that crosses crates (an agent run, recovery, permissions, delivery), add one: what a unit test in one crate can show belongs there instead.

- Copy the nearest file. `_setup.json5` gives a supervised conversation, `_autonomous.json5` one that never asks and may delegate. Files that start with `_` are only included.
- A scenario fails only when a step does, so check the outcome: `wait` for a database row, an event or a file, `exec` a command, or `expect` an error code. Steps are implemented in `crates/xtask/src/scenario/steps.rs`.
- Wait for a state and never for time. Hold a reply with `gate` to act in the middle of it.
- A model request that no rule matches, or any attempt to reach the network, fails the scenario.
- Make a new scenario fail once by breaking what it checks, or you do not know that it checks anything.

A failed scenario prints the folder with its `nerve-home`, `project` and `logs`; `--keep` leaves them after a pass too. Inspect the home with the `nerve-debug` skill: `--home target/scenario/<run>/nerve-home`.
