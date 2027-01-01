# Native client learnings

Confirmed quirks of the driver and of specific views. Read "Driver" and the
section for the view you check before you start a session. What belongs here,
and the size budget, is in `SKILL.md` under "Improve this skill".

Entry format: one bullet under the view it concerns (start a section if
needed): **what happens**, then what to do, then `(confirmed YYYY-MM-DD)`.
Update the date when you confirm an entry again, and fix or delete an entry
that no longer matches what you see.

## Driver

- **No window controls (minimize, maximize, close) in screenshots:** Xvfb has
  no window manager, so GPUI falls back to server-side decorations and the
  title bar omits them. They need a real compositor to check.
  (confirmed 2026-12-17)
- **`Found no xinput mouse pointers` in `app.log` is harmless**: clicks and
  wheel scrolls still arrive. (confirmed 2026-12-19)
- **`start` drops most environment variables** (e.g. `SSL_CERT_FILE` for a
  daemon with its own CA): from Python, wrap `Session._spawn_stack` and
  update its `env` dict, then call `Session.start`. (confirmed 2026-12-26)
- **Text links (`InteractiveText`) act on only every second `click`**: down
  and up arrive before a repaint. Hold the button: `Session.move`, then
  `_x('mousedown','1')`, a pause, `_x('mouseup','1')`. (confirmed 2026-12-26)
- **The fold fixture never rests for long** (`NERVE_GPUI_FIXTURE_FOLDS`):
  it follows the tail and restarts after 8 s idle, so headers move between
  `tree` and `click`. Record expand/collapse on a real conversation of a
  QA slot instead (`cargo xtask qa ask`). (confirmed 2026-12-19)
- **Sessions have no audio device** until a PipeWire runs in the session's
  temporary HOME. To hear-check playback, start `pipewire` and `wireplumber`
  with `XDG_RUNTIME_DIR` and `HOME` set to that folder, a
  `support.null-audio-sink` in `config/pipewire/pipewire.conf.d/` and
  `wireplumber.profiles = { main = { hardware.audio = disabled } }`, so no
  sound card is used; `pw-cli ls Node` shows `alsa_playback.nerve-gpui`
  while the client plays, and `pw-record` captures it. (confirmed 2026-12-23)
- **Disabled buttons and menu items show `not-focusable`**: that is correct;
  enabled controls take focus. (confirmed 2026-12-17)

## Docks and panels

- **Rail tabs are `page tab` named after the panel** (`page tab=Files`);
  right-click one (`click … --button 3`) for the move/hide menu. Dropping a
  tab with `drag` onto another rail tab inserts before it; onto a closed
  dock's edge (e.g. `1265,300` at 1280 wide) opens that dock.
  (confirmed 2026-12-17)
- **Dock resize handles are not in the tree**: drag from the dock's inner
  edge as `X,Y`, e.g. `drag 277,400 360,400` for the default left dock.
  (confirmed 2026-12-17)

## Conversations panel

- **Conversation names are full titles**, while the row shows a truncated
  title. Match with a substring: `click 'list item:Check why'` (add `--nth`
  when titles repeat). The list is virtualised, so only rows near the
  viewport are in the tree. (confirmed 2026-12-17)

## Composer

- **`audit` reports `small-target` on the composer and Filter `entry`**
  (22 and 18px tall): the text area is one line tall when empty. The
  composer's surrounding box also focuses it on click; the Filter field does
  not yet. (confirmed 2026-12-17)
- **Toolbar triggers are `button`s named by purpose, not by value:**
  `button=Agent profile`, `button=Model`, `button=Permissions`, and
  `button:Skills` / `button:Sub-agents` (names carry counts, e.g.
  `Skills (4/18)`). Their panels are pickers: `type` filters, `key Down`,
  `key Return` picks, `key Escape` closes. (confirmed 2026-12-17)
- **Clicking a suggestion chip sends its prompt**; use
  `click 'button=Create a PR' --button 3`, which only drafts it into the
  editor. (confirmed 2026-12-17)
- **The mic needs a virtual microphone**: without one, "could not start the
  microphone" is expected. In the session's `XDG_RUNTIME_DIR`, `HOME` and bus,
  run `pipewire` with a `support.null-audio-sink` adapter of class
  `Audio/Source/Virtual`, and `wireplumber` with `hardware.audio`,
  `hardware.bluetooth` and `hardware.video-capture` disabled, so it opens no
  real device. Speak with `pw-play --target 0 x.wav` and `pw-link` to its
  input. Dictation itself needs `transcription.enabled` and the pack
  `parakeet-tdt-110m-en`. (confirmed 2027-01-01) The attach
  button opens a portal file dialog, which Xvfb lacks. (confirmed 2026-12-17)
- **The header row (suggestions, activity island) has a daemon-free
  preview:** export `NERVE_GPUI_ISLAND_PREVIEW=1` and start with `--home`
  holding `{}` as `daemon.json` (as the fixture). Buttons at the top switch
  states (`button=Many` wraps the chips, `button=Sub-agent`,
  `button=Latest only`); `button=Toggle running` / `Toggle stopping` show
  the composer's Stop growing into the send cluster. The island's tabs are
  `button:Agents:` / `button:Commands:`, its rows `list item`s with a
  `button:Stop <name>`. Clicks only log, so nothing runs. Running rows pulse,
  so `shot` waits out its settle timeout: use `record` for states that last
  seconds, such as the armed Stop. (confirmed 2026-12-24)
- **Prompt suggestions depend on the project's git state:** the nerve
  project shows "Commit N changes" / "Create a PR"; a clean project shows
  none. (confirmed 2026-12-17)

## Title bar and tabs

- **Title bar selectors:** `button=Switch project` opens the projects picker
  (type to filter or type a path for an "Open …" row); quick project tabs are
  `page tab`s named by project (`: <status>` appended when active);
  `button:Notifications` is the bell. Dock toggles moved to the status bar
  (`button=Toggle left panel`). (confirmed 2026-12-17)
- **Closing every tab** (`button=Close New conversation`, then each
  conversation's `Close <title>`) shows the empty centre with shortcut hints
  and no composer. (confirmed 2026-12-17)
- **Sessions have a temporary HOME and their own local storage**, so `~` paths
  in the projects picker show the session home, and layout, project visits and
  composer drafts start empty. To check that state survives a restart, export
  `NERVE_GPUI_STORAGE=<file>` before both `start`s; the driver's `--theme`
  always overwrites the stored theme. (confirmed 2026-12-17)

## Status bar

- **Popover triggers are `button`s named by purpose:** `button=Open
subscription usage details`, `button=Open layout controls` (inside:
  `button=Zoom in`, `check box=Left panel`), `button=Open daemon
status`, `button:pending` for waiting conversations. Below 640px wide the
  bar drops the branch and layout control. Usage data needs a slot whose
  provider reports subscription usage (slot 4 shows Anthropic and Codex).
  (confirmed 2026-12-19)

## Markdown sample (`NERVE_GPUI_MARKDOWN_SAMPLE`)

- **No daemon needed, but `start` still wants a `daemon.json`:** export
  `NERVE_GPUI_MARKDOWN_SAMPLE=1` (`=stream` streams and restarts after 3 s)
  and pass `--home` a scratch dir under `local/scratch/` holding `{}` as
  `daemon.json`. Code-block Copy buttons are `button=Copy code` (hidden
  until hovered); links are not in the tree, so click them as `X,Y`. A
  `PATH` with a stub `xdg-open` that logs its arguments shows which link
  opened. (confirmed 2026-12-18)

## Transcript and its fixture (`NERVE_GPUI_FIXTURE=N`)

- **The fixture needs no daemon** but `start` wants a `--home` holding `{}`
  as `daemon.json` (as the Markdown sample). Its window is the transcript
  over a strip with the composer's activity island, so `button=Jump to
latest` appears there after a wheel up. The scrollbar lingers only 1 s,
  and `shot` after an action can land after it has faded: `record` the
  action and read the lane (rightmost 8 px) from the frames instead.
  (confirmed 2026-12-18)
- **Tool folds have a daemon-free run:** add `NERVE_GPUI_FIXTURE_FOLDS=steady`
  (or `burst`, `slow`) to the fixture; it repeats a scripted run of eight
  calls that absorb into a fold at the live pace and drain after the run.
  It follows the tail, so fold headers move: `scroll --dy -3` first, then
  `hover`/`click` by `X,Y` from a fresh `tree`. (confirmed 2026-12-18)
- **Keyboard checks work in the fixture and the island preview:** both bind
  Tab, Shift+Tab and Escape as the workspace does. After `key Tab`, read
  `[focused]` from `--json tree`; only rows on screen are tab stops (the list
  is virtual). Shift+F10 opens the focused row's context menu. The
  fixture's ask_user cards are not interactive (no form host): check
  answer fields on a live conversation that awaits input.
  (confirmed 2026-12-18)

## Pull request tab

- **The Pull Requests panel lists only open PRs, and a PR link in a
  transcript opens a browser.** To check a merged or closed one, export
  `NERVE_GPUI_STORAGE=<file>`, open any PR of that repository, `stop`,
  replace its number in the file and `start` again: the tab is restored
  with the other PR. (confirmed 2026-12-23)

## Files panel

- **Tree items select on a single click and open on a double click:**
  `click 'tree item=README.md' --count 2` opens the file tab; a single
  click only highlights the row. (confirmed 2026-12-20)

## PDF view

- **The PDF view runs daemon-free:** export `NERVE_GPUI_PDF_PREVIEW=<file.pdf>`
  and start with `--home` holding `{}` as `daemon.json`. Pages have no tree
  entries; drag and click by `X,Y` from a `shot`. There is no `xclip`: read
  the clipboard with `DISPLAY=:N python3 -c "import tkinter as t; r=t.Tk();
r.withdraw(); print(r.clipboard_get())"` (`N` from `start`'s output).
  (confirmed 2026-12-21)
