# Native keyboard shortcuts and composer gaps (GPUI client)

**Status:** Steps 1–2 approved, the rest proposed · **Labels:** feature, keyboard, composer, native, desktop-gpui

> The keyboard shortcuts the GPUI client (`packages/desktop-gpui`) lacks, a compact composer toolbar, and text selection in tool cards, notices and folded tool calls. No daemon or database change.

## Problem

Switching tabs, models or messages and stopping a run need the mouse. On a narrow centre the toolbar pickers are cut off. Tool output cannot be selected and copied.

## Current state

- **Web shortcuts:** `workbench-app/src/lib/application/commands/command-registry.ts` (defaults, and which work while typing), `app-shortcuts.svelte.ts` (cycling), `keyboard.ts`; tests beside them.
- **Native shortcuts:** `nerve-app/src/actions.rs` binds quit, new conversation, focus composer (Ctrl/Cmd+L), close tab, close others, refresh, docks, zoom, focus next/previous and Escape. About › Shortcuts (`settings/system/shortcuts.rs`) reads the live keymap. The composer already has setters for model, reasoning, permissions and profile (`composer/state.rs`); `Hub` has `stop`, `open_folder` and `activate_tab`.
- **Narrow toolbar:** web `presentation/composer/ComposerToolbar.svelte` hides attach, profile, permissions and capabilities below 480 px and puts them behind one settings button with a dot for non-default permissions. Native `views/composer/mod.rs` clips the pickers.
- **Selection:** `nerve_ui::selection` and `views/transcript/select/` cover message text, reasoning and code blocks. Tool cards draw plain `StyledText` (`views/transcript/tools/`) and do not join it.
- **Already built, although `desktop-gpui/README.md` lists them as gaps:** `@` mention chips (`views/prompt_editor/mod.rs`, `mention_atoms`), the caret scrolling into view (`reveal_caret` there) and the dictation chip at the caret (`TextArea` inline chip).

## Goals

1. Every web shortcut that has a native target works, adjusted where it would break typing or never arrive.
2. All composer controls stay reachable at any centre width.
3. Text in tool cards, notices and folded tool calls can be selected and copied.

## Non-goals

- A profile update notice in the conversation: it is an entry in the bell ([native-notifications.md](native-notifications.md#profile-updates-in-the-bell)).
- Custom key bindings (the web app has none).
- A bottom dock and its shortcut (the native client has no bottom dock).
- Shortcuts owned elsewhere: go to file and search in files ([native-search.md](native-search.md)), History ([native-history.md](native-history.md)).

## Design

### Shortcuts

Mod is Ctrl on Linux and Windows, Cmd on macOS.

| Command                             | Keys                                   | Note                                                              |
| ----------------------------------- | -------------------------------------- | ----------------------------------------------------------------- |
| New conversation from project       | Mod+Shift+N                            | Opens the title bar's project picker                              |
| Open folder                         | Mod+O                                  |                                                                   |
| Previous, next tab                  | Ctrl+PageUp/Down, Mod+[ and Mod+]      | Mod+[ ] indent in the file editor, so only Ctrl+PageUp/Down there |
| Tab 1–9                             | Mod+1 … Mod+9                          | Not in the file editor                                            |
| Search conversations                | Mod+K                                  | Focuses the Conversations panel's search                          |
| Previous, next message              | Alt+Up, Alt+Down                       | Not while typing; trees keep these keys for reordering            |
| Stop run                            | Mod+.; Linux also Ctrl+Shift+.         | IBus on GNOME takes Ctrl+. for its emoji picker by default        |
| Cycle model, permissions, reasoning | Alt+M, Alt+P, Alt+T; macOS Ctrl+Option | Option+letter types a character on macOS                          |
| Cycle profile                       | Shift+Tab, composer only               | Tab still moves forwards through every control                    |
| Focus composer                      | Escape, plus the existing Mod+L        | Only when there is nothing to dismiss                             |

- Dictation's Alt+V also types a character on macOS; add Ctrl+Option+V there.
- Commands the web app blocks while typing stay blocked, except tab switching, which the composer has no use for.
- Cycling does nothing when the value is locked by the profile or there is one choice.
- Every binding is added to About › Shortcuts.

### Compact toolbar

- The composer measures its own width; below 480 px at 100% zoom it shows the web's compact set: model, context, microphone, stop, send, and a settings button holding profile, permissions and capabilities, with the dot. Attach remains by paste and drop.

### Selection

- Tool argument, output and result text, notice text and the calls inside a fold register as selectable, in reading order, so one drag can span messages and cards. Buttons and headers stay unselectable.
- Copy gives the shown text. Collapsed or truncated parts are not copied; the card's Copy button still gives everything.
- Selecting must not add work to rows off screen (check with the `gpui-qa` performance recipe).

## Contract additions

None expected.

## Work breakdown

Each step stands alone.

1. **Navigation keys:** tabs, messages, search conversations, open folder, project picker, Escape.
2. **Run and composer keys:** stop, the cycling keys, macOS variants.
3. **Compact toolbar.**
4. **Selection:** one kind of tool card at a time, then notices and folds.

## Acceptance

- Each table row works, appears in About › Shortcuts and does not change text in a field or the editor.
- At 1024 px with both docks open every control is reachable and nothing is cut off.
- A drag from a reply through a command's output copies both in order.
