# File tab

Part of [Native file viewer, editor and previews](README.md).

## Tab and pane

- **Tab:** `Tab::File(FileTab { project_id, path, line })` with its `TabKey` and `SavedTab` twins in `tabs.rs`.
  - Deduplicated by project and path. Opening an open file with a line scrolls the existing tab.
  - The title is the file name, and the tooltip is the project-relative path. The leading glyph slot shows an accent dot while the file is dirty.
  - A dirty tab never closes silently. See [Closing with unsaved changes](#closing-with-unsaved-changes).
- **Pane:** `FilePane` (`nerve-app/src/files/pane.rs`) follows `GitDiffPane`. It keeps old content while reloading, and it reloads on `filesystem.project.changed` for its path.
  - It owns a `FileDocument`: the last `FilesystemFileResponse`, its `revision`, the `draft`, a `dirty` flag and a `saving` flag. The `FileView` is chosen by kind.
- **Display mode:** `Rendered | Source` per tab, for the kinds that have both. It is saved with the tab.
  - The tab's leading icon is the toggle, as on the web (`EditorTabStrip`): an open book while rendered, code while source; its tooltip and accessible name say the action ("Show code" / "Show preview"). While the file is dirty the slot shows the unsaved dot instead.
  - The same toggle is in the source editor's right-click menu ("Show preview"), the rendered view's right-click menu ("Show code") and the More menu. There is no toolbar switch.

## Kind detection

`nerve-app/src/files/kind.rs` ports `fileRenderKind` and `defaultFileDisplayMode`:

- **Inputs:** the response `type` (`text | image | video | audio | binary`), `mimeType` and the extension.
- **Kinds:** `Code`, `Markdown`, `Mermaid`, `Svg`, `Html` (code with Open in browser), `Image`, `Audio`, `Video`, `Pdf`, `Binary`, `TooLarge`.
- **Defaults:** rendered for Markdown, Mermaid and SVG. Source when a line is targeted or the rendered content is empty (front matter or comments only).
- **Drift guard:** a Rust test table mirrors `file-display.test.ts`, so the two clients stay in step.
- **Where the bytes come from:**
  - Text comes from `GET /api/filesystem/file`.
  - Images, PDF, audio and video are typed by the same response (cheap, no bytes for media), then read from `GET /api/filesystem/media`. This avoids the 5 MiB base64 limit for images and serves PDFs, which the file route reports as `binary`.

## Save and conflicts

- **Unsaved indicator:**
  - The tab's leading glyph slot shows an accent dot while the draft differs from disk; it disappears once saved. A rendered preview's Save button also carries an accent dot.
  - There is no "Unsaved changes" notice.
- **Save** (Ctrl/Cmd+S, or the editor's right-click menu; rendered previews also have the toolbar):
  - Sends `PUT /api/filesystem/file` with `expectedRevision`.
  - On success, the response replaces the document. Typing that happened during the save stays in the draft, as the web's `reconcileSavedFileDraft` does.
- **409 `FILE_REVISION_CONFLICT`:** a `FloatingNotice` (warning) says "Changed on disk", with:
  - **Reload:** discards the draft.
  - **Overwrite:** saves again with the new revision.
  - **Compare:** opens the diff view of disk against the draft.
- **External change while clean:** the tab reloads silently, keeping the scroll position and cursor line.
- **External change while dirty:** the same notice as a 409, shown before the save is attempted.
- **Not editable** (truncated, not UTF-8, symlink, outside the project): the editor is read-only, and an info `FloatingNotice` gives the reason, as the web does.

## Auto save

The web app has no auto save; this is new.

- **Modes:**
  - **After delay** (default): saves 1 s after typing stops.
  - **On focus change:** saves when the tab, pane or window loses focus.
  - **Off.**

  The mode is a client setting in `LocalStorage` (`editor.autoSave`). It is set from the editor's right-click menu (under the "Auto save" group), and later from the client settings page.

- **Other editor settings:** soft wrap (right-click menu) and the find panel's match case, whole word and regex toggles are remembered in `LocalStorage` (`editor.prefs`, as `wrapLines`, `matchCase`, `wholeWord`, `regex`). New tabs apply them without being set again.

- **What it saves:** auto save goes through the same `PUT` with `expectedRevision` as a manual save. Saves run one at a time per tab; edits made during a save trigger the next one.
- **On a conflict** (409, or a change on disk while dirty), auto save stops for that tab and the changed-on-disk notice appears. It resumes after the user picks Reload, Overwrite or Compare. Auto save never overwrites someone else's change.
- **Not saved automatically:** read-only files and files with a save error. An error shows a warning notice with Retry (and a warning dot on a preview's Save button).

## Closing with unsaved changes

A tab with unsaved changes is never closed without the user's decision.

- **Closing the tab** (close button, middle click, Ctrl/Cmd+W, Close others or Close all) first flushes a pending auto save. If the tab is still dirty, a modal asks:
  - **Save and close** (default, Enter): closes only after the save succeeds. On a conflict or error, the tab stays open and shows the notice.
  - **Discard changes** (destructive): needs an explicit click.
  - **Cancel** (Escape).
- **Several dirty tabs** (Close all, closing a dock, quitting the app): one modal lists the files and offers Save all and close, Discard all, or Cancel.
- **Disconnects:** losing the daemon connection doesn't close tabs. Drafts stay in memory, and saving resumes on reconnect.
- **Crash safety:** drafts of dirty tabs are mirrored to `LocalStorage` (`files.drafts`, debounced). A tab restored after a crash or kill offers its draft back if the file's revision is unchanged.

## Links

These open file tabs instead of the system's default app:

- local paths and `file://` links in transcript Markdown (a port of `parseLocalFileHref`);
- tool-card paths;
- Files panel activation;
- links between files in a rendered Markdown file.

"Open in default app" stays in the context menus.

## Remote daemon

Project paths name files on the daemon's machine (`files/local.rs`). The client can't assume they exist locally.

| Concern                        | Behaviour                                                                                                                                                                                                                                                           |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Reading, saving, watching      | Only through the daemon: `/api/filesystem/file`, `/api/filesystem/media`, `filesystem.project.changed`.                                                                                                                                                             |
| Large media                    | Streamed with Range (audio, video) or downloaded with progress (images, PDF). There is no size cap beyond memory, but a PDF over 200 MB asks first.                                                                                                                 |
| Open in default app            | Local daemon: opens the path. Remote daemon: **Open a copy** downloads the file through `/api/filesystem/media` to a per-session client temp directory, removed on quit, and opens that. The menu labels it as a copy, because edits to it don't reach the project. |
| Open in browser (HTML)         | Local daemon only. A copy would lose its relative assets.                                                                                                                                                                                                           |
| Reveal in file manager         | Local daemon only.                                                                                                                                                                                                                                                  |
| Copy path                      | Copies the daemon-side path, as the web does.                                                                                                                                                                                                                       |
| Relative resources in Markdown | `![](img.png)` resolves against the file's project path and loads through `/api/filesystem/media`, never from the client's disk.                                                                                                                                    |
| Video                          | ffmpeg runs on the client and reads through the loopback relay ([Audio and video](media.md#reading-the-file)).                                                                                                                                                      |
| Client-only settings           | The ffmpeg location lives in the client's `LocalStorage` (`$NERVE_HOME/gpui/local-storage.json`), not in daemon settings.                                                                                                                                           |

Today `nerve-client` only connects over loopback (`connection.rs`: the local token is accepted only from a loopback peer), so every daemon is local. When remote targets arrive, the connection target says whether the daemon is local, and `files/local.rs` stays the one place that checks it. Until then the remote paths in this table are built and tested by forcing "remote" in a dev flag, so they don't rot.
