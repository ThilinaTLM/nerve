//! A project file in a centre tab. Follows
//! [`GitDiffPane`](crate::git_diff::GitDiffPane): the
//! pane keeps the old content while it reloads, and reloads when the daemon
//! says the file's folder changed.
//!
//! Everything goes through the daemon: `GET`/`PUT /api/filesystem/file` for
//! text, `/api/filesystem/media` for bytes. Saves are serialised per tab,
//! check the file's revision and stop on a conflict.
//!
//! # Adding a view
//!
//! A kind of file gets its own view in three places, all in this file:
//! 1. add the variant to [`FileView`] (placeholders exist for every kind);
//! 2. map the kind to it in [`FileView::for_kind`];
//! 3. render it in [`FilePane::render_view`]. Views read the response from
//!    `self.doc` and, for text, the unsaved text from [`FilePane::draft_text`]
//!    (rendered Markdown, Mermaid and SVG follow the draft).
//!
//! Views draw their own controls in a `FloatingLayer` (docs/ui/design-system.md);
//! the pane adds no bars.

use crate::capabilities::capabilities;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div,
};
use nerve_client::contracts::{
    FilesystemFileQuery, FilesystemFileResponse, FilesystemFileSaveRequest,
};
use nerve_client::{HttpError, SaveError};
use nerve_ui::code_editor::{
    CodeEditor, CodeEditorEvent, CodeEditorPane, MoreGroup, MoreItem, PaneEvent, language_label,
};
use nerve_ui::components::{Button, ButtonStyle, EmptyState};
use nerve_ui::prelude::*;

use super::autosave::{self, AutoSaveMode};
use super::document::{FileDocument, size_label};
use super::drafts::{self, Draft};
use super::editor_prefs::EditorPrefs;
use super::kind::{DisplayMode, FileKind, has_rendered_view as path_has_rendered_view};
use super::local;
use super::paths::native;
use crate::code_syntax;
use crate::hub::{Hub, HubEvent};
use crate::markdown::highlight::language_for_path;
use crate::model::assign;

mod html_preview;
mod preview;
use crate::tabs::{FileTab, TabKey};
use preview::{Media, PaneMenu, Preview};

/// What the pane shows for its file. One variant per kind of view; the kinds
/// without a dedicated view yet fall back as noted in [`FilePane::render_view`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileView {
    /// The code editor, editable or read-only.
    Code,
    /// A message: not text, nothing to preview.
    Binary,
    /// A message: larger than the daemon reads.
    TooLarge,
    Markdown,
    Mermaid,
    Svg,
    Image,
    Pdf,
    Audio,
    Video,
}

impl FileView {
    pub fn for_kind(kind: FileKind) -> Self {
        match kind {
            FileKind::Code | FileKind::Html => Self::Code,
            FileKind::Markdown => Self::Markdown,
            FileKind::Mermaid => Self::Mermaid,
            FileKind::Svg => Self::Svg,
            FileKind::Image => Self::Image,
            FileKind::Pdf => Self::Pdf,
            FileKind::Audio => Self::Audio,
            FileKind::Video => Self::Video,
            FileKind::Binary => Self::Binary,
            FileKind::TooLarge => Self::TooLarge,
        }
    }

    /// Whether the view shows text through the code editor.
    fn uses_editor(self) -> bool {
        matches!(
            self,
            Self::Code | Self::Markdown | Self::Mermaid | Self::Svg
        )
    }
}

enum Load {
    Loading,
    Ready,
    Failed(SharedString),
}

/// Raised to the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileEvent {
    /// "Compare" on the changed-on-disk notice: show disk against the draft
    /// (`files::compare`).
    CompareRequested,
    /// The "Changes" More item: show the file's Git diff.
    ChangesRequested,
}

/// The cursor and format of the active file, for the status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readout {
    pub line: usize,
    pub column: usize,
    pub selected: usize,
    pub cursors: usize,
    pub indent: String,
    pub eol: &'static str,
    pub encoding: &'static str,
    pub language: &'static str,
}

impl Readout {
    /// `Ln 3, Col 5 · 12 selected`.
    pub fn position(&self) -> String {
        let mut text = format!("Ln {}, Col {}", self.line, self.column);
        if self.cursors > 1 {
            text.push_str(&format!(" · {} cursors", self.cursors));
        }
        if self.selected > 0 {
            text.push_str(&format!(" · {} selected", self.selected));
        }
        text
    }
}

pub struct FilePane {
    tab: FileTab,
    key: TabKey,
    hub: Entity<Hub>,
    editor_pane: Entity<CodeEditorPane>,
    doc: Option<FileDocument>,
    load: Load,
    view: FileView,
    /// Rendered or source, for the kinds with both.
    mode: DisplayMode,
    preview: Preview,
    preview_subs: Vec<Subscription>,
    media: Media,
    media_task: Option<Task<()>>,
    /// The server's sandboxed preview of this HTML file (browser only).
    html_preview: Option<String>,
    /// The `ETag` of the image on screen.
    etag: Option<String>,
    pdf_confirmed: bool,
    /// A More menu opened from a preview's button.
    menu: Option<PaneMenu>,
    active: bool,
    /// A change arrived while the tab was in the background.
    stale: bool,
    /// A change arrived while a save was running.
    recheck: bool,
    /// The first load restores a stored draft once.
    first_load: bool,
    /// A line to show once the text is in.
    pending_line: Option<u32>,
    saving: bool,
    save_again: bool,
    /// The file changed on disk under unsaved text: saving is paused.
    conflict: bool,
    save_error: Option<SharedString>,
    waiters: Vec<oneshot::Sender<bool>>,
    auto_save: AutoSaveMode,
    /// The workspace says the file has Git changes: More offers "Changes".
    changes_available: bool,
    load_task: Option<Task<()>>,
    save_task: Option<Task<()>>,
    autosave_task: Option<Task<()>>,
    draft_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FileEvent> for FilePane {}

impl Focusable for FilePane {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.editor_pane.read(cx).focus_handle(cx)
    }
}

impl FilePane {
    pub fn new(
        tab: FileTab,
        hub: Entity<Hub>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor_pane = cx.new(|cx| CodeEditorPane::new(code_syntax::factory(), window, cx));
        let prefs = EditorPrefs::load(cx);
        editor_pane.update(cx, |pane, cx| {
            pane.apply_prefs(
                prefs.wrap_lines,
                prefs.highlight_occurrences,
                prefs.search_options(),
                window,
                cx,
            )
        });
        let editor = editor_pane.read(cx).editor().clone();
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::on_editor_event),
            cx.subscribe_in(&editor_pane, window, Self::on_pane_event),
            // The rendered view draws the pane's preview toolbar and menu from
            // the outside, so its notifications must reach this pane too.
            cx.observe(&editor_pane, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &hub,
                window,
                |this, _, event: &HubEvent, window, cx| match event {
                    HubEvent::WorkbenchNotice { event_type, data }
                        if event_type == "filesystem.project.changed" =>
                    {
                        this.on_project_changed(data, window, cx)
                    }
                    HubEvent::WorkbenchConnected if this.active => this.check_disk(window, cx),
                    _ => {}
                },
            ),
        ];
        let auto_save = AutoSaveMode::load(cx);
        let mut this = Self {
            key: TabKey::File(tab.id()),
            pending_line: tab.line,
            tab,
            hub,
            editor_pane,
            doc: None,
            load: Load::Loading,
            view: FileView::Code,
            mode: DisplayMode::Source,
            preview: Preview::None,
            preview_subs: Vec::new(),
            media: Media::Idle,
            media_task: None,
            html_preview: None,
            etag: None,
            pdf_confirmed: false,
            menu: None,
            active: false,
            stale: false,
            recheck: false,
            first_load: true,
            saving: false,
            save_again: false,
            conflict: false,
            save_error: None,
            waiters: Vec::new(),
            auto_save,
            changes_available: false,
            load_task: None,
            save_task: None,
            autosave_task: None,
            draft_task: None,
            _subscriptions: subscriptions,
        };
        this.refresh_more_items(cx);
        cx.on_release(|this, cx| {
            this.release_previews(cx);
            this.revoke_html_preview(cx);
        })
        .detach();
        this
    }

    pub fn is_dirty(&self, cx: &gpui::App) -> bool {
        self.editor(cx).read(cx).is_dirty()
    }

    pub fn file_name(&self) -> &str {
        self.tab.file_name()
    }

    /// Reloads the file from disk (`Refresh` on its tab). Unsaved text is
    /// never dropped: the user is told to save or discard it first.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dirty(cx) {
            self.hub.update(cx, |hub, cx| {
                hub.notify(
                    crate::notifications::Level::Warning,
                    "File has unsaved changes",
                    "Save or discard your changes before refreshing.",
                    cx,
                )
            });
            return;
        }
        self.reload(window, cx);
    }

    /// Whether the editor soft-wraps long lines.
    pub fn wrap_lines(&self, cx: &gpui::App) -> bool {
        self.editor_pane.read(cx).wrap_lines(cx)
    }

    /// Flips soft wrap for the tab; the editor remembers the choice as its
    /// default through [`PaneEvent::WrapChanged`].
    pub fn toggle_wrap_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrap = !self.wrap_lines(cx);
        self.editor_pane
            .update(cx, |pane, cx| pane.set_wrap_lines(wrap, window, cx));
        cx.notify();
    }

    fn editor(&self, cx: &gpui::App) -> Entity<CodeEditor> {
        self.editor_pane.read(cx).editor().clone()
    }

    /// The text selected in the editor on one line, while the editor has the
    /// focus.
    pub fn selected_text(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        let editor = self.editor(cx);
        (editor.focus_handle(cx).contains_focused(window, cx))
            .then(|| editor.read(cx).selected_single_line(cx))
            .flatten()
    }

    /// The text as the user sees it, unsaved changes included. Rendered
    /// views read this.
    pub fn draft_text(&self, cx: &gpui::App) -> String {
        self.editor(cx).read(cx).text(cx)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui::App) {
        let editor = self.editor(cx);
        editor.update(cx, |e, cx| e.focus(window, cx));
    }

    /// Shows `line` (1-based), now or once the file is loaded.
    pub fn go_to_line(&mut self, line: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.is_some() && self.view.uses_editor() {
            self.editor(cx)
                .update(cx, |e, cx| e.go_to_line(line as usize, window, cx));
        } else {
            self.pending_line = Some(line);
        }
    }

    /// Only the active tab loads; a tab that was away checks the disk when
    /// shown, and a draft left in the background saves under focus-change
    /// auto save.
    pub fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if active {
            if self.doc.is_none() {
                self.load(window, cx);
            } else if self.stale {
                self.check_disk(window, cx);
            }
            self.publish_readout(cx);
        } else if self.auto_save == AutoSaveMode::OnFocusChange {
            self.save(false, window, cx);
        }
    }

    /// The window lost focus.
    pub fn window_blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto_save == AutoSaveMode::OnFocusChange {
            self.save(false, window, cx);
        }
    }

    // ---------- loading ----------

    fn query(&self) -> FilesystemFileQuery {
        FilesystemFileQuery {
            line: self.pending_line.map(u64::from),
            path: self.tab.path.clone(),
            project_id: self.tab.project_id.clone(),
        }
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stale = false;
        let target = self.hub.read(cx).daemon.clone();
        let query = self.query();
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::file_content(&target, &query).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(response) => this.apply_loaded(response, window, cx),
                Err(e) => {
                    // Keep the old content up when a reload fails.
                    if this.doc.is_none() {
                        this.load = Load::Failed(message(&e).into());
                    }
                    cx.notify();
                }
            });
        }));
    }

    /// Replaces the document with the daemon's reply, keeping the cursor
    /// line of a reload.
    fn apply_loaded(
        &mut self,
        response: FilesystemFileResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A clean tab that already shows this file reloads in place,
        // keeping scroll and cursor.
        let in_place = self.doc.is_some()
            && self.view.uses_editor()
            && !self.is_dirty(cx)
            && self.pending_line.is_none();
        let doc = FileDocument::new(response);
        self.view = FileView::for_kind(doc.kind);
        self.load = Load::Ready;
        self.conflict = false;
        self.save_error = None;
        self.editor_pane
            .update(cx, |p, cx| p.set_external_change(false, cx));
        if self.view.uses_editor() {
            let text = doc.response.text.clone().unwrap_or_default();
            let language = language_for_path(&doc.response.path);
            let editable = doc.editable();
            let reason = doc.read_only_reason();
            let line_start = doc.response.line_start.map_or(1, |l| l as usize);
            let editor = self.editor(cx);
            editor.update(cx, |e, cx| {
                if in_place {
                    e.set_text_preserving_view(&text, window, cx);
                } else {
                    e.open(&text, language, window, cx);
                }
                e.set_read_only(!editable, cx);
            });
            self.editor_pane.update(cx, |p, cx| {
                p.set_read_only_reason(reason.map(Into::into), cx);
                p.set_info_notice(None, cx);
            });
            if self.first_load
                && editable
                && let Some(revision) = doc.revision()
                && let Some(draft) = drafts::get(cx, &self.tab.id())
                && draft.revision == revision
                && draft.text != text
            {
                editor.update(cx, |e, cx| e.set_unsaved_text(&draft.text, window, cx));
                self.editor_pane.update(cx, |p, cx| {
                    p.set_info_notice(Some("Restored your unsaved changes.".into()), cx)
                });
            }
            if let Some(line) = self.pending_line.take().map(|l| l as usize) {
                editor.update(cx, |e, cx| {
                    e.go_to_line(line.saturating_sub(line_start - 1).max(1), window, cx)
                });
            }
            if !in_place {
                self.pick_mode(&text);
            }
            if self.view != FileView::Code {
                self.sync_preview(window, cx);
            } else {
                self.mode = DisplayMode::Source;
                self.apply_mode(cx);
            }
        } else {
            self.apply_mode(cx);
        }
        self.first_load = false;
        self.doc = Some(doc);
        self.sync_dirty(window, cx);
        self.publish_readout(cx);
        if !self.view.uses_editor() && !in_place {
            self.load_media(window, cx);
        }
        cx.notify();
    }

    // ---------- disk changes ----------

    fn on_project_changed(
        &mut self,
        data: &serde_json::Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(notice) = serde_json::from_value::<
            nerve_client::contracts::FilesystemProjectChangedNotice,
        >(data.clone()) else {
            return;
        };
        if notice.project_id != self.tab.project_id || self.doc.is_none() {
            return;
        }
        let parent = super::paths::parent_path(&self.tab.path);
        let mine = notice.full_refresh_required
            || (!super::paths::is_absolute(&self.tab.path)
                && notice.directories.iter().any(|d| d == parent));
        if !mine {
            return;
        }
        if self.active {
            self.check_disk(window, cx);
        } else {
            self.stale = true;
        }
    }

    /// Compares the file on disk with the loaded revision: a clean tab
    /// reloads, a dirty one pauses saving behind the changed-on-disk notice.
    fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stale = false;
        if self.saving {
            self.recheck = true;
            return;
        }
        let target = self.hub.read(cx).daemon.clone();
        let query = FilesystemFileQuery {
            line: None,
            ..self.query()
        };
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::file_content(&target, &query).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Ok(response) = result else { return };
                if this.saving {
                    this.recheck = true;
                    return;
                }
                let same = this.doc.as_ref().is_some_and(|d| {
                    d.response.revision == response.revision
                        && d.response.size == response.size
                        && d.response.mtime_ms == response.mtime_ms
                });
                if same {
                    return;
                }
                if this.is_dirty(cx) {
                    this.conflict = true;
                    this.editor_pane
                        .update(cx, |p, cx| p.set_external_change(true, cx));
                    this.autosave_task = None;
                } else {
                    this.apply_loaded(response, window, cx);
                }
            });
        }));
    }

    /// Reload: drops the draft and the notice, then reads the file.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.hub.read(cx).daemon.clone();
        let query = FilesystemFileQuery {
            line: None,
            ..self.query()
        };
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::file_content(&target, &query).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(response) => {
                    drafts::set(cx, &this.tab.id(), None);
                    this.apply_loaded(response, window, cx)
                }
                Err(e) => {
                    this.save_error = Some(message(&e).into());
                    this.push_save_status(cx);
                }
            });
        }));
    }

    // ---------- editing and saving ----------

    fn on_editor_event(
        &mut self,
        _: &Entity<CodeEditor>,
        event: &CodeEditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            CodeEditorEvent::Changed => {
                self.sync_dirty(window, cx);
                self.sync_preview_text(cx);
                cx.notify();
            }
            CodeEditorEvent::CursorMoved { .. } => self.publish_readout(cx),
            CodeEditorEvent::FocusChanged(false)
                if self.auto_save == AutoSaveMode::OnFocusChange =>
            {
                self.save(false, window, cx)
            }
            _ => {}
        }
    }

    fn on_pane_event(
        &mut self,
        _: &Entity<CodeEditorPane>,
        event: &PaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PaneEvent::SaveRequested => self.save(false, window, cx),
            PaneEvent::ReloadRequested => self.reload(window, cx),
            PaneEvent::OverwriteRequested => self.save(true, window, cx),
            PaneEvent::CompareRequested => {
                cx.emit(FileEvent::CompareRequested);
            }
            PaneEvent::MoreItem(ix) => {
                if let Some(action) = self.more_actions(cx).get(*ix).copied() {
                    self.run_more(action, window, cx);
                }
            }
            PaneEvent::WrapChanged(wrap) => EditorPrefs::set_wrap_lines(cx, *wrap),
            PaneEvent::HighlightOccurrencesChanged(highlight) => {
                EditorPrefs::set_highlight_occurrences(cx, *highlight)
            }
            PaneEvent::SearchOptionsChanged(options) => {
                EditorPrefs::set_search_options(cx, *options)
            }
        }
    }

    /// Offers (or withdraws) "Changes" as the first More item.
    pub fn set_changes_available(&mut self, available: bool, cx: &mut Context<Self>) {
        if self.changes_available != available {
            self.changes_available = available;
            self.refresh_more_items(cx);
        }
    }

    fn refresh_more_items(&mut self, cx: &mut Context<Self>) {
        let groups = self.more_groups(cx);
        self.editor_pane
            .update(cx, |p, cx| p.set_more_groups(groups, cx));
    }

    /// Mirrors the editor's dirty state to the hub (tab indicator, close
    /// guard), the draft store and the auto save timer.
    fn sync_dirty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self.is_dirty(cx);
        let key = self.key.clone();
        self.hub
            .update(cx, |s, cx| s.set_file_dirty(&key, dirty, cx));
        self.publish_readout(cx);
        self.push_save_status(cx);
        self.schedule_draft(cx);
        self.autosave_task = None;
        let editable = self.doc.as_ref().is_some_and(FileDocument::editable);
        if dirty
            && editable
            && !self.conflict
            && !self.saving
            && self.save_error.is_none()
            && self.auto_save == AutoSaveMode::AfterDelay
        {
            self.autosave_task = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(autosave::DELAY).await;
                let _ = this.update_in(cx, |this, window, cx| this.save(false, window, cx));
            }));
        }
    }

    fn push_save_status(&mut self, cx: &mut Context<Self>) {
        let error = self.save_error.as_ref().map(|e| e.to_string());
        self.editor_pane
            .update(cx, |p, cx| p.set_save_error(error, cx));
    }

    /// Keeps the unsaved text in `LocalStorage` (debounced) for crash
    /// recovery.
    fn schedule_draft(&mut self, cx: &mut Context<Self>) {
        let id = self.tab.id();
        self.draft_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(800))
                .await;
            let _ = this.update(cx, |this, cx| {
                let draft = (this.is_dirty(cx))
                    .then(|| this.doc.as_ref().and_then(FileDocument::revision))
                    .flatten()
                    .map(|revision| Draft {
                        revision: revision.to_string(),
                        text: this.draft_text(cx),
                    });
                drafts::set(cx, &id, draft);
            });
        }));
    }

    /// Flushes a pending auto save before a close: `None` when nothing is
    /// waiting to be saved by auto save.
    pub fn save_and_wait_if_auto(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<oneshot::Receiver<bool>> {
        (self.auto_save != AutoSaveMode::Off && self.is_dirty(cx) && !self.conflict)
            .then(|| self.save_and_wait(window, cx))
    }

    /// Saves now, then resolves with whether the tab ended up clean. A
    /// conflict, an error or a read-only file resolve `false`.
    pub fn save_and_wait(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        self.waiters.push(tx);
        self.save(false, window, cx);
        rx
    }

    fn resolve_waiters(&mut self, ok: bool) {
        for waiter in self.waiters.drain(..) {
            let _ = waiter.send(ok);
        }
    }

    /// Saves the draft if it differs from disk. `overwrite` saves over a
    /// version that changed on disk (after the user chose Overwrite).
    pub fn save(&mut self, overwrite: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.autosave_task = None;
        let Some(doc) = &self.doc else {
            return self.resolve_waiters(false);
        };
        let Some(revision) = doc
            .revision()
            .map(str::to_string)
            .filter(|_| doc.editable())
        else {
            return self.resolve_waiters(false);
        };
        if self.saving {
            self.save_again = true;
            return;
        }
        if self.conflict && !overwrite {
            return self.resolve_waiters(false);
        }
        if !self.is_dirty(cx) && !overwrite {
            return self.resolve_waiters(true);
        }
        let rope = self.editor(cx).read(cx).rope(cx);
        let text = rope.to_string();
        self.saving = true;
        self.save_again = false;
        self.save_error = None;
        if overwrite {
            self.conflict = false;
            self.editor_pane
                .update(cx, |p, cx| p.set_external_change(false, cx));
        }
        self.push_save_status(cx);
        let target = self.hub.read(cx).daemon.clone();
        let (project_id, path) = (self.tab.project_id.clone(), self.tab.path.clone());
        self.save_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    // Overwrite saves against the revision now on disk.
                    let expected_revision = if overwrite {
                        let current = nerve_client::file_content(
                            &target,
                            &FilesystemFileQuery {
                                line: None,
                                path: path.clone(),
                                project_id: project_id.clone(),
                            },
                        )
                        .await
                        .map_err(SaveError::Failed)?;
                        current.revision.unwrap_or(revision)
                    } else {
                        revision
                    };
                    nerve_client::save_file(
                        &target,
                        &FilesystemFileSaveRequest {
                            expected_revision,
                            path,
                            project_id,
                            text,
                        },
                    )
                    .await
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_save(result, rope, window, cx)
            });
        }));
    }

    fn finish_save(
        &mut self,
        result: Result<FilesystemFileResponse, SaveError>,
        saved: nerve_ui::code_editor::Rope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match result {
            Ok(response) => {
                self.doc = Some(FileDocument::new(response));
                self.editor(cx).update(cx, |e, cx| e.mark_saved(saved, cx));
                drafts::set(cx, &self.tab.id(), None);
                let dirty = self.is_dirty(cx);
                if dirty && self.save_again {
                    self.save_again = false;
                    self.save(false, window, cx);
                } else {
                    self.save_again = false;
                    self.sync_dirty(window, cx);
                    self.resolve_waiters(!dirty);
                }
                if self.recheck {
                    self.recheck = false;
                    self.check_disk(window, cx);
                }
            }
            Err(SaveError::Conflict(_)) => {
                self.conflict = true;
                self.save_again = false;
                self.editor_pane
                    .update(cx, |p, cx| p.set_external_change(true, cx));
                self.push_save_status(cx);
                self.resolve_waiters(false);
            }
            Err(SaveError::Failed(e)) => {
                self.save_again = false;
                self.save_error = Some(message(&e).into());
                self.push_save_status(cx);
                self.resolve_waiters(false);
            }
        }
        cx.notify();
    }

    // ---------- status bar ----------

    fn readout(&self, cx: &gpui::App) -> Option<Readout> {
        if !self.view.uses_editor() || self.doc.is_none() {
            return None;
        }
        let editor = self.editor(cx);
        let editor = editor.read(cx);
        let info = editor.cursor_info(cx);
        let indent = editor.indent();
        Some(Readout {
            line: info.line,
            column: info.column,
            selected: info.selected,
            cursors: info.cursors,
            indent: if indent.hard_tabs {
                format!("Tabs: {}", indent.size)
            } else {
                format!("Spaces: {}", indent.size)
            },
            eol: if editor.uses_crlf() { "CRLF" } else { "LF" },
            encoding: "UTF-8",
            language: language_label(editor.language()),
        })
    }

    fn publish_readout(&mut self, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        let readout = self.readout(cx);
        let shown = self.hub.read(cx).file_readout.clone();
        shown.update(cx, |shown, cx| {
            if assign(shown, readout) {
                cx.notify();
            }
        });
    }

    // ---------- opening elsewhere ----------

    /// The daemon-side absolute path (what Copy path copies).
    fn absolute_path(&self) -> String {
        native(
            self.doc
                .as_ref()
                .map_or(&self.tab.path, |d| &d.response.path),
        )
    }

    /// "Open in default app" on a local daemon, "Open a copy" on a remote one: the copy is
    /// downloaded through the daemon and opened from a temporary directory.
    fn open_externally(&mut self, cx: &mut Context<Self>) {
        let path = self.absolute_path();
        if local::daemon_is_local() {
            return local::open_with_default_app(std::path::Path::new(&path), cx);
        }
        let target = self.hub.read(cx).daemon.clone();
        super::open::open_copy(
            target,
            self.tab.project_id.clone(),
            self.tab.path.clone(),
            cx,
        );
    }

    // ---------- rendering ----------

    fn open_label(&self) -> &'static str {
        if local::daemon_is_local() {
            "Open in default app"
        } else if !capabilities().local_files {
            match self.view {
                FileView::Audio | FileView::Video => "Play",
                FileView::Pdf => "Open",
                _ => "Download",
            }
        } else {
            "Open a copy"
        }
    }

    /// Whether the file can be handed to another app: a local daemon opens
    /// the path; a remote one needs bytes it can serve (text, media, PDF).
    fn can_open_externally(&self) -> bool {
        local::daemon_is_local()
            || self.doc.as_ref().is_some_and(|d| {
                d.response.text.is_some()
                    || matches!(
                        d.kind,
                        FileKind::Image | FileKind::Pdf | FileKind::Audio | FileKind::Video
                    )
            })
    }

    fn message(
        &self,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        icon: IconName,
        retry: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let (open, copy, again) = (cx.entity(), cx.entity(), cx.entity());
        let path = self.absolute_path();
        let mut actions = div().h_flex().gap_2();
        if retry {
            actions = actions.child(
                Button::new("file-retry", "Retry")
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, window, cx| again.update(cx, |p, cx| p.load(window, cx))),
            );
        }
        if self.doc.is_some() && self.can_open_externally() {
            actions = actions.child(
                Button::new("file-open", self.open_label())
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, _, cx| open.update(cx, |p, cx| p.open_externally(cx))),
            );
        }
        actions = actions.child(
            Button::new("file-copy-path", "Copy path")
                .style(ButtonStyle::Outlined)
                .on_click(move |_, _, cx| {
                    let _ = &copy;
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.clone()))
                }),
        );
        EmptyState::new(title, detail)
            .icon(icon)
            .action(actions)
            .into_any_element()
    }

    /// Draws the current view. Kinds without a dedicated view yet show the
    /// editor (text kinds) or a message (media).
    fn render_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(doc) = &self.doc else {
            return div().into_any_element();
        };
        let size = size_label(doc.response.size);
        let name = doc.response.name.clone();
        match self.view {
            // ADD A VIEW HERE: match its variant and return its element.
            FileView::Code => self.editor_pane.clone().into_any_element(),
            FileView::Markdown | FileView::Mermaid | FileView::Svg => {
                if self.rendered() {
                    self.render_rendered(window, cx)
                } else {
                    self.editor_pane.clone().into_any_element()
                }
            }
            FileView::Binary => self.message(
                "Binary file",
                format!("{name} · {size}. It can't be shown here."),
                IconName::File,
                false,
                cx,
            ),
            FileView::TooLarge => self.message(
                "File too large",
                format!("{name} · {size} is larger than Nerve reads."),
                IconName::File,
                false,
                cx,
            ),
            FileView::Image | FileView::Pdf | FileView::Audio | FileView::Video => {
                self.render_preview(cx)
            }
        }
    }
}

/// A user-presentable failure.
fn message(error: &anyhow::Error) -> String {
    match error.downcast_ref::<HttpError>() {
        Some(e) => e.message.clone(),
        None => format!("{error:#}"),
    }
}

impl Render for FilePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let content = match &self.load {
            Load::Ready => self.render_view(window, cx),
            Load::Loading => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Loading…")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .into_any_element(),
            Load::Failed(error) => {
                let error = error.clone();
                self.message(
                    "Can't open the file",
                    error,
                    IconName::TriangleAlert,
                    true,
                    cx,
                )
            }
        };
        div()
            .size_full()
            .min_h_0()
            .v_flex()
            .when(self.doc.is_none(), |el| el.flex())
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(content)
                    .children(self.render_menu(cx)),
            )
    }
}
