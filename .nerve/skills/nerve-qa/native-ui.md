# The native client

`scripts/uidriver.py` drives `nerve-gpui` the way Puppeteer drives a web page: accessibility tree, real input, resizing, screenshots, recordings and layout audits. Run it from the repository root:

```sh
D="python3 .nerve/skills/nerve-qa/scripts/uidriver.py"
```

## How it sees the UI

Each session runs `nerve-gpui` in its own Xvfb display, with private session and accessibility (AT-SPI) buses and a temporary HOME, and no access to the sound cards, so it never touches the user's display, buses, speakers or data. Do not point it, or any other capture tool, at the user's display.

The tree comes from GPUI's AccessKit output: only elements with an `.id(..)` **and** a `.role(..)` appear, named by their `.aria_label(..)`. An element missing from the tree cannot be selected or audited. Treat that as a defect in the component (`crates/nerve-ui` or `crates/nerve-app/src/views`) and fix it there, because screen readers miss it too. AccessKit exposes neither the text of the composer nor `aria_expanded`, so confirm typed text and a project's collapsed state with a screenshot.

## Procedure

1. **Start a Nerve** with `cargo xtask qa serve` (`SKILL.md`), unless you check a mock or a fixture.
2. **Build the client** after any Rust change, or the session runs stale code: `cargo build -p nerve-desktop`.
3. **Read [learnings.md](learnings.md)**, "Driver" and the section of the view you check.
4. **Produce the state you want to see** with `cargo xtask qa ask`, before or while the client runs. It is faster and more repeatable than typing into the composer; use the composer when the composer is what you check.
5. **Start a session**: `$D start --slot N --profile laptop`, with the slot `qa serve` printed, or `--home DIR` for another dev home.
   - Size: `--profile NAME` (table below) or `--size WxH`; default 1280×800.
   - `--theme NAME` (`nerve-dark` default, `nerve-light`, `melange-dark`, `melange-light`, `graphite`, `indigo`), `--light` for `nerve-light`, `--scale 2` for HiDPI.
   - `--no-a11y` runs as most users do, with views cached (`nerve_ui::components::cached_view`). It has no tree, only `X,Y` targets and `shot`. After changing a cached view, compare its `shot` with one from a normal session: layout or stale-content bugs in cached views show only here.
   - Parallel sessions: `--session NAME` before the command on every call (`$D --session wide tree`).
   - Mock lab: `$D start --lab MOCK [--option ID|all] [--state ID] [--lab-size panel|narrow|phone|laptop|desktop] [--alone]` instead of `--slot`. It builds and runs a mock from `crates/nerve-lab/mocks/` and needs no server. Making mocks: the `gpui-mock` skill.
6. **Observe:** `$D tree -i` lists interactive elements as `e12 button 'Send' [x, y, w, h] [states]`. Drop `-i` to see containers too, such as the `log 'Transcript'`. Each session has a fresh HOME and its own storage file, so the dock layout starts at the defaults.
7. **Act** on a ref from the last `tree`/`find`, a selector, or `X,Y`. Every action waits for the UI to settle before it returns.
8. **Verify** with a fresh `tree`, `find`, `wait`, `shot` or `diff`. Look at screenshots yourself with your image reader. A command that exited 0 only means the input was sent.
9. **Stop** the session: `$D stop`. It kills every process and deletes the temporary HOME.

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
| Layout audit       | `audit` for the current size (`--profile` only names it in the report)                                                                                                                    |
| Every size at once | `sweep [--profiles compact,laptop] [--out DIR]`                                                                                                                                           |
| Performance        | `perf mark`, `perf report`, `perf idle`, `perf cpu` in a `start --perf` session; read `performance.md` first                                                                              |

**Targets:** a ref (`e12`), a selector, or `X,Y` in window pixels. Selectors: `role`, `role:text` (case-insensitive substring of the name), `role=Exact name`, `role~regex`; an empty role matches any (`:Send`). Roles are AT-SPI names; the client uses `button` (title-bar and panel actions, Send/Stop), `page tab` (dock rail tabs named after their panel, and centre conversation tabs), `list item` (conversations, tool calls), `menu item` (context menus), `entry` (the composer and the Filter field) and `log` (the transcript). A ref is re-found by its role/name path, so after the UI changes a ref may report as stale. Run `tree` again then.

**Screenshots:** a tooltip of the element you clicked last can cover others, so `hover` an empty spot first. Save them under `local/scratch/` (gitignored), and the ones your report names under `local/qa/<date>-<topic>/` of the main checkout, also when you work in a worktree.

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

## Setup and failures

Needs Linux. Ubuntu: `apt install xvfb xdotool imagemagick dbus at-spi2-core python3-gi gir1.2-atspi-2.0 python3-pil ffmpeg`. A missing tool fails with its name. Errors print `error: …` and exit 2.

- `the app process exited`: the error includes the end of the app's log. Fix the panic, rebuild, then `stop` and `start`.
- `timed out … accessibility tree`: the window opened but published no tree. Check the log for a Vulkan or window error.
- The sidebar header shows `Connecting` or `Offline` instead of `Connected`, or no projects: the slot's daemon is not running or not ready. Check the output of `qa serve`.
