# Code editor

Part of [Native file viewer, editor and previews](README.md). Controls follow [Floating chrome](floating-chrome.md).

## Engine: `gpui-base`

| Option                                                  | License          | Verdict                                                                                                                                                                    |
| ------------------------------------------------------- | ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Zed `editor` crate                                      | GPL-3.0-or-later | Rejected: Nerve is Apache-2.0. It also needs Zed's `project`, `workspace`, `settings` and theme globals and a git-pinned gpui. Zed's display-map design stays a reference. |
| **`gpui-base` 1.0 editor engine** (longbridge/gpui-kit) | Apache-2.0       | **Chosen.** Unstyled and parser-independent, on our exact `gpui = "=0.3.0"`.                                                                                               |
| `gpui-component` 1.0 `Editor`                           | Apache-2.0       | Rejected. It is a thin styled wrapper over the same engine, and it costs far more (table below).                                                                           |
| Own editor on `TextArea`                                | ours             | Rejected: months of work (display maps, IME, undo, very large files).                                                                                                      |
| `gpui-editor` (iamnbutler), Gram                        | MIT/Apache, GPL  | Rejected: `gpui-editor` is immature (gap buffer, syntect), and Gram is a GPL Zed fork.                                                                                     |

**Measured cost:** clean release builds of a `desktop-gpui` copy on 20 cores. The PoC is in `/tmp/ed`.

|                                | Baseline | + `gpui-base`        | + `gpui-component` (28 grammars)                                            |
| ------------------------------ | -------- | -------------------- | --------------------------------------------------------------------------- |
| New crates                     | —        | +20                  | +77                                                                         |
| Stripped binary                | 100.8 MB | 104.2 MB (+3.4)      | 154.6 MB (+53.8)                                                            |
| Clean release build            | ~240 s   | no measurable change | no measurable change                                                        |
| Second `gpui` or `tree-sitter` | —        | none                 | none, but 4 grammars twice (bash, css, javascript, python at 0.23 and 0.25) |

**What `gpui-component` would cost on top:**

- Its own `Theme` with about 150 colour fields to map.
- `gpui_component::init`, which sets a light theme and registers dialogs, menus, notifications and global key bindings.
- A `Root` element that sets the rem size every frame and wraps the window in its own border, duplicating `nerve-ui/window_frame.rs`.

Both editors look the same once themed, because they run the same engine.

### What the engine gives us

- **Text and editing:**
  - a ropey rope;
  - undo with grouping;
  - multi-cursor;
  - IME (marked text).
- **Layout:**
  - soft wrap and fold display maps;
  - visible-lines-only shaping, so large files stay fast.
- **Search:** search and replace with aho-corasick.
- **Read-only mode.**
- **LSP hooks** (completion, hover, definitions, inlay hints, semantic tokens), but no client.
- **Styling:**
  - All colours come from one `InputEditorStyle` that we set: foreground, gutter, background, selection, caret, active line, invisibles, diagnostics and a highlight resolver. Anything left transparent falls back to `gpui_base::Theme` defaults.
  - The font is inherited from the parent element.
- **Key bindings:** `gpui_base::init(cx)` registers about 90, all scoped to its own key contexts (`Input` and others). No `Root` is needed.

## Integration

- **Dependency:** an exact pin, `gpui-base = "=1.0.0"`. 1.0 shipped on 2026-12-14 and releases come weekly, so each bump is its own PR, checked against the editor tests and the PoC preview. If upstream stalls or breaks badly, we vendor the engine; Apache-2.0 allows it.
- **Wrapper:** `nerve-ui::code_editor::CodeEditor` is the only module that imports `gpui_base`. Its API:
  - open text with a language;
  - read text, dirty state against a saved baseline;
  - read-only;
  - go to line;
  - wrap;
  - cursor and selection info;
  - events: changed, cursor moved, save requested.
- **Theme:**
  - `InputEditorStyle` is built from `theme.rs` tokens, and rebuilt on theme change.
  - Syntax colours use the same `syntax` roles as transcript code blocks, so code looks the same everywhere and matches the web's `--syntax-*`.
  - Comments are italic.
  - `gpui_base::Theme.scrollbar` is set from our scrollbar tokens.
- **Key contexts:** `gpui-base` binds Escape, Enter and Space in its own `Popover` context. `nerve-ui`'s modal and popover use `NervePopover`, so the two never collide.
- **Highlighting:** a new incremental highlighter implements `InputHighlighter`.
  - It parses once, applies `InputEdit`s, reparses incrementally, and highlights the visible ranges.
  - It reuses the grammars and capture-to-role map of `markdown/highlight.rs`, but not its transcript budget (8,000 characters, 160 lines).
  - Fold ranges come from the syntax tree.
  - Grammars grow from 12 toward the web's ~30 languages. The gaps are TOML, Go, Java, C/C++, C#, PHP, SQL, Svelte, Vue, SCSS and Kotlin.

## Look

The target is the web's CodeMirror editor, in our theme:

- a mono font, the transcript code font;
- muted line numbers, with the active line's number in the default text colour;
- fold chevrons in the gutter;
- a subtle active-line background;
- the theme's selection colour;
- the scrollbar lane on the right.

There is no footer inside the pane. Ln/Col, indentation, line ending, encoding and language go in the shell status bar, as in Zed.

## Features

| Feature                                                                          | Source                                                                       |
| -------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| Line numbers, active line, selection, caret                                      | engine + our style                                                           |
| Folding                                                                          | engine fold map + tree-sitter ranges                                         |
| Undo/redo, multi-cursor (`Mod-d` next occurrence, `Mod-Shift-l` all occurrences) | engine                                                                       |
| Find and replace (case, word, regexp, match count, `$1` in regex replace)        | ours (`code_editor/search.rs`, `regex`), in a `FloatingPanel`                |
| Go to line                                                                       | ours, a `FloatingPanel`                                                      |
| Wrap toggle (`wrapLongLines`)                                                    | engine soft wrap                                                             |
| Auto-indent, Tab/Shift-Tab, close brackets                                       | engine where present, otherwise ours                                         |
| Ctrl/Cmd+S                                                                       | ours, saving through the daemon ([File tab](file-tab.md#save-and-conflicts)) |
| Context menu (Cut, Copy, Paste, Select all, Find)                                | `nerve-ui` `ContextMenu`                                                     |
| Large files                                                                      | files over 1 MiB arrive `truncated` and open read-only with a notice         |

**Not in scope:** LSP, completion, minimap, vim mode. The engine's LSP hooks keep LSP open for later.

## WP0: spike

The editor PoC answers these before WP3:

- **Dev preview:** `NERVE_GPUI_EDITOR_PREVIEW=<path>` opens the editor on a local file, for user feedback on look and feel.
- **IME:** checked on Wayland and macOS.
- **Scale:** a 200,000-line file, with time to first paint and p95 frame time while scrolling and typing.
- **Gaps:** which features in the table the engine lacks or does badly, and what our wrapper must add.
