# Design system

The client should feel like a desktop app, not a web page: flat chrome, dense rows, panels instead of pages, keyboard first. Rules for state and rendering are in [`crates/nerve-app/AGENTS.md`](../../crates/nerve-app/AGENTS.md).

## 1. Layout

A title bar, three docks (left, right, bottom) around the centre tabs, and a status bar (`crates/nerve-app/src/shell`). Each dock has a rail of icon tabs, one per panel ([Panel views](panels.md)).

- Panels can be moved between docks and hidden. `⌘B`, `⌥⌘B` and `⌘J` (Ctrl elsewhere) toggle the left, right and bottom dock.
- In a narrow window the docks leave the row and open one at a time as a drawer over the centre. The stored layout does not change.
- Under 640px wide (`nerve_ui::phone`) the client shows its phone views (`src/views/phone`).

## 2. Tokens

The values are in the code; do not copy them here.

| Token                        | File                             |
| ---------------------------- | -------------------------------- |
| Colours of the six themes    | `crates/nerve-ui/src/theme.rs`   |
| Type roles, sizes, elevation | `crates/nerve-ui/src/style.rs`   |
| Motion                       | `crates/nerve-ui/src/motion`     |

- Take colours from the theme's semantic groups (`surface`, `element`, `ghost`, `border`, `text`, `solid`, status tones). No literal colours in views.
- Sizes are in rem, so the UI size setting and zoom scale everything. Use `px` only for 1px borders, hairlines and resize handles.
- Text uses a `TextRole`. Outfit is the only sans face; code, logs and paths use Iosevka.
- Motion comes from `nerve_ui::motion` and follows reduced motion.

## 3. Components

Shared components are in `crates/nerve-ui/src/components` (`mod.rs` lists them). Use one before building a new one, and add a missing variant there rather than in a view.

- Every interactive element is focusable, works from the keyboard and has an AccessKit role and name. An element without both `.id(..)` and `.role(..)` is missing from the accessibility tree.
- A dock panel shows no error banners. Operational errors go to the header notifications (`Hub::notify`); states that are not failures, such as "Not a Git repository", stay in the panel.

## 4. Checking

Use the `gpui-qa` skill: screenshots, the accessibility tree and a layout audit at several window sizes.
