# Native keyboard shortcuts and composer gaps (GPUI client)

**Status:** Built · **Labels:** feature, keyboard, composer, native, nerve-gpui

> The keyboard shortcuts the GPUI client (`packages/nerve-gpui`) lacks, a compact composer toolbar, an editing menu in text fields, and text selection in tool cards, notices and folded tool calls. No daemon or database change.

## Problem

Switching tabs, models or messages and stopping a run need the mouse. On a narrow centre the toolbar pickers are cut off. Right-clicking the prompt does nothing. Tool output cannot be selected and copied.

## Before this

- **Web shortcuts:** `workbench-app/src/lib/application/commands/command-registry.ts` (defaults, and which work while typing), `app-shortcuts.svelte.ts` (cycling), `keyboard.ts`; tests beside them.
- **Native shortcuts:** `nerve-app/src/actions.rs` holds every binding (tested in `src/tests/actions.rs`), `shell/workspace/keys.rs` handles them, and `nerve-ui/src/platform.rs` picks the platform. About › Shortcuts (`settings/system/shortcuts.rs`) reads the live keymap.
- **Narrow toolbar:** web `presentation/composer/ComposerToolbar.svelte` hides attach, profile, permissions and capabilities below 480 px and puts them behind one settings button with a dot for non-default permissions. Native `views/composer/mod.rs` clips the pickers.
- **Editing menu:** web `presentation/composer/ComposerEditor.svelte` (`menuItems`). Native `nerve-ui/src/text_area.rs` has the actions (`undo`, `redo`, `cut`, `copy`, `paste`, `select_all`) but handles only the left mouse button. Its `paste` calls `read_from_clipboard`, which always returns nothing in GPUI's web backend; Ctrl+V works there through the browser's own paste event.
- **Selection:** `nerve_ui::selection` and `views/transcript/select/` cover message text, reasoning and code blocks. Tool cards draw plain `StyledText` (`views/transcript/tools/`) and do not join it. The transcript's context menu (`views/transcript/menu.rs`) already offers Copy, Quote and Read selection for whatever is selected.
- **Already built:** `@` mention chips (`views/prompt_editor/mod.rs`, `mention_atoms`), the caret scrolling into view (`reveal_caret` there) and the dictation chip at the caret (`TextArea` inline chip).

## Goals

1. Every web shortcut that has a native target works, adjusted where it would break typing or never arrive.
2. All composer controls stay reachable at any centre width.
3. Right-clicking a text field offers the usual editing commands, on the desktop and in the browser.
4. Text in tool cards, notices and folded tool calls can be selected and copied.

## Non-goals

- A profile update notice in the conversation: it is an entry in the bell ([native-notifications.md](native-notifications.md#profile-updates-in-the-bell)).
- Custom key bindings (the web app has none).
- A bottom dock and its shortcut (the native client has no bottom dock).
- Touch: long press, selection by finger and the phone layout are in [native-mobile-web.md](native-mobile-web.md).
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
- Commands the web app blocks while typing stay blocked, except tab switching, Search conversations and New conversation from project: they change no text, and the composer has the focus most of the time.
- Cycling does nothing when the value is locked by the profile or there is one choice.
- Every binding is added to About › Shortcuts.

### Compact toolbar

- The composer measures its own width; below 480 px at 100% zoom it shows the web's compact set: model, context, microphone, stop, send, and a settings button holding profile, permissions and capabilities, with the dot. Attach remains by paste and drop. Wider toolbars truncate labels before anything is cut off.

### Editing menu

- **Items**, as on the web: Undo, Redo | Cut, Copy, Paste | Select all, each with its shortcut.
- **Where:** built into `TextArea`, so the composer and every other field using it get the same menu. It opens on right-click, Shift+F10 and the Menu key.
- **Disabled items:** Undo and Redo without history; Cut and Copy without a selection or in a masked field; everything that changes text in a disabled field.
- **Selection:** a right-click inside the selection keeps it; elsewhere it moves the caret there first. Closing the menu returns the focus to the field with the selection intact.
- **Paste** from the menu uses GPUI's `read_from_clipboard_async`, started directly by the click, because browsers only allow the read during a user action. It then takes the same path as Ctrl+V, so images and copied files still work. The browser may ask for permission and needs HTTPS; if it refuses, a notice says to use Ctrl+V (Cmd+V on macOS).

### Selection

- Tool argument, output and result text, notice text and the calls inside a fold register as selectable, in reading order, so one drag can span messages and cards. Buttons and headers stay unselectable.
- Copy gives the shown text. Collapsed or clipped parts are not copied; the card's Copy content still gives everything. Exception: a card inside the selection that was never on screen (Shift+click after a jump) gives its whole content.
- Selecting must not add work to rows off screen (check with the `gpui-qa` performance recipe).

## Contract additions

None expected.

## Work breakdown

Each step stands alone.

1. **Navigation keys:** tabs, messages, search conversations, open folder, project picker, Escape.
2. **Run and composer keys:** stop, the cycling keys, macOS variants.
3. **Compact toolbar.**
4. **Editing menu**, then its Paste in the browser.
5. **Selection:** one kind of tool card at a time, starting with command output, then notices and folds.

## Acceptance

- Each table row works, appears in About › Shortcuts and does not change text in a field or the editor.
- At 1024 px with both docks open every control is reachable and nothing is cut off.
- Every menu item works in the composer on the desktop and in the browser, and Undo reverts a Cut or Paste made from the menu.
- A masked field never offers Cut or Copy.
- A drag from a reply through a command's output copies both in order, with Ctrl/Cmd+C and with Copy selection in the context menu.
