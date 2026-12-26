---
name: gpui-qa
description: >-
  Use when you need to see or check the native GPUI client (`crates/nerve-app`, binary `nerve-gpui`): screenshots, clicking or typing in its UI, reading its accessibility tree, recording an interaction or animation, comparing screenshots, checking layout at desktop window sizes, or measuring performance (slow or laggy UI, frame times, needless re-renders, CPU profiles, a user's trace file). Runs the client in a private Xvfb display against a dev-slot daemon on Linux. To design something new use gpui-mock; for Rust logic use `cargo test`.
---

# GPUI QA

`scripts/uidriver.py` drives the native client `nerve-gpui` the way Puppeteer drives a web page: accessibility tree, real input, resizing, screenshots, recordings and layout audits. Run it from the repository root:

```sh
D="python3 .nerve/skills/gpui-qa/scripts/uidriver.py"
```

## How it sees the UI

Each session runs `nerve-gpui` in its own Xvfb display, with private session and accessibility (AT-SPI) buses and a temporary HOME, and no access to the sound cards, so it never touches the user's display, buses, speakers or data. Do not point it, or any other capture tool, at the user's display.

The client does not start a daemon. It connects to the daemon of the Nerve home you pass, over loopback, so that daemon must already be running. Use a dev slot (`data/storage-N`), never the user's `~/.nerve`, which holds their real conversations, and never the slot of the daemon hosting you (`$NERVE_HOME` names it).

When a check creates conversations, do it in the project `/home/tlm/Projects/TestApp` (add it in the client if the slot lacks it), with the slot's model set to Haiku 5.5, or Sonnet 5.5 for delegation, plans and multi-step edits, so checks stay cheap and leave real projects alone.

The tree comes from GPUI's AccessKit output: only elements with an `.id(..)` **and** a `.role(..)` appear, named by their `.aria_label(..)`. An element missing from the tree cannot be selected or audited. Treat that as a defect in the component (`crates/nerve-ui` or `crates/nerve-app/src/views`) and fix it there, because screen readers miss it too. AccessKit exposes neither the text of the composer nor `aria_expanded`, so confirm typed text and a project's collapsed state with a screenshot.

## Procedure

1. **Build the client** after any Rust change, or the session runs stale code:
   `cargo build -p nerve-desktop`
2. **Run a dev daemon** on a slot. If none is running, copy the user's data to a free slot and start it in the background: `cargo xtask storage copy --slot N` (keeps no OAuth sign-in), then `cargo xtask server --slot N`. For API keys and accounts in an existing slot: `cargo xtask storage copy-secrets --slot N` while it is stopped. Stop it when you finish if you started it.
3. **Read [learnings.md](learnings.md)**: confirmed quirks of the driver and of each view.
4. **Start a session**: `$D start --slot N --profile laptop`, or `--home DIR` for another dev home.
   - Size: `--profile NAME` (table below) or `--size WxH`; default 1280×800.
   - `--theme NAME` (`nerve-dark` default, `nerve-light`, `melange-dark`, `melange-light`, `graphite`, `indigo`), `--light` for `nerve-light`, `--scale 2` for HiDPI.
   - `--no-a11y` runs as most users do, with views cached (`nerve_ui::components::cached_view`). It has no tree, only `X,Y` targets and `shot`. After changing a cached view, compare its `shot` with one from a normal session: layout or stale-content bugs in cached views show only here.
   - Parallel sessions: `--session NAME` before the command on every call (`$D --session wide tree`).
   - Mock lab: `$D start --lab MOCK [--option ID|all] [--state ID] [--lab-size panel|narrow|phone|laptop|desktop] [--alone]` instead of `--slot`. It builds and runs a mock from `crates/nerve-lab/mocks/` and needs neither step 1 nor step 2. Making mocks: the `gpui-mock` skill.
5. **Observe:** `$D tree -i` lists interactive elements as `e12 button 'Send' [x, y, w, h] [states]`. Drop `-i` to see containers too, such as the `log 'Transcript'`. Each session has a fresh HOME, so the dock layout (`~/.config/nerve-gpui/layout.json`) starts at the defaults.
6. **Act** on a ref from the last `tree`/`find`, a selector, or `X,Y`. Every action waits for the UI to settle before it returns.
7. **Verify** with a fresh `tree`, `find`, `wait`, `shot` or `diff`. Look at screenshots yourself with your image reader. A command that exited 0 only means the input was sent.
8. **Stop** the session: `$D stop`. It kills every process and deletes the temporary HOME.

Typing into the composer is safe. Pressing Enter or clicking `Send` creates a conversation and runs a real model on the slot's configured provider, so ask the user first.

## Commands

| Goal               | Command                                                                                                                                                                                   |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Accessibility tree | `tree [-i]`, `find SELECTOR`, add `--json` for machine output                                                                                                                             |
| Windows            | `windows` lists them (`*` = active), `window main` switches                                                                                                                               |
| Click, hover       | `click TARGET [--button 3] [--count 2] [--nth N]`, `hover TARGET`                                                                                                                         |
| Keyboard           | `key Tab shift+Tab Return Escape ctrl+k` (xdotool key names), `type "text"`                                                                                                               |
| Drag               | `drag SOURCE TARGET`: press, move in steps, release (panel tabs between docks, dock resize handles as `X,Y`)                                                                              |
| Scroll             | `scroll [TARGET] --dy 5` (wheel steps, positive is down; `--dx` sideways)                                                                                                                 |
| Window size        | `resize 1024x640` (logical px; the session `--scale` is applied)                                                                                                                          |
| Wait               | `wait SELECTOR [--gone] [--timeout 10]`, `settle` (`settled`, `animating` or `unsettled`)                                                                                                 |
| Screenshot         | `shot out.png [--annotate]`; `--annotate` draws each ref and box                                                                                                                          |
| Recording          | `record start out.mp4 [--fps 30]` … actions … `record stop --strip`                                                                                                                       |
| Look at a video    | `frames video.mp4 [out.png] [--fps 4] [--crop X,Y,W,H]`: grid of timestamped frames (max 48); `--crop` enlarges one region. `--rate` prints distinct frames/s per burst of motion instead |
| Compare images     | `diff before.png after.png [--out marked.png] [--threshold N]`; exit 1 when they differ                                                                                                   |
| Layout audit       | `audit --profile desktop` for the current size                                                                                                                                            |
| Every size at once | `sweep [--profiles compact,laptop] [--out DIR]`                                                                                                                                           |
| Performance        | `perf mark`, `perf report`, `perf idle`, `perf cpu` in a `start --perf` session; read [performance.md](performance.md) first                                                              |

**Targets:** a ref (`e12`), a selector, or `X,Y` in window pixels. Selectors: `role`, `role:text` (case-insensitive substring of the name), `role=Exact name`, `role~regex`; an empty role matches any (`:Send`). Roles are AT-SPI names; the client uses `button` (title-bar and panel actions, Send/Stop), `page tab` (dock rail tabs named after their panel, and centre conversation tabs), `list item` (conversations, tool calls), `menu item` (context menus), `entry` (the composer and the Filter field) and `log` (the transcript). A ref is re-found by its role/name path, so after the UI changes a ref may report as stale. Run `tree` again then.

**Screenshots:** save them under `.nerve/tmp/` (gitignored), not in the repository tree.

**Recordings** are for motion (streaming text, spinners, hover feedback); a screenshot is cheaper for a static state. You cannot watch an MP4, so read the PNG from `record stop --strip` or `frames`; raise `--fps` and add `--crop` for a short transition on one element. A recording keeps the size it had at `record start`, so resize first. The window is X-focused, so it renders at up to 60 fps: check smoothness with `record start --fps 60` and `frames --rate --crop` on the animating element, at 1024×640 or smaller. Measure frame rates on a release build (`cargo build --release -p nerve-desktop`, `start --binary target/release/nerve-gpui`): a debug build re-renders at about 30 fps. `--rate` skips frames that changed little, so eased tails and fades read low.

**Comparing:** `diff` only lossless screenshots from `shot`. Frames taken from an MP4 carry compression noise and differ in a large share of pixels even when nothing moved. Live daemon data changes between runs (new conversations, relative dates), so diff two shots from one session rather than against an old baseline.

**Keyboard focus:** after `key Tab`, run `tree -i` and look for `[focused]`. If no element is focused, focus landed on an element without a role or name; record that as a defect. Confirm visible focus with `shot`.

## Layout audits

`sweep` resizes the window through the profiles, with the pointer parked outside it, and writes per profile a screenshot, an annotated screenshot (findings boxed in red) and the findings, plus `contact.png` (all sizes) and `report.json`, to `target/ui-driver/sweeps/` or `--out`. Read `contact.png` first, then the annotated image of each profile with findings.

| Profile   | Logical size |
| --------- | ------------ |
| `compact` | 720×480      |
| `small`   | 1024×640     |
| `laptop`  | 1280×800     |
| `desktop` | 1440×900     |
| `wide`    | 1920×1080    |

Every profile uses a 24 px minimum target.

| Rule           | Means                                                                                                                                                                      | Usually fix by                     |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| `unlabeled`    | Interactive element, or a list, menu or other group of controls, without an accessible name                                                                                | `.aria_label(..)` on the component |
| `overlap`      | Two interactive elements collide by more than the 4 px focus-ring margin that button hosts may share. One may be completely hidden by the other: check the annotated image | Responsive layout at that size     |
| `cut-off`      | Pushed past the window's left or right edge rather than clipped by a container (vertical overflow is normal scrolling)                                                     | Wrapping, shrinking or collapsing  |
| `small-target` | Element's full bounds are below 24 px                                                                                                                                      | Larger hit area                    |

Judge findings against your change: a new `overlap` or `cut-off` is a regression. Report counts per profile before and after, and look at the images, because the audit sees only elements in the tree.

## Done

- Anything this skill got wrong, lacked, or cost you time on is fixed (next section).
- The view that shows your change was checked at the sizes it affects, with screenshots or a filmstrip you looked at.
- The findings your change targets are gone, and the other profiles have no new findings.
- Every session you started is stopped (`$D stop`, and `$D --session NAME stop` for named ones), and so is any dev daemon you started.
- When you report, give the paths of the evidence. Say what you verified in an image and what is only an audit count. Xvfb captures are review evidence, not visual baselines or proof that a platform works.

## Setup and failures

Needs Linux. Ubuntu: `apt install xvfb xdotool imagemagick dbus at-spi2-core python3-gi gir1.2-atspi-2.0 python3-pil ffmpeg`. A missing tool fails with its name. Errors print `error: …` and exit 2.

- `the app process exited`: the error includes the end of the app's log. Fix the panic, rebuild, then `stop` and `start`.
- `timed out … accessibility tree`: the window opened but published no tree. Check the log for a Vulkan or window error.
- The sidebar header shows `Connecting` or `Offline` instead of `Connected`, or no projects: the slot's daemon is not running or not ready. Check `data/storage-N/daemon.json` and the server's output.

## Improve this skill

This skill improves through use. When it misled you, lacked something you needed, or cost you time, fix it before you finish, so the next agent does not pay again. Keep it small: every agent reads all of `SKILL.md` on every QA task.

| You learned                                                      | Do                                                                                                                                                              |
| ---------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The driver has a bug or lacks a capability, and the fix is small | Fix `scripts/uidriver.py`, add a test to `scripts/test_uidriver.py`, and update the command table if the interface changed. A fixed tool needs no warning text. |
| Text in this skill is wrong or misled you                        | Correct it in place.                                                                                                                                            |
| A way of using the driver that holds for any view                | One or two sentences in the section of `SKILL.md` it belongs to.                                                                                                |
| A quirk of one view or flow                                      | An entry in [learnings.md](learnings.md), in the format at its top.                                                                                             |
| A defect in the client or the daemon                             | Report it to the user. If agents need a workaround until it is fixed, also add a learnings entry, to be deleted with the fix.                                   |

- Record only what you confirmed by running it, not guesses or failures you could not reproduce.
- Replace before you add: change the sentence or entry that already covers the topic, and delete what has gone stale (a workaround for something now fixed, a sentence the driver no longer matches).
- Budget: `SKILL.md` under 2,000 words (`wc -w`), `learnings.md` under 30 entries. At the limit, merge, move or delete something first.
- Ask the user before you change the isolation rules in "How it sees the UI", drop a check from "Done", or make a large driver change (a new dependency or subsystem).
- After a driver change, run `python3 .nerve/skills/gpui-qa/scripts/test_uidriver.py` and use the changed command in a session.
- List your changes to the skill in your report. In Nerve the user must re-approve the skill (Settings → Skills) before agents get the new version.
