---
title: Platform reliability
description: Understand the native filesystem, process, desktop-state, and cross-platform boundaries contributors must preserve.
sidebar:
  order: 6
---

Nerve's npm packages and source builds support Linux, Windows 11, and macOS; the browser client package (`@nervekit/web`) is Linux only. Signed or notarized native installers are not part of the current release path.

This page describes implementation boundaries that matter when extending the runtime. It is not an operating-system sandbox guarantee; read the [security model](/operations/security/) before treating any policy or permission as isolation.

## Filesystem mutations

Native-safe persistence follows a small set of rules:

- Build paths with `std::path` in Rust and `node:path` in the shipped JavaScript; never assume `/tmp` or concatenate path separators.
- Create replacement files as unique siblings of their destination. Sync and close the temporary handle before replacing the destination.
- Retry only bounded transient `EPERM`, `EACCES`, and `EBUSY` rename failures. Defender, indexing, sync clients, and briefly open handles can hold a file on Windows.
- Remove an uncommitted temporary file in `finally` and serialize appends/replacements to the same target within a process.
- Do not turn `EXDEV` into copy/delete when an operation depends on atomic movement. Use an explicit recoverable migration instead.
- Treat Unix `0o600`/`0o700` modes as hardening, not as portable Windows authorization.

The server uses the shared primitives in [`nerve-storage`](https://github.com/ThilinaTLM/nerve/tree/main/crates/nerve-storage/src/files). New persistence code should use those primitives instead of introducing another temp-and-rename implementation.

## Processes and commands

Executable discovery and shutdown are platform-aware:

- Launch drivers resolve Git Bash on Windows and standard shells on Unix; Python launchers are resolved separately for each platform.
- Process-tree shutdown cannot assume POSIX groups or signals. Windows keeps the `taskkill` path and bounded fallback behavior.
- Use argument arrays with `spawn()` whenever a shell is not required, and keep `windowsHide: true` for desktop child processes.
- Path parsing, process groups, cancellation, and executable discovery need native Windows and macOS coverage in addition to Linux simulation and failure-injection tests.

## Managed resource containment

On Linux the desktop app and `nerve-web-serve` launch the daemon through `systemd-run --user --scope` with `Delegate=yes`. The daemon immediately enters a control leaf, enables `cpu`, `memory`, and `pids` on the process-free scope root, and creates one cgroup per managed execution. Controller presence, enablement, child control files, and written limits are read back before enforcement is reported. Deployments without a user systemd may provide an already delegated `NERVE_CGROUP_ROOT`. The explicit `NERVE_ALLOW_UNCONTAINED_PROCESSES=1` compatibility path bypasses hard Linux limits and must remain visibly best-effort.

Windows 11 uses one Job Object per execution, configures it before resuming the suspended child, disallows breakaway, and kills the tree on cancel and timeout. What a finished command left in the background runs on until the daemon stops. macOS uses process groups for tree termination but reports hard aggregate CPU, memory, and process-count limits unsupported; POSIX `rlimit` values are not accepted as equivalent guarantees.

The commands of `bash` and `python_exec` have no CPU or memory limit of their own, so that a single heavy build can use the whole machine. They share these rules instead:

- **CPU:** they run at low priority and yield to Nerve and other apps, but use all idle CPU. There is no hard cap, because it would leave idle CPU unused. On Linux and macOS they get a `nice` value 10 higher than the server's, and on Windows the below-normal priority class. Because `nice` does not count between cgroups, the daemon's systemd scope has a `CPUWeight` of 25, and inside it the `commands` cgroup has a `cpu.weight` of 10 against 100 for the daemon.
- **Memory:** together they may use all but 15 % of the system memory, and at least 2 GiB stays free (half on machines with less than 4 GiB). On Linux this is the `memory.max` of the `commands` cgroup, without swap: when it is reached, the kernel kills a process of a command, never the daemon, and the output says so. On Windows it is the memory limit of a parent Job Object, and allocations fail. macOS and Linux servers without a delegated cgroup have no such limit.

Three limits queue work instead of rejecting it: turns of primary conversations, host tools per conversation, and foreground commands in the whole server. A command that moves to the background gives up its slot, because servers may run for days; background commands and the user's own commands never wait for one.

When a hard backend is available, managed policies are `required`: setup or readback failures reject execution. Keep backend types transport-neutral at API boundaries and do not expose cgroup or Job Object implementation structures through contracts.

## Desktop state boundary

`NERVE_HOME` defaults to `~/.nerve`. The desktop app keeps its window state in `gpui/local-storage.json` inside that folder. Tests that need isolation must set `NERVE_HOME`.

## Validation matrix

For a pull request, CI tests everything the change affects on Linux, and only crates whose platform code changed on Windows. After the merge, it tests those on macOS too. Before a release, and nightly, all tests and whole scripted conversations run on all three. Release builds compile the server and the desktop client for Linux, Windows and macOS on x64 and ARM64, then smoke-test the npm packages and, on macOS and Windows, open the app.

Native runners catch platform behavior. Deterministic failure injection remains necessary for retry limits, cleanup, and non-retriable errors that hosted machines cannot reproduce reliably.

## Related pages

- [Architecture overview](/developers/architecture/)
- [Persistence and security boundaries](/developers/persistence-security/)
- [Platform troubleshooting](/troubleshooting/platform/)
- [Contributing](/developers/contributing/)
