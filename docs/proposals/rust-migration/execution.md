# Execution

How the work is split between agents and in which order. Part of the [Rust migration](README.md). Nothing here starts before the user says so.

## Rules for everyone working in this checkout

All work happens in the primary checkout `/home/tlm/Projects/nerve` on the branch `rust-migration`. There is one pull request at the end. Nobody merges, rebases, switches branches, stashes, resets or pushes, except the coordinator.

**The user's live server runs from this checkout.** It is `packages/workbench-server/dist/main.js` on dev slot 1 (ports 43967 and 43968), started by `packages/nerve-gpui/target/release/nerve-gpui`. It hosts the session that runs these agents. Breaking it ends all work. Therefore:

- **Never build, change or delete** any `packages/*/dist`, `packages/native/prebuilds`, `node_modules`, `packages/nerve-gpui/target` or anything below `data/storage-1`. So no `pnpm build`, `pnpm install`, `pnpm build:native` or `git clean` here, and no `pnpm storage:*` command, because each builds first. To copy a home, run `pnpm exec tsx scripts/storage-migrations/storage-copy.ts --from data/storage-3 --slot N`. It removes OAuth sign-ins. Source files are safe to edit; the live server does not read them.
- Never kill by name or port (`pkill`, `killall`, `fuser -k`). Stop only processes you started, by PID.
- A package that is removed is removed from git with `git rm --cached`; its files stay on disk until the user restarts on the new server.

**The reference** is the old server with the approved fixes, built in `.nerve/worktrees/reference` on the branch `release/0.44` (`main` plus the fix commits). Read it for behaviour and run it for comparisons. Only the coordinator changes it.

**Commits.** Commit often, only your own paths, with `git commit -m "..." -- <paths>` (add new files first with `git add <paths>`). Other agents and the user have uncommitted changes in the same index: never use `git add -A`, `git commit -a`, `git stash`, `git reset` or `git checkout -- .`. If `index.lock` exists, wait a second and try again. Every commit compiles for the crates it touches.

**Builds.**

- Use your own target directory: `CARGO_TARGET_DIR=/home/tlm/Projects/nerve/target/agents/<your area>`. Agents then never wait for each other's builds.
- `cargo` runs with `-j 6` and only on your crates (`-p`). Never build the whole workspace; the coordinator does.
- Prefix every shell command that can hang with `timeout`.
- If another area's crate does not compile, wait a few minutes and try again before you report it; its author is probably in the middle of an edit. Keep that window short yourself: a crate that others use must compile again within minutes.

**Two stages: write first, verify last.** Builds took more than a third of all agent time and kept the processor full, so the user decided to finish the code first.

- **Stage 1, writing (now).** Write complete code from the reference. Check it with `cargo check -j 4 -p <your crate>` once per finished package, right before the commit, not after each edit. It must compile, because everyone shares this checkout. No Clippy, no test runs, no release or client builds, no test servers, no comparison runs. Write a test only when it is quick to write beside the code and guards something easy to get wrong; it runs in stage 2. Note untested parts and doubts in your area document under "To verify".
- **Stage 2, verification.** An area enters it when the coordinator says so. It covers everything in [verification.md](verification.md): Clippy, all tests including the ported ones, comparison with the reference, runs with a real model, the clients, reviews.
  - Run every build through `target/coord/cargo.sh <area> <cargo arguments>`, for example `target/coord/cargo.sh 05 test -p nerve-core run::`. It lets six builds run at once, uses your target directory and clears the live server's variables. When another agent's unfinished edit breaks the build, do not wait: `target/coord/own.sh <area> "<your files or folders>" <cargo arguments>` builds the last commit plus only your files. Use `background: true` for it and read or write other things while it runs.
  - Build rarely: collect several fixes before a run, and run single tests (`-p crate name`) until the last round.
  - A failing ported test means the port is wrong until the reference proves otherwise. Never adapt an expected value to what Rust does.
  - Servers for tests: `target/coord/start.sh <slot of 60 or above> <binary>`. After copying slot 3, run `python3 target/coord/slot-trust.py <slot>`, because approvals are stored by absolute path.

**Dev slots.** Agents use slot 60 plus their area number (area 05 uses slot 65, area 12 slot 72; extra slots are 80 and above). Slot 1 is forbidden. Slot 3 is the source of test credentials and is only copied, never run or changed. The only model for real tests is `hy4-flash` from the provider `opencode-go`. Never use an OAuth sign-in from a copy.

**Test instances.** Agents' shells inherit the live server's `NERVE_*` variables (ports, home, HTTPS). Unset all of them before starting a test daemon or client (`for v in $(env | grep -o "^NERVE_[A-Z_]*"); do unset $v; done`), then set only what the instance needs, including `NERVE_OAUTH_REFRESH=off`.

**Machine.** 20 cores and 38 GB of memory. At most eight agents compile at once.

### TypeScript fixes made first

Each is a small change with its own test, in its own commit whose title starts with `fix`, so that it can be picked onto `release/0.44` alone.

| Change                                       | Described in |
| -------------------------------------------- | ------------ |
| F1                                           | 05           |
| F2, F3                                       | 06           |
| F4, and OAuth removal in `pnpm storage:copy` | 03           |
| F5                                           | 04           |
| F6, F7                                       | 07           |
| Release workflows, runner pin and GPUI icon  | 12.0         |

## Waves

Numbers are area and work package, such as 05.2. Inside a wave everything can run at the same time, within the limit above. A package may start against fakes when the table in its area plan says so.

| Wave | engine                                                                                                                | services                                                                                                                                                    | clients                                   |
| ---- | --------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| 0    | Foundation: 0a, then 0b in parallel (with 03.4, 12.13 and 12.14), then 0c, as in [foundation.md](foundation.md#steps) |                                                                                                                                                             |                                           |
| 1    | 01.3, 03.1                                                                                                            | 09 S1 to S4 without the sandbox, 08.1, 08.2, 06.1, 07.1, 07.9a, 02.1                                                                                        | 12.1, 12.3, 12.4, 11.1                    |
| 2    | 01.4a to 01.4d, 01.5, 01.6, 01.8, 03.2, 03.3, 03.5, 04.1, 04.2, 05.2, 05.3, 05.5                                      | 09 S5 to S7, 02.2, 02.3, 06.2, 06.3, 06.7, 06.10, 07.2, 08.3, 08.13, 08.14, 10.2, 10.10                                                                     | 11.4, 11.6, 11.7, 12.2                    |
| 3    | 01.7, 01.9, 03.6, 04.3 to 04.7, 04.9, 05.4, 05.6                                                                      | 02.4 to 02.6, 06.4, 06.5, 06.8, 06.14, 07.3, 07.4, 07.6 to 07.9, 08.4, 09 W1, W4, W7 to W9, 10.1, 10.5, 10.8                                                | 11.9, 11.17, 11.18, 12.6, 12.7            |
| 4    | 03.7, 03.8, 04.8, 05.7, 05.10, then 05.8, 05.9                                                                        | 02.7 to 02.10, 06.6, 06.9, 06.11 to 06.13, 07.5, 07.10, 08.5 to 08.8, 09 W2, W3, W5, W6, 10.3, 10.4, 10.6, 10.7, 10.9; when 08.8 is done 08.9, 08.11, 08.15 | 11.2, then 11.3; 11.10, 11.16, 12.8, 12.9 |
| 5    | 05.11, 05.12, 05.13                                                                                                   | 08.10a, 08.10b, 08.12, 09 W10, 02.11                                                                                                                        | 11.12, 11.13                              |

Phase 4 is 11.14, 12.10 and 12.11, phase 5 is 12.12, 12.15 is in phase 3.

In wave 3, 01.7 is merged before 11.9, 11.17 and 11.18 start, because it changes the same crates.

**The longest chain** decides the length of the project: foundation with the skeleton, 05.2, 05.6, 05.7, 05.8, 05.11, 05.13, integration. Its packages always get an agent first.

## Work of one agent

Each package goes to one agent, which gets:

1. The package number and its area plan, with [README](README.md), [foundation](foundation.md), [interfaces](interfaces.md) and [verification](verification.md) to read first.
2. The files it may change.
3. The reference, whose code it reads for behaviour.
4. What earlier packages finished and what is still a fake.

The agent finishes when the package's "Done when" holds, its crate passes `cargo fmt`, Clippy and tests, the behaviour table has a test named for each row it covered, and it has committed. It replies with what it built, rows it could not cover, differences from the plan, and requests to other areas.

It stops and asks the coordinator when a trait must change, when the reference contradicts the plan on something users or stored data depend on, or when a behaviour seems worth dropping.

## Work of the coordinator

- Own `interfaces.md`, the shared crates' public types, and the merges. Change a trait in one commit that also fixes all its users.
- Check each result against the reference, not only the agent's report: run its tests, and compare a sample of table rows with the old code.
- Keep the progress table below current, so that a new session can continue.
- Collect questions for the user and ask them together.

## Review

A second agent reviews every package that touches permissions, credentials, stored data, process control or the conversation runtime before it is merged. It starts from the reference code. The other packages are reviewed by area in phase 3.

## Progress

| Wave     | State                      | Notes                                                                  |
| -------- | -------------------------- | ---------------------------------------------------------------------- |
| Planning | Done, waiting for the user | All areas agree with the shared documents; questions are in the README |
