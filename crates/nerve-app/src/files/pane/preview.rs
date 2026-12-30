//! The previews of a file tab, hosted by [`FilePane`]: the rendered views
//! of Markdown, Mermaid and SVG, the daemon-backed loading of images, PDFs,
//! audio and video, and the host actions (Open in default app, Copy path, Set
//! ffmpeg location). Each preview draws one `FloatingLayer`; the host's controls
//! reach it through [`Chrome`] slots. The Rendered/Source toggle lives on
//! the tab icon and in both views' context menus, not in the toolbar.

use std::rc::Rc;
use std::sync::Arc;

use futures::channel::mpsc;
use futures::{FutureExt as _, StreamExt as _, select_biased};
use gpui::{AnyElement, InteractiveElement as _, Pixels, Point, anchored, deferred};
use nerve_client::MediaRequest;
use nerve_ui::components::{
    ContextMenu, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup, MenuEntry,
};

use super::*;
use crate::capabilities::capabilities;
use crate::files::daemon_io::DaemonLoader;
use crate::files::kind::default_display_mode;
use crate::files::previews::{
    Chrome, ImageView, ImageViewEvent, MarkdownFileEvent, MarkdownFileView, MermaidFileView,
    ReadingWidth, SvgFileView,
};
use crate::media::{AudioView, DaemonSource, MediaEvent, VideoView};
use crate::pdf::{PdfEvent, PdfView};

use crate::read_aloud::Source;

/// A PDF over this size is only downloaded after the user agrees.
const LARGE_PDF: u64 = 200 * 1024 * 1024;

/// The view entity of the current kind. A new kind of view adds a variant
/// here and an arm in [`FilePane::render_view`].
pub(super) enum Preview {
    None,
    Markdown(Entity<MarkdownFileView>),
    Mermaid(Entity<MermaidFileView>),
    Svg(Entity<SvgFileView>),
    Image(Entity<ImageView>),
    Pdf(Entity<PdfView>),
    Audio(Entity<AudioView>),
    Video(Entity<VideoView>),
}

/// Where a media download stands.
pub(super) enum Media {
    Idle,
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    /// A PDF over [`LARGE_PDF`], waiting for a yes.
    Confirm(u64),
    Failed {
        title: SharedString,
        detail: SharedString,
    },
}

/// A menu open over the pane, at its pointer.
#[derive(Clone, Copy)]
pub(super) struct PaneMenu {
    pub at: Point<Pixels>,
    pub kind: PaneMenuKind,
}

/// What a menu over the pane offers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaneMenuKind {
    /// An image or media view's More button (and the editor pane's More).
    Actions,
    /// The rendered view's right-click menu.
    Rendered,
}

impl PaneMenu {
    /// The More button of an image or media view.
    pub(super) fn actions(at: Point<Pixels>) -> Self {
        Self {
            at,
            kind: PaneMenuKind::Actions,
        }
    }
}

/// An action of the More menu of a file tab, in the order the editor pane
/// lists them (`MoreItem` index → action).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MoreAction {
    ToggleDisplay,
    Changes,
    /// Copies the whole source of the rendered Markdown.
    CopyContent,
    Width(ReadingWidth),
    AutoSave(AutoSaveMode),
    OpenExternally,
    OpenInBrowser,
    Reveal,
    CopyPath,
}

impl FilePane {
    /// What read aloud reads when it reads this file's Markdown preview.
    pub fn reading_source(&self) -> Option<Source> {
        match &self.preview {
            Preview::Markdown(view) => Some(Source::Document(view.entity_id())),
            _ => None,
        }
    }

    // ---------- Rendered / Source ----------

    /// Whether the rendered view is showing.
    pub(super) fn rendered(&self) -> bool {
        self.view_has_rendered() && self.mode == DisplayMode::Rendered
    }

    fn view_has_rendered(&self) -> bool {
        matches!(
            self.view,
            FileView::Markdown | FileView::Mermaid | FileView::Svg
        )
    }

    /// Chooses the mode a freshly loaded file opens in: the tab's saved
    /// choice, else the kind's default.
    pub(super) fn pick_mode(&mut self, text: &str) {
        self.mode = self
            .tab
            .display
            .unwrap_or_else(|| default_display_mode(&self.tab.path, Some(text), self.tab.line));
    }

    /// The mode the loaded tab is showing; `None` until it has loaded.
    pub fn display_mode(&self) -> Option<DisplayMode> {
        self.doc.is_some().then_some(self.mode)
    }

    /// Whether the file has both a rendered and a source view: from the
    /// loaded kind, else from the path.
    pub fn supports_rendered(&self) -> bool {
        if self.doc.is_some() {
            self.view_has_rendered()
        } else {
            path_has_rendered_view(&self.tab.path)
        }
    }

    /// Switches (and saves with the tab) between the rendered and source
    /// views.
    pub fn set_display_mode(
        &mut self,
        mode: DisplayMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mode = mode;
        self.tab.display = Some(mode);
        let key = self.key.clone();
        self.hub
            .update(cx, |s, cx| s.set_file_display(&key, mode, cx));
        self.apply_mode(cx);
        if mode == DisplayMode::Rendered {
            self.sync_preview_text(cx);
        } else if self.active {
            self.focus(window, cx);
        }
        cx.notify();
    }

    /// Switches between the rendered and source views.
    pub fn toggle_display_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = if self.rendered() {
            DisplayMode::Source
        } else {
            DisplayMode::Rendered
        };
        self.set_display_mode(mode, window, cx);
    }

    /// The mode toggle's label: the view it switches to ("Show code" while
    /// the rendered view shows).
    pub fn toggle_label(&self) -> &'static str {
        if self.rendered() {
            "Show code"
        } else {
            "Show preview"
        }
    }

    /// Tells the editor pane whether it is the visible view and wires its
    /// menus.
    pub(super) fn apply_mode(&mut self, cx: &mut Context<Self>) {
        let visible = !self.rendered();
        self.editor_pane
            .update(cx, |p, cx| p.set_source_visible(visible, cx));
        self.refresh_more_items(cx);
    }

    /// The host's items for a rendered text view: Save with More.
    fn text_chrome(&self) -> Chrome {
        let pane = self.editor_pane.clone();
        Chrome {
            top_end: Some(Rc::new(move |_, cx| {
                pane.update(cx, |p, cx| p.actions_toolbar(cx))
                    .into_any_element()
            })),
        }
    }

    /// The host's items for an image: a More button.
    fn more_chrome(&self, cx: &Context<Self>) -> Chrome {
        let this = cx.weak_entity();
        Chrome {
            top_end: Some(Rc::new(move |_, _| {
                let this = this.clone();
                FloatingToolbar::new("file-actions", "File actions")
                    .group(
                        FloatingToolbarGroup::new().child(
                            FloatingToolbarButton::new("file-more", "More")
                                .icon(IconName::Ellipsis)
                                .on_click(move |event, _, cx| {
                                    let at = event.position();
                                    let _ = this.update(cx, |p, cx| {
                                        p.menu = Some(PaneMenu::actions(at));
                                        cx.notify();
                                    });
                                }),
                        ),
                    )
                    .into_any_element()
            })),
        }
    }

    // ---------- text previews ----------

    /// Builds (or updates) the rendered view of a Markdown, Mermaid or SVG
    /// file from the editor's text.
    pub(super) fn sync_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        self.apply_mode(cx);
        let text = self.draft_text(cx);
        // A Markdown page keeps the whole pane for reading: its actions are
        // in the right-click menu.
        let chrome = if self.view == FileView::Markdown {
            Chrome::default()
        } else {
            self.text_chrome()
        };
        let loader_target = self.hub.read(cx).daemon.clone();
        let project = self.tab.project_id.clone();
        match (self.view, &self.preview) {
            (FileView::Markdown, Preview::Markdown(view)) => {
                view.update(cx, |v, cx| {
                    v.set_text(&text, cx);
                    v.reload_images(cx);
                });
            }
            (FileView::Markdown, _) => {
                let loader = Rc::new(DaemonLoader {
                    target: loader_target,
                    project_id: project,
                });
                let path = self.tab.path.clone();
                let view = cx.new(|cx| MarkdownFileView::new(path, &text, loader, cx));

                self.preview_subs =
                    vec![
                        cx.subscribe(&view, |_, _, event: &MarkdownFileEvent, cx| match event {
                            MarkdownFileEvent::OpenFile { path, line } => {
                                crate::files::open::open_path(path, *line, cx)
                            }
                        }),
                    ];
                self.preview = Preview::Markdown(view);
            }
            (FileView::Mermaid, Preview::Mermaid(view)) => {
                view.update(cx, |v, cx| v.set_source(&text, cx));
            }
            (FileView::Mermaid, _) => {
                let stem = self.file_name().rsplit_once('.').map_or_else(
                    || self.file_name().to_string(),
                    |(stem, _)| stem.to_string(),
                );
                let view = cx.new(|cx| MermaidFileView::new(&text, stem, cx));
                view.update(cx, |v, cx| v.set_chrome(chrome, cx));
                self.preview_subs.clear();
                self.preview = Preview::Mermaid(view);
            }
            (FileView::Svg, Preview::Svg(view)) => {
                view.update(cx, |v, cx| v.set_bytes(text.as_bytes(), cx));
            }
            (FileView::Svg, _) => {
                let view = cx.new(|cx| SvgFileView::new(text.as_bytes(), cx));
                view.update(cx, |v, cx| v.set_chrome(chrome, cx));
                self.preview_subs.clear();
                self.preview = Preview::Svg(view);
            }
            _ => {}
        }
        // The More menu offers the view's own options.
        self.refresh_more_items(cx);
    }

    /// The rendered view follows the draft.
    pub(super) fn sync_preview_text(&mut self, cx: &mut Context<Self>) {
        if !self.rendered() {
            return;
        }
        let text = self.draft_text(cx);
        match &self.preview {
            Preview::Markdown(v) => v.update(cx, |v, cx| v.set_text(&text, cx)),
            Preview::Mermaid(v) => v.update(cx, |v, cx| v.set_source(&text, cx)),
            Preview::Svg(v) => v.update(cx, |v, cx| v.set_bytes(text.as_bytes(), cx)),
            _ => {}
        }
    }

    // ---------- media ----------

    /// Reads the file's bytes through the daemon and shows them: images and
    /// PDFs download (PDFs with progress); audio and video stream by range.
    pub(super) fn load_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let size = doc.response.size as u64;
        let can = capabilities();
        match self.view {
            FileView::Image => self.load_image(window, cx),
            FileView::Pdf if !can.pdf => self.not_here("PDF", cx),
            FileView::Audio | FileView::Video if !can.media => self.not_here("Audio and video", cx),
            FileView::Pdf if size > LARGE_PDF && !self.pdf_confirmed => {
                self.media = Media::Confirm(size)
            }
            FileView::Pdf => self.load_pdf(window, cx),
            FileView::Audio | FileView::Video => self.start_stream(size, cx),
            _ => {}
        }
    }

    /// This build has no view for the file.
    fn not_here(&mut self, what: &str, cx: &mut Context<Self>) {
        self.media = Media::Failed {
            title: what.to_string().into(),
            detail: "Your browser shows this file.".into(),
        };
        cx.notify();
    }

    fn load_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.hub.read(cx).daemon.clone();
        let (project, path) = (self.tab.project_id.clone(), self.tab.path.clone());
        let request = MediaRequest {
            range: None,
            if_none_match: self.etag.clone(),
        };
        self.media_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    nerve_client::media(&target, &project, &path, &request, |_, _| {}).await
                })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(reply) if reply.not_modified => {}
                Ok(reply) => {
                    this.etag = reply.etag;
                    this.show_image(Arc::from(reply.bytes), cx);
                }
                Err(e) => {
                    this.media = Media::Failed {
                        title: "This image can't be loaded".into(),
                        detail: message(&e).into(),
                    };
                    cx.notify();
                }
            });
        }));
    }

    fn show_image(&mut self, bytes: Arc<[u8]>, cx: &mut Context<Self>) {
        self.media = Media::Idle;
        if let Preview::Image(view) = &self.preview {
            view.update(cx, |v, cx| v.set_bytes(bytes, cx));
        } else {
            let view = cx.new(|cx| ImageView::with_bytes(bytes, cx));
            let chrome = self.more_chrome(cx);
            view.update(cx, |v, cx| v.set_chrome(chrome, cx));
            self.preview_subs = vec![cx.subscribe(&view, |this, _, event: &ImageViewEvent, cx| {
                let ImageViewEvent::Failed(detail) = event;
                this.media = Media::Failed {
                    title: "This image can't be previewed".into(),
                    detail: detail.clone(),
                };
                cx.notify();
            })];
            self.preview = Preview::Image(view);
        }
        cx.notify();
    }

    fn load_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.media = Media::Downloading {
            done: 0,
            total: self.doc.as_ref().map(|d| d.response.size as u64),
        };
        let target = self.hub.read(cx).daemon.clone();
        let (project, path) = (self.tab.project_id.clone(), self.tab.path.clone());
        let (tx, mut rx) = mpsc::unbounded::<(u64, Option<u64>)>();
        let download = cx.background_spawn(async move {
            nerve_client::media(
                &target,
                &project,
                &path,
                &Default::default(),
                move |done, total| {
                    let _ = tx.unbounded_send((done, total));
                },
            )
            .await
        });
        self.media_task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut download = download.fuse();
            let result = loop {
                select_biased! {
                    progress = rx.next() => match progress {
                        Some((done, total)) => {
                            let _ = this.update(cx, |this, cx| {
                                this.media = Media::Downloading {
                                    done,
                                    total: total.or(match this.media {
                                        Media::Downloading { total, .. } => total,
                                        _ => None,
                                    }),
                                };
                                cx.notify();
                            });
                        }
                        None => break download.await,
                    },
                    result = download => break result,
                }
            };
            let _ = this.update(cx, |this, cx| match result {
                Ok(reply) => this.show_pdf(Arc::from(reply.bytes), cx),
                Err(e) => {
                    this.media = Media::Failed {
                        title: "This PDF can't be loaded".into(),
                        detail: message(&e).into(),
                    };
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn show_pdf(&mut self, bytes: Arc<[u8]>, cx: &mut Context<Self>) {
        self.media = Media::Idle;
        let name = self.file_name().to_string();
        let view = cx.new(|cx| PdfView::new(bytes, name, cx));
        self.preview_subs = vec![cx.subscribe(&view, |this, _, event: &PdfEvent, cx| {
            let PdfEvent::Failed(detail) = event;
            this.media = Media::Failed {
                title: "This PDF can't be shown".into(),
                detail: detail.clone().into(),
            };
            cx.notify();
        })];
        self.preview = Preview::Pdf(view);
        cx.notify();
    }

    /// The user agreed to download a large PDF.
    fn confirm_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pdf_confirmed = true;
        self.load_pdf(window, cx);
    }

    fn start_stream(&mut self, size: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let target = self.hub.read(cx).daemon.clone();
        let source = Arc::new(DaemonSource::new(
            target,
            self.tab.project_id.clone(),
            self.tab.path.clone(),
            size,
            doc.response.mime_type.clone(),
        ));
        let name = doc.response.name.clone();
        self.media = Media::Idle;
        let handler = |this: &mut Self, event: &MediaEvent, cx: &mut Context<Self>| match event {
            MediaEvent::Open => this.open_externally(cx),
            MediaEvent::CopyPath => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(this.absolute_path()))
            }
            MediaEvent::More(at) => {
                this.menu = Some(PaneMenu::actions(*at));
                cx.notify();
            }
        };
        if self.view == FileView::Audio {
            let view = cx.new(|cx| AudioView::new(source, &name, cx).with_open_action());
            self.preview_subs = vec![cx.subscribe(&view, move |this, _, e: &MediaEvent, cx| {
                handler(this, e, cx)
            })];
            self.preview = Preview::Audio(view);
        } else {
            let view = cx.new(|cx| VideoView::new(source, cx).with_open_action());
            self.preview_subs = vec![cx.subscribe(&view, move |this, _, e: &MediaEvent, cx| {
                handler(this, e, cx)
            })];
            self.preview = Preview::Video(view);
        }
        cx.notify();
    }

    /// Frees the textures of the views that hold some; called when the tab
    /// closes.
    pub(super) fn release_previews(&mut self, cx: &mut gpui::App) {
        match &self.preview {
            Preview::Markdown(v) => v.update(cx, |v, cx| v.release(cx)),
            Preview::Image(v) => v.update(cx, |v, cx| v.release(cx)),
            _ => {}
        }
    }

    // ---------- More actions ----------

    /// The More menu's actions after the editor pane's own items.
    pub(super) fn more_actions(&self, cx: &gpui::App) -> Vec<MoreAction> {
        let mut actions: Vec<MoreAction> = Vec::new();
        if self.view_has_rendered() {
            actions.push(MoreAction::ToggleDisplay);
        }
        if self.changes_available {
            actions.push(MoreAction::Changes);
        }
        if let (true, Preview::Markdown(_)) = (self.rendered(), &self.preview) {
            actions.push(MoreAction::CopyContent);
            actions.extend(ReadingWidth::ALL.map(MoreAction::Width));
        }
        // Auto save is about editing, so only the code editor offers it.
        if !self.rendered() {
            actions.extend(AutoSaveMode::ALL.iter().map(|m| MoreAction::AutoSave(*m)));
        }
        if self.can_open_externally() {
            actions.push(MoreAction::OpenExternally);
        }
        if local::daemon_is_local() {
            if self.doc.as_ref().is_some_and(|d| d.kind == FileKind::Html) {
                actions.push(MoreAction::OpenInBrowser);
            }
            actions.push(MoreAction::Reveal);
        }
        if self.can_preview_html(cx) {
            actions.push(MoreAction::OpenInBrowser);
        }
        actions.push(MoreAction::CopyPath);
        actions
    }

    fn action_label(&self, action: MoreAction) -> String {
        match action {
            MoreAction::ToggleDisplay => self.toggle_label().into(),
            MoreAction::Changes => "Changes".into(),
            MoreAction::CopyContent => "Copy content".into(),
            MoreAction::Width(width) => width.label().into(),
            MoreAction::AutoSave(mode) => mode.label().to_string(),
            MoreAction::OpenExternally if local::daemon_is_local() => "Open in default app".into(),
            MoreAction::OpenExternally => self.open_label().into(),
            MoreAction::OpenInBrowser if capabilities().local_files => "Open in browser".into(),
            MoreAction::OpenInBrowser => "Preview".into(),
            MoreAction::Reveal => "Show in file manager".into(),
            MoreAction::CopyPath => "Copy path".into(),
        }
    }

    pub(super) fn run_more(
        &mut self,
        action: MoreAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MoreAction::ToggleDisplay => self.toggle_display_mode(window, cx),
            MoreAction::Changes => cx.emit(FileEvent::ChangesRequested),
            MoreAction::CopyContent => {
                if let Preview::Markdown(view) = &self.preview {
                    view.update(cx, |v, cx| v.copy_content(cx));
                }
            }
            MoreAction::Width(width) => {
                if let Preview::Markdown(view) = &self.preview {
                    view.update(cx, |v, cx| v.set_reading_width(width, cx));
                }
                self.refresh_more_items(cx);
            }
            MoreAction::AutoSave(mode) => {
                self.auto_save = mode;
                mode.store(cx);
                self.refresh_more_items(cx);
                self.sync_dirty(window, cx);
            }
            MoreAction::OpenInBrowser if !capabilities().local_files => self.preview_html(cx),
            MoreAction::OpenExternally | MoreAction::OpenInBrowser => self.open_externally(cx),
            MoreAction::Reveal => {
                local::show_in_file_manager(std::path::Path::new(&self.absolute_path()), cx)
            }
            MoreAction::CopyPath => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.absolute_path()))
            }
        }
    }

    /// The labels the editor pane's More menu shows for [`Self::more_actions`].
    fn action_icon(&self, action: MoreAction) -> Option<IconName> {
        Some(match action {
            MoreAction::ToggleDisplay if self.rendered() => IconName::Code2,
            MoreAction::ToggleDisplay => IconName::BookOpenText,
            MoreAction::Changes => IconName::Diff,
            MoreAction::AutoSave(_) | MoreAction::Width(_) => return None,
            MoreAction::CopyContent => IconName::Copy,
            MoreAction::OpenExternally | MoreAction::OpenInBrowser => IconName::ExternalLink,
            MoreAction::Reveal => IconName::FolderOpen,
            MoreAction::CopyPath => IconName::Copy,
        })
    }

    fn more_item(&self, action: MoreAction) -> MoreItem {
        let item = MoreItem::action(self.action_label(action));
        match self.action_icon(action) {
            Some(icon) => item.icon(icon),
            None => item,
        }
    }

    /// The editor pane's More menu groups, in the same flat order as
    /// [`Self::more_actions`] (a `MoreItem` index names its action).
    pub(super) fn more_groups(&self, cx: &gpui::App) -> Vec<MoreGroup> {
        let mut view = Vec::new();
        let mut width = Vec::new();
        let mut auto_save = Vec::new();
        let mut file = Vec::new();
        for action in self.more_actions(cx) {
            match action {
                MoreAction::AutoSave(mode) => auto_save.push(MoreItem::radio(
                    self.action_label(action),
                    mode == self.auto_save,
                )),
                MoreAction::Width(option) => width.push(MoreItem::radio(
                    self.action_label(action),
                    self.preview_width(cx) == Some(option),
                )),
                MoreAction::ToggleDisplay | MoreAction::Changes | MoreAction::CopyContent => {
                    view.push(self.more_item(action))
                }
                _ => file.push(self.more_item(action)),
            }
        }
        let mut groups = Vec::new();
        if !view.is_empty() {
            groups.push(MoreGroup::new(view));
        }
        if !width.is_empty() {
            groups.push(MoreGroup::new(width).header("Reading width"));
        }
        if !auto_save.is_empty() {
            groups.push(MoreGroup::new(auto_save).header("Auto save"));
        }
        if !file.is_empty() {
            groups.push(MoreGroup::new(file).header("File"));
        }
        groups
    }

    /// The rendered Markdown's reading width.
    fn preview_width(&self, cx: &gpui::App) -> Option<ReadingWidth> {
        match &self.preview {
            Preview::Markdown(view) => Some(view.read(cx).reading_width()),
            _ => None,
        }
    }

    /// The menu of an image or media view's More button.
    fn actions_menu(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let mut entries: Vec<MenuEntry> = Vec::new();
        let ffmpeg = {
            let audio = match &self.preview {
                Preview::Audio(v) => Some(v.clone()),
                _ => None,
            };
            let video = match &self.preview {
                Preview::Video(v) => Some(v.clone()),
                _ => None,
            };
            (audio, video)
        };
        if let (Some(view), _) = &ffmpeg {
            let view = view.clone();
            entries.push(
                MenuEntry::item("Set ffmpeg location", move |_, cx| {
                    view.update(cx, |v, cx| v.show_ffmpeg_location(cx))
                })
                .icon(IconName::SlidersHorizontal),
            );
        }
        if let (_, Some(view)) = &ffmpeg {
            let view = view.clone();
            entries.push(
                MenuEntry::item("Set ffmpeg location", move |_, cx| {
                    view.update(cx, |v, cx| v.show_ffmpeg_location(cx))
                })
                .icon(IconName::SlidersHorizontal),
            );
        }
        let mut view_entries = Vec::new();
        let mut file_entries = Vec::new();
        for action in self.more_actions(cx) {
            if matches!(action, MoreAction::AutoSave(_)) {
                continue;
            }
            let this = this.clone();
            let mut entry = MenuEntry::item(self.action_label(action), move |window, cx| {
                this.update(cx, |p, cx| p.run_more(action, window, cx))
            });
            if let Some(icon) = self.action_icon(action) {
                entry = entry.icon(icon);
            }
            if matches!(action, MoreAction::ToggleDisplay | MoreAction::Changes) {
                view_entries.push(entry);
            } else {
                file_entries.push(entry);
            }
        }
        if !view_entries.is_empty() {
            if !entries.is_empty() {
                entries.push(MenuEntry::Separator);
            }
            entries.extend(view_entries);
        }
        if !file_entries.is_empty() {
            entries.push(MenuEntry::Header("File".into()));
            entries.extend(file_entries);
        }
        let (out, dismiss) = (this.clone(), this);
        deferred(
            anchored().position(at).snap_to_window().child(
                div()
                    .on_mouse_down_out(move |_, _, cx| {
                        out.update(cx, |p, cx| {
                            p.menu = None;
                            cx.notify()
                        })
                    })
                    .child(
                        ContextMenu::new("file-menu", entries).on_dismiss(move |_, cx| {
                            dismiss.update(cx, |p, cx| {
                                p.menu = None;
                                cx.notify()
                            })
                        }),
                    ),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    // ---------- rendering ----------

    /// The media states (downloading, asking, failed) or the view.
    pub(super) fn render_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let size = self.doc.as_ref().map_or(0., |d| d.response.size);
        let name = self.file_name().to_string();
        match &self.media {
            Media::Failed { title, detail } => {
                let (title, detail) = (title.clone(), detail.clone());
                return self.message(title, detail, IconName::File, false, cx);
            }
            Media::Downloading { done, total } => {
                let total = total.filter(|t| *t > 0);
                let detail = match total {
                    Some(total) => format!(
                        "{name} · {} of {}",
                        size_label(*done as f64),
                        size_label(total as f64)
                    ),
                    None => format!("{name} · {}", size_label(*done as f64)),
                };
                return EmptyState::new("Downloading…", detail)
                    .icon(IconName::Download)
                    .into_any_element();
            }
            Media::Confirm(bytes) => {
                let this = cx.entity();
                return EmptyState::new(
                    "Large PDF",
                    format!(
                        "{name} · {} will be downloaded to show it.",
                        size_label(*bytes as f64)
                    ),
                )
                .icon(IconName::File)
                .action(
                    Button::new("pdf-download", "Download and open")
                        .style(ButtonStyle::Outlined)
                        .on_click(move |_, window, cx| {
                            this.update(cx, |p, cx| p.confirm_pdf(window, cx))
                        }),
                )
                .into_any_element();
            }
            Media::Idle => {}
        }
        let _ = size;
        match &self.preview {
            Preview::Image(v) => v.clone().into_any_element(),
            Preview::Pdf(v) => v.clone().into_any_element(),
            Preview::Audio(v) => v.clone().into_any_element(),
            Preview::Video(v) => v.clone().into_any_element(),
            _ => EmptyState::new("Loading…", name).into_any_element(),
        }
    }

    /// The rendered text view with the pane's notices and menu over it.
    /// A right-click opens the menu that switches to the source.
    pub(super) fn render_rendered(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view: AnyElement = match &self.preview {
            Preview::Markdown(v) => v.clone().into_any_element(),
            Preview::Mermaid(v) => v.clone().into_any_element(),
            Preview::Svg(v) => v.clone().into_any_element(),
            _ => div().into_any_element(),
        };
        let notices = self.editor_pane.update(cx, |p, cx| p.notices_layer(cx));
        let menu = self.editor_pane.update(cx, |p, cx| p.more_menu(window, cx));
        div()
            .relative()
            .size_full()
            .on_menu_gesture(cx.listener(|this, at: &Point<Pixels>, _, cx| {
                this.menu = Some(PaneMenu {
                    at: *at,
                    kind: PaneMenuKind::Rendered,
                });
                cx.notify();
            }))
            .child(view)
            .child(notices)
            .children(menu)
            .into_any_element()
    }

    /// Read from here and Read selection.
    fn read_aloud_entries(&self, at: Point<Pixels>, cx: &gpui::App) -> Vec<MenuEntry> {
        let Preview::Markdown(view) = &self.preview else {
            return Vec::new();
        };
        if !view.read(cx).can_read_aloud() {
            return Vec::new();
        }
        let from = view.clone();
        let mut entries = vec![
            MenuEntry::item("Read from here", move |_, cx| {
                from.update(cx, |view, cx| view.read_from_position(at, cx))
            })
            .icon(IconName::Volume2),
        ];
        if view.read(cx).has_selection() {
            let view = view.clone();
            entries.push(
                MenuEntry::item("Read selection", move |_, cx| {
                    view.update(cx, |view, cx| view.read_selection(cx))
                })
                .icon(IconName::Volume2),
            );
        }
        entries
    }

    /// The rendered view's right-click menu: switch back to the source.
    fn rendered_menu(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let toggle = this.clone();
        let mut entries = vec![
            MenuEntry::item(self.toggle_label(), move |window, cx| {
                toggle.update(cx, |p, cx| p.toggle_display_mode(window, cx))
            })
            .icon(IconName::Code2),
        ];
        // A Markdown page has no floating toolbar, so its menu carries
        // everything the toolbar's Save and More did.
        if matches!(self.preview, Preview::Markdown(_)) {
            if self.is_dirty(cx) {
                let pane = this.clone();
                entries.push(
                    MenuEntry::item("Save", move |window, cx| {
                        pane.update(cx, |p, cx| p.save(false, window, cx))
                    })
                    .icon(IconName::Save),
                );
            }
            entries.extend(self.read_aloud_entries(at, cx));
            if let Preview::Markdown(view) = &self.preview
                && view.read(cx).has_selection()
            {
                let view = view.clone();
                entries.push(
                    MenuEntry::item("Copy selection", move |_, cx| {
                        view.update(cx, |view, cx| view.copy_selection(cx))
                    })
                    .icon(IconName::Copy),
                );
            }
            // The page's own actions are one section with the entries above.
            let mut group = 1;
            for action in self.more_actions(cx) {
                let (next, header) = match action {
                    MoreAction::ToggleDisplay => continue,
                    MoreAction::Changes | MoreAction::CopyContent => (1, None),
                    MoreAction::Width(_) => (2, Some("Reading width")),
                    _ => (3, Some("File")),
                };
                if next != group {
                    group = next;
                    entries.push(MenuEntry::Separator);
                    entries.extend(header.map(|h| MenuEntry::Header(h.into())));
                }
                let pane = this.clone();
                let item = MenuEntry::item(self.action_label(action), move |window, cx| {
                    pane.update(cx, |p, cx| p.run_more(action, window, cx))
                });
                entries.push(match action {
                    MoreAction::Width(w) => item.radio(self.preview_width(cx) == Some(w)),
                    _ => match self.action_icon(action) {
                        Some(icon) => item.icon(icon),
                        None => item,
                    },
                });
            }
        }
        let (out, dismiss) = (this.clone(), this);
        deferred(
            anchored().position(at).snap_to_window().child(
                div()
                    .on_mouse_down_out(move |_, _, cx| {
                        out.update(cx, |p, cx| {
                            p.menu = None;
                            cx.notify()
                        })
                    })
                    .child(ContextMenu::new("file-rendered-menu", entries).on_dismiss(
                        move |_, cx| {
                            dismiss.update(cx, |p, cx| {
                                p.menu = None;
                                cx.notify()
                            })
                        },
                    )),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    /// The menu overlay of a preview's More button or rendered context menu.
    pub(super) fn render_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu?;
        Some(match menu.kind {
            PaneMenuKind::Actions => self.actions_menu(menu.at, cx),
            PaneMenuKind::Rendered => self.rendered_menu(menu.at, cx),
        })
    }
}
