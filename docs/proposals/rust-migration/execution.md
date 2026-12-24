# Execution

How the work is split between agents and in which order. Part of the [Rust migration](README.md). Nothing here starts before the user says so.

## Before phase 0

- [ ] The user answered the questions that block work (marked in the [README](README.md#questions-for-the-user)).
- [ ] The fixes listed in [verification.md](verification.md#fixes-made-on-main) are on `main`, and a 0.44.x release was cut from that commit. It becomes the base.
- [ ] At least 200 GB of disk is free. The two `target` directories hold about 234 GB of build output that can be rebuilt.
- [ ] The nine npm placeholders for that release exist (question W3).
- [ ] Dev slot 3 is stopped while it is copied.

### Work on `main` before the base

Each fix is one small TypeScript change with its own test, reviewed by a second agent. The area plan describes it.

| Change                                       | Described in |
| -------------------------------------------- | ------------ |
| F1                                           | 05           |
| F2, F3                                       | 06           |
| F4, and OAuth removal in `pnpm storage:copy` | 03           |
| F5                                           | 04           |
| F6, F7                                       | 07           |
| Release workflows, runner pin and GPUI icon  | 12.0         |

These are the only TypeScript changes. Only the approved F items are made. The coordinator tags `rust-migration-base` after all of them are on `main` and CI is green.

## Limits of the machine

20 cores, 38 GB of memory. Cargo lets one build at a time use a `target` directory, so agents in one worktree wait for each other, and every further worktree costs disk.

| Worktree    | Areas                                               |
| ----------- | --------------------------------------------------- |
| `reference` | Old server for comparison, at `rust-migration-base` |
| `engine`    | 01, 03, 04, 05                                      |
| `services`  | 02, 06, 07, 08, 09, 10                              |
| `clients`   | 11, 12                                              |

- **At most eight agents work at once:** three each in `engine` and `services`, two in `clients`. Reduce it when builds queue or memory runs short. Set `build.jobs = 6` in each worktree.
- Agents build and test only their own crate (`cargo test -p <crate>`).
- **Every finished package is merged to `rust-migration` at once** by the coordinator, and every agent updates its worktree before it starts a package. No branch lives longer than one package, because areas need each other's finished crates and problems between them must show early.
- **The skeleton must keep working.** CI runs one conversation through it on every merge, and more of the real parts replace fakes as they land.

## Waves

Numbers are area and work package, such as 05.2. Inside a wave everything can run at the same time, within the limit above. A package may start against fakes when the table in its area plan says so.

| Wave | engine                                                                                                                | services                                                                                                                                                    | clients                                                     |
| ---- | --------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| 0    | Foundation: 0a, then 0b in parallel (with 03.4, 12.13 and 12.14), then 0c, as in [foundation.md](foundation.md#steps) |                                                                                                                                                             |                                                             |
| 1    | 01.3, 03.1                                                                                                            | 09 S1 to S4 without the sandbox, 08.1, 08.2, 06.1, 07.1, 07.9a, 02.1                                                                                        | 12.1, 12.3, 12.4, 11.1                                      |
| 2    | 01.4a to 01.4d, 01.5, 01.6, 01.8, 03.2, 03.3, 03.5, 04.1, 04.2, 05.2, 05.3, 05.5                                      | 09 S5 to S7, 02.2, 02.3, 06.2, 06.3, 06.7, 06.10, 07.2, 08.3, 08.13, 08.14, 10.2, 10.10                                                                     | 11.4 to 11.7, 12.2                                          |
| 3    | 01.7, 01.9, 03.6, 04.3 to 04.7, 04.9, 05.4, 05.6                                                                      | 02.4 to 02.6, 06.4, 06.5, 06.8, 07.3, 07.4, 07.6 to 07.9, 08.4, 09 W1, W4, W7 to W9, 10.1, 10.5, 10.8                                                       | 11.9, 11.17, 11.18, 12.6, 12.7                              |
| 4    | 03.7, 03.8, 04.8, 05.7, 05.10, then 05.8, 05.9                                                                        | 02.7 to 02.10, 06.6, 06.9, 06.11 to 06.13, 07.5, 07.10, 08.5 to 08.8, 09 W2, W3, W5, W6, 10.3, 10.4, 10.6, 10.7, 10.9; when 08.8 is done 08.9, 08.11, 08.15 | 11.2, then 11.3; 11.10, then 11.8; 11.11, 11.16, 12.8, 12.9 |
| 5    | 05.11, 05.12, 05.13                                                                                                   | 08.10a, 08.10b, 08.12, 09 W10, 02.11                                                                                                                        | 11.12, 11.13                                                |

If the dictation proof fails, 06.14 joins wave 4. Phase 4 is 11.14, 12.10 and 12.11, phase 5 is 12.12, 12.15 is in phase 3, and 11.15 comes after the release.

In wave 3, 01.7 is merged before 11.9, 11.17 and 11.18 start, because it changes the same crates. 11.0 is in phase 0.

**The longest chain** decides the length of the project: foundation with the skeleton, 05.2, 05.6, 05.7, 05.8, 05.11, 05.13, integration. Its packages always get an agent first.

## Work of one agent

Each package goes to one agent, which gets:

1. The package number and its area plan, with [README](README.md), [foundation](foundation.md), [interfaces](interfaces.md) and [verification](verification.md) to read first.
2. Its worktree and the files it may change.
3. The path of the reference worktree, whose code it reads for behaviour.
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
