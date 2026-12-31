---
status: active
area: native, android, web
---

# A phone layout made for touch

The phone layout (Android app and phone browsers) gets touch feedback, one safe area, clear cards and simpler pages. The desktop and the transcript keep their look. It comes from the user's review of 2026-12-31.

## Decisions

- **Pressed look: a soft highlight, and cards shrink very slightly** (user, 2026-12-31), rather than a ripple. It starts when the finger lands, because GPUI reports a tap only when it lifts (`crates/nerve-ui/src/press.rs`).
- **Lists have a rubber band at both ends** (user, 2026-12-31; `components/rubber_band.rs`). The transcript has none, because it is shared with the desktop.
- **Every page, sheet and dialog takes its margins from `nerve_ui::phone::safe_area`**, which keeps 16 px free at the bottom even where the system reports nothing covered.
- **Project cards show where the project is, not its whole path**: `~/Projects`. A long place loses whole folders from its middle, never its end (user, 2026-12-31).
- **The phone's Open project page keeps search, recent places, browsing and Open** (user, 2026-12-31). New folder and hidden folders go into its menu. The desktop dialog keeps everything.
- **Sheets and Open project have separate cards** (user, 2026-12-31), with the common conversation actions as tiles and Delete by itself at the end.
- **Open project has one row for back, the path and search** (user, 2026-12-31). Search takes the row over until it is closed.
- **The parts of a project's work keep the labelled tiles of the project page** on their own pages too, with the current one marked. The user asked for labels, corners that are not fully round, and liked these tiles because they are easy to find.
- **Back, the path and search are three separate boxes in that row** (user, 2026-12-31). Tapping the path lets the user type one.
- **Pages, sheets and full-page dialogs move** (user, 2026-12-31). A page slides over the one before it and off it again, a sheet and Open folder come up from the bottom, and the tabs of a page fade. What was tapped in a sheet runs once the sheet has slid away, because GPUI cannot draw a menu that its owner has dropped (`nerve_ui::phone::leave_sheet`). Popovers that close themselves on a choice, other than the composer's, still vanish at once.
- **New floats over the list and hides while it scrolls down** (user, 2026-12-31).

## Tasks

- [x] Paths, safe area, pressed look, rubber band, status, approval, notification settings, diff toolbar, model names.
- [x] Sheets in the chosen design. Done when: the New conversation and conversation menus match the mock on a phone, and desktop menus are unchanged.
- [x] Open project page in the chosen design. Done when: a folder can be found, browsed and opened on a phone paired with another machine.
- [x] Work tabs with labels. Done when: every part has a visible name.
- [x] New button that hides while the list scrolls down.
- [x] Motion between pages and of sheets, and a check of what redraws: nothing while idle, no draw over 7 ms (optimised desktop build at phone size, 2026-12-31).
- [ ] A pass on a real phone. Done when: the pressed look, the rubber band and the rounded corners were tried, and what is wrong is listed here.
