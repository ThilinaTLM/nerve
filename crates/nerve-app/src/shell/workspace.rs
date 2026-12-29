//! The window: title bar, two docks of panels around the centre tabs,
//! status bar (docs/ui/design-system.md §1).

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, CursorStyle, DragMoveEvent, Entity,
    FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, anchored, deferred, div, point,
    px, relative, rems,
};
use nerve_ui::components::{
    Confirm, ConfirmDialog, ContextMenu, MenuEntry, Picker, Tab as TabShell,
};
use nerve_ui::phone::is_phone;
use nerve_ui::prelude::*;
use nerve_ui::style::{
    DEFAULT_REM_SIZE, FONT_SANS, MAX_REM_SIZE, MIN_REM_SIZE, STATUS_BAR_HEIGHT, TAB_BAR_HEIGHT,
    TITLE_BAR_HEIGHT,
};
use nerve_ui::window_frame::{CornersExt, FrameGeometry, window_frame};

use crate::actions::hint;
use crate::actions::*;
use crate::activity::Indicator;
use crate::app_window;
use crate::capabilities::capabilities;
use crate::command_output::{self, CommandOutputPane};
use crate::files::guard::{GuardChoice, GuardDialog};
use crate::files::kind::{self, DisplayMode};
use crate::files::pane::FilePane;
use crate::git_diff::GitDiffPane;
use crate::hub::{Hub, HubEvent};
use crate::launch_output::{LaunchOutputPane, status::status_glyph};
use crate::logs::LogsPane;
use crate::mermaid::{MermaidCanvas, OpenInTab};
use crate::model::assign;
use crate::panels::{
    ConversationsPanel, FilesPanel, GitPanel, IssuesPanel, LaunchesPanel, NotesPanel,
    PullRequestsPanel, SearchPanel,
};
use crate::project_index::ConversationsChanged;
use crate::read_aloud::{self, Source};
use crate::settings::view::{SettingsView, SettingsViewEvent};
use crate::settings_target::SettingsTarget;
use crate::shell::backend_status::{Placement, backend_status};
use crate::shell::dock::{DockSide, EXTENSION_PANEL, Layout};
use crate::shell::panel::{Panel, PanelHandle};
use crate::shell::quit_guard::{QuitDialog, Stakes};
use crate::shell::status_bar::StatusBar;
use crate::tabs::{DraftTab, RequestPreviewTab, SettingsTab, Tab, TabKey, ToolCallTab};
use crate::views::attention::ReviewMarker;
use crate::views::composer::Composer;
use crate::views::history::HistoryPane;
use crate::views::issue::IssuePane;
use crate::views::launchpad::Launchpad;
use crate::views::notifications::Notifications;
use crate::views::pull_request::PullRequestPane;
use crate::views::request_preview::RequestPreviewPane;
use crate::views::review::ReviewDialog;
use crate::views::tool_call::{ToolCallOpener, ToolCallPane, ToolCallSource};
use crate::views::transcript::TranscriptView;

mod alerts;
mod keys;
mod links;
mod open_requests;
pub mod phone;
mod tab_menu;

/// A panel being dragged by its rail tab.
#[derive(Clone)]
struct DraggedPanel {
    id: SharedString,
    icon: IconName,
    title: SharedString,
}

/// A centre tab being dragged.
#[derive(Clone)]
struct DraggedTab {
    key: TabKey,
    title: SharedString,
}

/// A dock's resize handle being dragged.
#[derive(Clone, Copy)]
struct DraggedHandle(DockSide);

/// What follows the pointer while dragging.
struct DragPreview {
    icon: Option<IconName>,
    title: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        h_flex()
            .gap_1p5()
            .px_2()
            .h(ControlSize::Medium.height())
            .elevation(Elevation::Elevated, cx)
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .font_family(FONT_SANS)
            .when_some(self.icon, |el, icon| {
                el.child(Icon::new(icon).size(IconSize::Small))
            })
            .child(self.title.clone())
    }
}

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        div()
    }
}

#[derive(Clone)]
pub(super) enum MenuKind {
    PanelTab(SharedString),
    HiddenPanels(DockSide),
    /// A project tab in the title bar.
    Project(String),
    /// A centre tab in the strip.
    CentreTab(TabKey),
    /// The phone layout's.
    Phone(phone::PhoneMenu),
}

pub struct Workspace {
    pub(super) hub: Entity<Hub>,
    layout: Layout,
    panels: Vec<Box<dyn PanelHandle>>,
    /// The Files panel, also in `panels`: reached directly for Reveal in Files.
    files_panel: Entity<FilesPanel>,
    /// The Conversations panel, also in `panels`: for its search shortcut.
    conversations_panel: Entity<ConversationsPanel>,
    /// The Search panel, also in `panels`: for its shortcut.
    search_panel: Entity<SearchPanel>,
    /// The panels last reported as shown (see `Panel::on_visibility`).
    shown_panels: Vec<SharedString>,
    thread_views: HashMap<String, Entity<TranscriptView>>,
    /// The output of the open launch tabs, by launch entry.
    launch_panes: HashMap<String, Entity<LaunchOutputPane>>,
    /// The output of the open background command tabs, by command id.
    command_panes: HashMap<String, Entity<CommandOutputPane>>,
    /// The open git diff tabs, by tab id.
    diff_panes: HashMap<String, Entity<GitDiffPane>>,
    /// The open file tabs of every project, by tab id: a pane holds unsaved
    /// text, so it outlives a switch to another project.
    file_panes: HashMap<String, Entity<FilePane>>,
    /// The open pull request tabs, by tab id.
    pr_panes: HashMap<String, Entity<PullRequestPane>>,
    /// The open issue tabs, by tab id.
    issue_panes: HashMap<String, Entity<IssuePane>>,
    /// The open next-request preview tabs, by tab id.
    preview_panes: HashMap<String, Entity<RequestPreviewPane>>,
    /// The open tool call tabs, by tool call id.
    tool_panes: HashMap<String, Entity<ToolCallPane>>,
    /// The open History tabs, by conversation id.
    history_panes: HashMap<String, Entity<HistoryPane>>,
    /// The logs tab's view, while the tab is open.
    logs_pane: Option<Entity<LogsPane>>,
    /// The History tab last given the focus.
    history_focused: Option<String>,
    /// Comparison tabs and file Changes (`links`).
    links: links::Links,
    /// The open Settings tabs of every project, by tab id: a view keeps its
    /// drafts and pending saves while another project is shown.
    settings_views: HashMap<String, Entity<SettingsView>>,
    /// The Settings tab last given the focus.
    settings_focused: Option<String>,
    /// The open dialog of a quit (unsaved files or running work); alive
    /// while it is open.
    quit_dialog: Option<gpui::AnyWeakEntity>,
    /// The rename popover of a conversation tab, when open.
    tab_rename: Option<tab_menu::TabRename>,
    /// Scroll of the tab strip, and the tab last scrolled into view.
    tab_scroll: ScrollHandle,
    smooth_scroll: nerve_ui::smooth_scroll::SmoothScroll,
    revealed_tab: std::cell::RefCell<Option<TabKey>>,
    pub(super) composer: Entity<Composer>,
    /// The empty states: the launchpad, and a draft's hero.
    launchpad: Entity<Launchpad>,
    menu: Option<(MenuKind, Point<Pixels>)>,
    /// A panel is being dragged: hidden docks open as drop targets.
    dragging_panel: bool,
    /// The window is too narrow for docks beside the centre (the web's
    /// compact tier): docks open one at a time as drawers over it.
    compact: bool,
    /// The dock open as a drawer while compact; not persisted.
    drawer: Option<DockSide>,
    focus_handle: FocusHandle,
    pub(super) projects_picker: Entity<Picker>,
    pub(super) projects_open: bool,
    /// The projects picker's search text (for the "Open <path>" row).
    pub(super) project_query: String,
    pub(super) notifications: Entity<Notifications>,
    /// The one review dialog, opened by `HubEvent::OpenReview`.
    review: Entity<ReviewDialog>,
    review_marker: Entity<ReviewMarker>,
    status_bar: Entity<StatusBar>,
    title_bar: Entity<Region<Self>>,
    tab_strip: Entity<Region<Self>>,
    /// What read aloud reads, for the tab's mark.
    reading_source: Option<Source>,
    /// Folders asked for before the projects arrived.
    open_requests: Vec<PathBuf>,
    phone: phone::Phone,
}

/// Places the panels there are now.
fn reconcile(layout: &mut Layout, panels: &[Box<dyn PanelHandle>]) {
    let ids: Vec<_> = panels.iter().map(|p| (p.id(), p.default_side())).collect();
    let registered: Vec<_> = ids.iter().map(|(id, side)| (id.as_ref(), *side)).collect();
    layout.reconcile(&registered);
}

impl Workspace {
    pub fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let files_panel = cx.new(|cx| FilesPanel::new(hub.clone(), window, cx));
        let conversations_panel = cx.new(|cx| ConversationsPanel::new(hub.clone(), cx));
        let search_panel = cx.new(|cx| SearchPanel::new(hub.clone(), cx));
        let panels: Vec<Box<dyn PanelHandle>> = vec![
            Box::new(conversations_panel.clone()),
            Box::new(files_panel.clone()),
            Box::new(search_panel.clone()),
            Box::new(cx.new(|cx| LaunchesPanel::new(hub.clone(), cx))),
            Box::new(cx.new(|cx| GitPanel::new(hub.clone(), cx))),
            Box::new(cx.new(|cx| PullRequestsPanel::new(hub.clone(), cx))),
            Box::new(cx.new(|cx| IssuesPanel::new(hub.clone(), cx))),
            Box::new(cx.new(|cx| NotesPanel::new(hub.clone(), window, cx))),
        ];
        let mut layout = Layout::load(cx);
        reconcile(&mut layout, &panels);
        if let Some(rem) = layout.rem_size {
            window.set_rem_size(px(rem));
        }
        let composer = cx.new(|cx| Composer::new(hub.clone(), window, cx));
        cx.set_global(OpenInTab({
            let hub = hub.downgrade();
            Rc::new(move |source, _, cx| {
                hub.update(cx, |s, cx| s.open_diagram(&source, cx)).ok();
            })
        }));
        if capabilities().read_aloud {
            crate::read_aloud::init(&hub, cx);
        }
        crate::views::transcript::install_message_host(hub.clone(), composer.downgrade(), cx);
        crate::views::transcript::install_menu_host(hub.clone(), composer.downgrade(), cx);
        crate::views::composer::install_composer_host(composer.downgrade(), cx);
        crate::views::transcript::install_subagent_host(&hub, cx);
        crate::files::open::install_opener(&hub, cx);
        let this = cx.weak_entity();
        cx.set_global(ToolCallOpener(Rc::new(move |source, window, cx| {
            this.update(cx, |this, cx| this.open_tool_call(source, window, cx))
                .ok();
        })));
        cx.subscribe_in(
            &hub,
            window,
            |this, _, event: &HubEvent, window, cx| match event {
                HubEvent::FileOpened { key, line } => this.file_opened(key, *line, window, cx),
                HubEvent::FolderOpened(id) => this.phone_folder_opened(id, window, cx),
                HubEvent::CloseGuard(keys) => {
                    this.ask_close(keys.clone(), Closing::Tabs, window, cx)
                }
                HubEvent::OpenReview { targets, start } => {
                    let (targets, start) = (targets.clone(), *start);
                    this.review
                        .update(cx, |review, cx| review.open(targets, start, window, cx))
                }
                _ => {}
            },
        )
        .detach();
        {
            let this = cx.weak_entity();
            cx.set_global(QuitHook(this.clone()));
            window.on_window_should_close(cx, move |window, cx| {
                // Nothing stops, so there is nothing to ask. Unsaved notes
                // and files are saved as when the window loses the focus.
                if app_window::stays_running() {
                    app_window::hide();
                    return false;
                }
                this.update(cx, |w, cx| w.allow_close(window, cx))
                    .unwrap_or(true)
            });
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.window_blurred(window, cx);
                } else {
                    // Files change without an event (an editor, a pull).
                    let attention = this.hub.read(cx).attention.clone();
                    attention.update(cx, |attention, cx| attention.refresh_soon(cx));
                }
            })
            .detach();
        }
        cx.observe(&hub.read(cx).connection.clone(), |_, _, cx| cx.notify())
            .detach();
        cx.observe_in(&hub.read(cx).open.clone(), window, |this, _, window, cx| {
            this.sync_thread_views(window, cx);
            this.phone_tabs_changed(cx);
            cx.notify();
        })
        .detach();
        let index = hub.read(cx).index.clone();
        cx.observe(&index, |this, _, cx| {
            // The pull request and issue panes belong to the selected project.
            this.sync_pr_panes(cx);
            this.sync_issue_panes(cx);
            this.projects_changed(cx);
        })
        .detach();
        cx.subscribe(&index, |this, _, _: &ConversationsChanged, cx| {
            this.projects_changed(cx)
        })
        .detach();
        let launchpad = {
            let (hub, composer) = (hub.clone(), composer.clone());
            let launchpad_hub = hub.clone();
            let on_start: crate::views::launchpad::StartHandler = Rc::new(move |window, cx| {
                hub.update(cx, |s, cx| s.new_draft(None, cx));
                window.focus(&composer.focus_handle(cx), cx);
            });
            cx.new(|cx| Launchpad::new(launchpad_hub, on_start, cx))
        };
        let projects_picker = Self::new_projects_picker(window, cx);
        let notifications = cx.new(|cx| Notifications::new(hub.clone(), cx));
        let review = cx.new(|cx| ReviewDialog::new(hub.clone(), cx));
        let review_marker = cx.new(|cx| ReviewMarker::new(hub.clone(), cx));
        let status_bar = {
            let (hub, workspace) = (hub.clone(), cx.weak_entity());
            cx.new(|cx| StatusBar::new(hub, workspace, cx))
        };
        let focus_handle = cx.focus_handle();
        // On a phone the focus would open the keyboard.
        if !is_phone(window) {
            window.focus(&composer.focus_handle(cx), cx);
        }
        // The status bar shows the docks and the active composer's model.
        let mut docks = None;
        cx.observe_self(move |this, cx| {
            let open = Some(DockSide::ALL.map(|side| this.dock_open(side)));
            if assign(&mut docks, open) {
                this.status_bar.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
        cx.observe(&composer.read(cx).state().clone(), |this, _, cx| {
            this.status_bar.update(cx, |_, cx| cx.notify())
        })
        .detach();
        let mut this = Self {
            hub,
            layout,
            panels,
            files_panel,
            conversations_panel,
            search_panel,
            shown_panels: Vec::new(),
            thread_views: HashMap::new(),
            launch_panes: HashMap::new(),
            command_panes: HashMap::new(),
            diff_panes: HashMap::new(),
            file_panes: HashMap::new(),
            pr_panes: HashMap::new(),
            issue_panes: HashMap::new(),
            preview_panes: HashMap::new(),
            tool_panes: HashMap::new(),
            history_panes: HashMap::new(),
            logs_pane: None,
            history_focused: None,
            links: links::Links::default(),
            settings_views: HashMap::new(),
            settings_focused: None,
            quit_dialog: None,
            tab_rename: None,
            tab_scroll: ScrollHandle::new(),
            smooth_scroll: Default::default(),
            revealed_tab: Default::default(),
            composer,
            launchpad,
            menu: None,
            dragging_panel: false,
            compact: false,
            drawer: None,
            focus_handle,
            projects_picker,
            projects_open: false,
            project_query: String::new(),
            notifications,
            review,
            review_marker,
            status_bar,
            title_bar: Region::new("TitleBar", Self::title_bar, cx),
            tab_strip: Region::new("TabStrip", Self::tab_bar, cx),
            reading_source: None,
            open_requests: Vec::new(),
            phone: phone::Phone::default(),
        };
        this.watch_extension_panels(cx);
        this.watch_links(cx);
        this.watch_user(window, cx);
        this.watch_reading(cx);
        this.watch_open_requests(window, cx);
        this
    }

    /// Shows the panels that the extensions of the selected project bring.
    fn watch_extension_panels(&mut self, cx: &mut Context<Self>) {
        let model = self.hub.read(cx).extension_panels.clone();
        let models = self.composer.read(cx).state().clone();
        model.update(cx, |model, _| model.set_models(models));
        cx.observe(&model, |this, _, cx| this.sync_extension_panels(cx))
            .detach();
        self.sync_extension_panels(cx);
    }

    fn sync_extension_panels(&mut self, cx: &mut Context<Self>) {
        let model = self.hub.read(cx).extension_panels.clone();
        let handles = model.read(cx).handles();
        self.panels.retain(|p| !p.id().starts_with(EXTENSION_PANEL));
        for handle in handles {
            self.panels.push(Box::new(handle));
        }
        reconcile(&mut self.layout, &self.panels);
        self.layout.save(cx);
        // The next draw tells the new ones that they are shown.
        self.shown_panels
            .retain(|id| !id.starts_with(EXTENSION_PANEL));
        cx.notify();
    }

    /// Repaints the tab strip when read aloud starts or ends.
    fn watch_reading(&mut self, cx: &mut Context<Self>) {
        let Some(player) = read_aloud::player(cx) else {
            return;
        };
        cx.observe(&player, |this, player, cx| {
            let source = player.read(cx).source().cloned();
            if this.reading_source != source {
                this.reading_source = source;
                this.tab_strip.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }

    /// The projects or their conversations changed: the title bar, the
    /// projects picker and the tabs' titles show them.
    fn projects_changed(&mut self, cx: &mut Context<Self>) {
        if self.projects_open {
            self.refresh_project_sections(cx);
        }
        self.phone_projects_changed(cx);
        cx.notify();
    }

    /// One `TranscriptView` per open tab, created lazily and dropped on close.
    fn sync_thread_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        nerve_ui::perf_count!("workspace.sync_thread_views");
        let conversations = self.hub.read(cx).conversations.clone();
        let open: Vec<String> = conversations
            .iter()
            .map(|c| c.read(cx).id.clone())
            .collect();
        self.thread_views.retain(|id, _| open.contains(id));
        for conversation in conversations {
            let id = conversation.read(cx).id.clone();
            self.thread_views
                .entry(id)
                .or_insert_with(|| cx.new(|cx| TranscriptView::new(conversation, cx)));
        }
        self.sync_launch_panes(cx);
        self.sync_command_panes(cx);
        self.sync_diff_panes(cx);
        self.sync_file_panes(window, cx);
        self.sync_compare_panes(cx);
        self.sync_pr_panes(cx);
        self.sync_issue_panes(cx);
        self.sync_preview_panes(window, cx);
        self.drop_closed_tool_panes(cx);
        self.sync_history_panes(window, cx);
        self.sync_logs_pane(cx);
        self.sync_settings_views(window, cx);
        // The composer shows the active transcript's "Jump to latest".
        let latest = self
            .hub
            .read(cx)
            .viewed_conversation(cx)
            .and_then(|id| self.thread_views.get(id))
            .map(|view| view.read(cx).latest());
        self.composer
            .update(cx, |composer, cx| composer.set_latest(latest, cx));
    }

    /// One view per Settings tab, created when first shown and dropped with
    /// its tab. A tab gets the focus when it is shown, so Escape reaches it.
    fn sync_settings_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (open, active) = {
            let tabs = hub.read(cx).tabs(cx);
            let open: Vec<String> = tabs.all_settings().map(SettingsTab::id).collect();
            let active = match tabs.active() {
                Some(TabKey::Settings(id)) => Some(id.clone()),
                _ => None,
            };
            (open, active)
        };
        self.settings_views.retain(|id, _| open.contains(id));
        if let Some(id) = &active
            && !self.settings_views.contains_key(id)
        {
            let view = cx.new(|cx| SettingsView::new(hub, id.clone(), window, cx));
            cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
                SettingsViewEvent::SetRemSize(size) => this.set_rem_size(*size, window, cx),
            })
            .detach();
            self.settings_views.insert(id.clone(), view);
        }
        if active != self.settings_focused {
            if let Some(view) = active.as_ref().and_then(|id| self.settings_views.get(id)) {
                window.focus(&view.focus_handle(cx), cx);
            }
            self.settings_focused = active;
        }
    }

    fn active_settings(&self, cx: &App) -> Option<Entity<SettingsView>> {
        match self.hub.read(cx).tabs(cx).active()? {
            TabKey::Settings(id) => self.settings_views.get(id).cloned(),
            _ => None,
        }
    }

    /// One output pane per open launch tab; only the active tab's keeps its
    /// output live.
    fn sync_launch_panes(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (open, active) = {
            let tabs = hub.read(cx).tabs(cx);
            let open: Vec<String> = tabs
                .items()
                .iter()
                .filter_map(|t| match t {
                    Tab::LaunchOutput(l) => Some(l.id.clone()),
                    _ => None,
                })
                .collect();
            let active = match tabs.active() {
                Some(TabKey::LaunchOutput(id)) => Some(id.clone()),
                _ => None,
            };
            (open, active)
        };
        self.launch_panes.retain(|id, _| open.contains(id));
        for id in open {
            if !self.launch_panes.contains_key(&id) {
                let pane = cx.new(|cx| LaunchOutputPane::new(id.clone(), hub.clone(), cx));
                // The tab's title and status come from the pane.
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.launch_panes.insert(id.clone(), pane);
            }
            let is_active = active.as_deref() == Some(id.as_str());
            self.launch_panes[&id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }

    /// One output pane per open command tab; only the active tab's keeps its
    /// output live.
    fn sync_command_panes(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (open, active) = {
            let tabs = hub.read(cx).tabs(cx);
            let open: Vec<_> = tabs
                .items()
                .iter()
                .filter_map(|t| match t {
                    Tab::Command(c) => Some(c.clone()),
                    _ => None,
                })
                .collect();
            let active = match tabs.active() {
                Some(TabKey::Command(id)) => Some(id.clone()),
                _ => None,
            };
            (open, active)
        };
        let ids: Vec<&str> = open.iter().map(|c| c.id.as_str()).collect();
        self.command_panes
            .retain(|id, _| ids.contains(&id.as_str()));
        for tab in open {
            if !self.command_panes.contains_key(&tab.id) {
                let (conversation_id, command, bash_id) = (
                    tab.conversation_id.clone(),
                    tab.command.clone(),
                    tab.id.clone(),
                );
                let hub = hub.clone();
                let pane =
                    cx.new(|cx| CommandOutputPane::new(conversation_id, bash_id, command, hub, cx));
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.command_panes.insert(tab.id.clone(), pane);
            }
            let is_active = active.as_deref() == Some(tab.id.as_str());
            self.command_panes[&tab.id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }

    /// One pane per open request-preview tab; each shows the tab's snapshot.
    fn sync_preview_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<RequestPreviewTab> = self
            .hub
            .read(cx)
            .tabs(cx)
            .items()
            .iter()
            .filter_map(|tab| match tab {
                Tab::RequestPreview(preview) => Some(preview.clone()),
                _ => None,
            })
            .collect();
        let ids: Vec<String> = open.iter().map(RequestPreviewTab::id).collect();
        self.preview_panes.retain(|id, _| ids.contains(id));
        for tab in open {
            let id = tab.id();
            if !self.preview_panes.contains_key(&id) {
                let hub = self.hub.clone();
                let pane = cx.new(|cx| RequestPreviewPane::new(id.clone(), hub, window, cx));
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.preview_panes.insert(id.clone(), pane);
            }
            let pane = self.preview_panes[&id].clone();
            pane.update(cx, |pane, cx| pane.show(&tab, window, cx));
        }
    }

    /// Shows a tool call in its tab.
    fn open_tool_call(
        &mut self,
        source: ToolCallSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.hub.read(cx).selected_project(cx).map(str::to_string) else {
            return;
        };
        let tab = ToolCallTab {
            id: source.id.clone(),
            title: source.pres.name.clone(),
            detail: source.detail(),
            preview: true,
        };
        let hub = self.hub.clone();
        let pane = self
            .tool_panes
            .entry(source.id.clone())
            .or_insert_with(|| cx.new(|cx| ToolCallPane::new(hub, project, source, cx)));
        window.focus(&pane.focus_handle(cx), cx);
        self.hub.update(cx, |hub, cx| hub.open_tool_call(tab, cx));
    }

    fn drop_closed_tool_panes(&mut self, cx: &App) {
        if self.tool_panes.is_empty() {
            return;
        }
        let tabs = self.hub.read(cx).tabs(cx);
        self.tool_panes
            .retain(|id, _| tabs.position(&TabKey::ToolCall(id.clone())).is_some());
    }

    /// One pane per History tab, created when first shown. A tab gets the
    /// focus when it is shown, so the arrow keys work in it.
    fn sync_history_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let active = hub.active_history(cx).map(str::to_string);
        let conversation = active.as_ref().and_then(|id| hub.conversation(id, cx));
        // A pane of another project's tab stays while its conversation is open.
        self.history_panes
            .retain(|id, _| hub.conversation(id, cx).is_some());
        if let Some(id) = &active
            && !self.history_panes.contains_key(id)
            && let Some(conversation) = conversation
        {
            let (hub, composer) = (self.hub.clone(), self.composer.downgrade());
            let pane = cx.new(|cx| HistoryPane::new(hub, composer, conversation, cx));
            self.history_panes.insert(id.clone(), pane);
        }
        if active != self.history_focused {
            if let Some(pane) = active.as_ref().and_then(|id| self.history_panes.get(id)) {
                window.focus(&pane.focus_handle(cx), cx);
            }
            self.history_focused = active;
        }
    }

    fn sync_logs_pane(&mut self, cx: &mut Context<Self>) {
        let tabs = self.hub.read(cx).tabs(cx);
        let open = tabs.position(&TabKey::Logs).is_some();
        let active = matches!(tabs.active(), Some(TabKey::Logs));
        if !open {
            self.logs_pane = None;
        } else if active && self.logs_pane.is_none() {
            let hub = self.hub.clone();
            self.logs_pane = Some(cx.new(|cx| LogsPane::new(hub, cx)));
        }
    }

    /// One pane per open pull request tab; only the active tab's loads.
    fn sync_pr_panes(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (project, open, active) = {
            let s = hub.read(cx);
            let open: Vec<_> = s
                .tabs(cx)
                .items()
                .iter()
                .filter_map(|t| match t {
                    Tab::PullRequest(pr) => Some(pr.clone()),
                    _ => None,
                })
                .collect();
            (
                s.selected_project(cx).map(str::to_string),
                open,
                s.tabs(cx).active_pull_request(),
            )
        };
        let Some(project) = project else {
            self.pr_panes.clear();
            return;
        };
        let ids: Vec<String> = open.iter().map(|p| p.id()).collect();
        self.pr_panes
            .retain(|id, pane| ids.contains(id) && pane.read(cx).project() == project);
        for pr in open {
            let id = pr.id();
            if !self.pr_panes.contains_key(&id) {
                let (project, hub) = (project.clone(), hub.clone());
                let pane = cx.new(|cx| PullRequestPane::new(pr.clone(), project, hub, cx));
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.pr_panes.insert(id.clone(), pane);
            }
            let is_active = active.as_ref() == Some(&(pr.repo.clone(), pr.number));
            self.pr_panes[&id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }

    /// As [`Self::sync_pr_panes`], for issue tabs.
    fn sync_issue_panes(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (project, open, active) = {
            let hub = hub.read(cx);
            let tabs = hub.tabs(cx);
            let open = tabs.items().iter().filter_map(|tab| match tab {
                Tab::Issue(issue) => Some((issue.id(), issue.clone())),
                _ => None,
            });
            (
                hub.selected_project(cx).unwrap_or_default().to_string(),
                open.collect::<HashMap<_, _>>(),
                tabs.active().cloned(),
            )
        };
        self.issue_panes
            .retain(|id, pane| open.contains_key(id) && pane.read(cx).project() == project);
        for (id, issue) in open {
            let is_active = active == Some(TabKey::Issue(id.clone()));
            if !self.issue_panes.contains_key(&id) {
                let pane = cx.new(|cx| IssuePane::new(issue, project.clone(), hub.clone(), cx));
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.issue_panes.insert(id.clone(), pane);
            }
            self.issue_panes[&id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }

    /// One pane per open file tab. A pane outlives its project's selection
    /// (it may hold unsaved text) and goes with its tab; only the active
    /// tab's loads.
    fn sync_file_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (open, current, active) = {
            let tabs = hub.read(cx).tabs(cx);
            let open: Vec<_> = tabs.all_files().cloned().collect();
            let current: Vec<String> = tabs.files().map(|f| f.id()).collect();
            let active = tabs.active_file().map(|f| f.id());
            (open, current, active)
        };
        let ids: Vec<String> = open.iter().map(|f| f.id()).collect();
        self.file_panes.retain(|id, _| ids.contains(id));
        for file in open {
            let id = file.id();
            if !self.file_panes.contains_key(&id) && current.contains(&id) {
                let hub = hub.clone();
                let pane = cx.new(|cx| FilePane::new(file.clone(), hub, window, cx));
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.file_pane_added(&pane, &file, cx);
                self.file_panes.insert(id.clone(), pane);
            }
        }
        let was_empty = active.is_none();
        for (id, pane) in &self.file_panes {
            let is_active = active.as_deref() == Some(id.as_str());
            pane.update(cx, |pane, cx| pane.set_active(is_active, window, cx));
        }
        if was_empty {
            let readout = hub.read(cx).file_readout.clone();
            if readout.read(cx).is_some() {
                readout.update(cx, |readout, cx| {
                    *readout = None;
                    cx.notify();
                });
            }
        }
    }

    /// A file tab was opened or re-opened: show the line, focus the editor.
    fn file_opened(
        &mut self,
        key: &TabKey,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_file_panes(window, cx);
        let Some(pane) = self.file_panes.get(key.id()).cloned() else {
            return;
        };
        pane.update(cx, |pane, cx| {
            if let Some(line) = line {
                pane.go_to_line(line, window, cx);
            }
            pane.focus(window, cx);
        });
    }

    fn window_blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for pane in self.file_panes.values() {
            pane.update(cx, |pane, cx| pane.window_blurred(window, cx));
        }
        let notes = self.hub.read(cx).notes.clone();
        notes.update(cx, |notes, cx| notes.save_all(cx));
    }

    // ---------- closing with unsaved changes or running work ----------

    /// The window is closing: allowed when no note or file has unsaved changes and
    /// quitting stops no work; otherwise a dialog asks first.
    fn allow_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A repeated request waits for the answer to the open dialog.
        let asking = self.quit_dialog.as_ref().is_some_and(|d| d.is_upgradable());
        if asking && ModalLayer::is_open(cx) {
            return false;
        }
        let notes = self.hub.read(cx).notes.clone();
        if notes.read(cx).unsaved_count() > 0 {
            self.save_notes_then_quit(window, cx);
            return false;
        }
        let keys = self.hub.read(cx).dirty_file_keys(cx);
        if keys.is_empty() {
            return self.confirm_stop(window, cx);
        }
        window.activate_window();
        self.ask_close(keys, Closing::Quit, window, cx);
        false
    }

    /// Saves the scratch notes, asks about those that cannot be saved, and
    /// goes on with quitting.
    fn save_notes_then_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notes = self.hub.read(cx).notes.clone();
        let saved = notes.update(cx, |notes, cx| notes.flush(cx));
        cx.spawn_in(window, async move |this, cx| {
            saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let unsaved = notes.read(cx).unsaved_count();
                if unsaved == 0 {
                    return this.quit_if_allowed(window, cx);
                }
                window.activate_window();
                let this = cx.weak_entity();
                ConfirmDialog::open(
                    Confirm {
                        title: match unsaved {
                            1 => "Quit without saving a scratch note?".into(),
                            n => format!("Quit without saving {n} scratch notes?").into(),
                        },
                        description: Some(
                            "The text could not be saved, or the note changed elsewhere. \
                             Quitting discards what you typed."
                                .into(),
                        ),
                        confirm_label: "Discard and quit".into(),
                        destructive: true,
                    },
                    move |window, cx| {
                        notes.update(cx, |notes, cx| notes.discard_unsaved(cx));
                        // The next question opens once this dialog is closed.
                        let this = this.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = this.update(cx, |this, cx| this.quit_if_allowed(window, cx));
                        });
                    },
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    fn quit_if_allowed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.allow_close(window, cx) {
            cx.defer(|cx| cx.quit());
        }
    }

    /// Whether quitting may go on at once; asks when it would stop work.
    fn confirm_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if Stakes::current(self.hub.read(cx), cx) == Stakes::Nothing {
            return true;
        }
        window.activate_window();
        let dialog = QuitDialog::open(self.hub.clone(), window, cx);
        self.quit_dialog = Some(dialog.into());
        false
    }

    /// Closes `keys` (or quits) once the user has decided about each file
    /// with unsaved changes: pending auto saves are flushed first, then a
    /// dialog offers Save and close, Discard and Cancel.
    fn ask_close(
        &mut self,
        keys: Vec<TabKey>,
        closing: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panes = self.dirty_panes(&keys, cx);
        let flushes: Vec<_> = panes
            .iter()
            .map(|p| p.update(cx, |p, cx| p.save_and_wait_if_auto(window, cx)))
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            for flush in flushes.into_iter().flatten() {
                let _ = flush.await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let remaining: Vec<TabKey> = keys
                    .iter()
                    .filter(|k| this.hub.read(cx).is_file_dirty(k, cx))
                    .cloned()
                    .collect();
                if remaining.is_empty() {
                    this.finish_close(&keys, closing, window, cx);
                } else {
                    this.guard_dialog(keys, remaining, closing, window, cx);
                }
            });
        })
        .detach();
    }

    fn dirty_panes(&self, keys: &[TabKey], cx: &Context<Self>) -> Vec<Entity<FilePane>> {
        keys.iter()
            .filter_map(|k| self.file_panes.get(k.id()))
            .filter(|p| p.read(cx).is_dirty(cx))
            .cloned()
            .collect()
    }

    fn guard_dialog(
        &mut self,
        keys: Vec<TabKey>,
        dirty: Vec<TabKey>,
        closing: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let names: Vec<SharedString> = dirty
            .iter()
            .filter_map(|k| self.file_panes.get(k.id()))
            .map(|p| SharedString::from(p.read(cx).file_name().to_string()))
            .collect();
        let this = cx.weak_entity();
        let dialog = GuardDialog::open(
            names,
            closing == Closing::Quit,
            move |choice, window, cx| {
                let (keys, dirty) = (keys.clone(), dirty.clone());
                let _ = this.update(cx, |this, cx| match choice {
                    GuardChoice::Discard => this.finish_close(&keys, closing, window, cx),
                    GuardChoice::Save => this.save_then_close(keys, dirty, closing, window, cx),
                });
            },
            window,
            cx,
        );
        if closing == Closing::Quit {
            self.quit_dialog = Some(dialog.into());
        }
    }

    /// Save and close: closes only when every save succeeded. A tab whose
    /// save failed stays open, activated, with its notice.
    fn save_then_close(
        &mut self,
        keys: Vec<TabKey>,
        dirty: Vec<TabKey>,
        closing: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saves: Vec<_> = dirty
            .iter()
            .filter_map(|k| self.file_panes.get(k.id()).map(|p| (k.clone(), p.clone())))
            .map(|(k, p)| (k, p.update(cx, |p, cx| p.save_and_wait(window, cx))))
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            let mut failed = None;
            for (key, save) in saves {
                if !save.await.unwrap_or(false) && failed.is_none() {
                    failed = Some(key);
                }
            }
            let _ = this.update_in(cx, |this, window, cx| match failed {
                None => this.finish_close(&keys, closing, window, cx),
                Some(key) => this.hub.update(cx, |s, cx| s.activate_tab(&key, cx)),
            });
        })
        .detach();
    }

    fn finish_close(
        &mut self,
        keys: &[TabKey],
        closing: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match closing {
            Closing::Tabs => self.hub.update(cx, |s, cx| s.close_tabs_now(keys, cx)),
            Closing::Quit => {
                if self.confirm_stop(window, cx) {
                    cx.defer(|cx| cx.quit());
                }
            }
        }
    }

    /// One pane per open git diff tab; only the active tab's loads.
    fn sync_diff_panes(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let (project, open, active) = {
            let s = hub.read(cx);
            let open: Vec<_> = s
                .tabs(cx)
                .items()
                .iter()
                .filter_map(|t| match t {
                    Tab::GitDiff(d) => Some(d.clone()),
                    _ => None,
                })
                .collect();
            (
                s.selected_project(cx).map(str::to_string),
                open,
                s.tabs(cx).active_git_diff().map(|d| d.id()),
            )
        };
        let Some(project) = project else {
            self.diff_panes.clear();
            return;
        };
        let ids: Vec<String> = open.iter().map(|d| d.id()).collect();
        self.diff_panes
            .retain(|id, pane| ids.contains(id) && pane.read(cx).project() == project);
        for diff in open {
            let id = diff.id();
            if !self.diff_panes.contains_key(&id) {
                let (project, hub) = (project.clone(), hub.clone());
                let pane = cx.new(|cx| GitDiffPane::new(diff, project, hub, cx));
                self.diff_panes.insert(id.clone(), pane);
            }
            let is_active = active.as_deref() == Some(id.as_str());
            self.diff_panes[&id].update(cx, |pane, cx| pane.set_active(is_active, cx));
        }
    }

    fn panel(&self, id: &str) -> Option<&dyn PanelHandle> {
        self.panels
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.as_ref())
    }

    /// Tells panels when they become shown or hidden: the active panel of
    /// each open dock is shown.
    fn sync_panel_visibility(&mut self, cx: &mut Context<Self>) {
        let mut shown: Vec<SharedString> = Vec::new();
        if self.phone.on {
            shown.extend(self.phone.panel().map(SharedString::from));
        }
        for side in DockSide::ALL {
            if self.phone.on || !self.dock_open(side) {
                continue;
            }
            let active = self.layout.dock(side).active.clone();
            if let Some(panel) = active.and_then(|id| self.panel(&id)) {
                shown.push(panel.id());
            }
        }
        for panel in &self.panels {
            let was = self.shown_panels.contains(&panel.id());
            let is = shown.contains(&panel.id());
            if was != is {
                panel.set_visible(is, cx);
            }
        }
        self.shown_panels = shown;
    }

    fn update_layout(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Layout)) {
        f(&mut self.layout);
        self.layout.save(cx);
        cx.notify();
    }

    /// Opens the dock of a panel on it; a hidden panel goes back to its
    /// default side.
    fn show_panel<P: Panel>(&mut self, cx: &mut Context<Self>) {
        self.update_layout(cx, |layout| match layout.side_of(P::ID) {
            Some(side) => {
                let dock = layout.dock_mut(side);
                dock.active = Some(P::ID.to_string());
                dock.open = true;
            }
            None => layout.move_panel(P::ID, P::DEFAULT_SIDE, None),
        });
        if self.compact {
            self.drawer = self.layout.side_of(P::ID);
        }
    }

    fn toggle_dock(&mut self, side: DockSide, cx: &mut Context<Self>) {
        if self.compact {
            let has_panels = !self.layout.dock(side).panels.is_empty();
            self.drawer = (self.drawer != Some(side) && has_panels).then_some(side);
            cx.notify();
            return;
        }
        self.update_layout(cx, |l| {
            let dock = l.dock_mut(side);
            dock.open = !dock.visible() && !dock.panels.is_empty();
        });
    }

    pub(super) fn has_bottom_panels(&self) -> bool {
        !self.layout.bottom.panels.is_empty()
    }

    /// A dock is showing: in the row, or as the drawer while compact.
    pub(super) fn dock_open(&self, side: DockSide) -> bool {
        if self.compact {
            self.drawer == Some(side)
        } else {
            self.layout.dock(side).visible()
        }
    }

    fn zoom(&mut self, delta: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        let current = f32::from(window.rem_size());
        let next = match delta {
            Some(d) => (current + d).clamp(MIN_REM_SIZE, MAX_REM_SIZE),
            None => DEFAULT_REM_SIZE,
        };
        self.set_rem_size(next, window, cx);
    }

    /// The UI size, from zooming or the Appearance page.
    fn set_rem_size(&mut self, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        let next = size.clamp(MIN_REM_SIZE, MAX_REM_SIZE);
        window.set_rem_size(px(next));
        // Cached views do not see the size change.
        window.refresh();
        self.update_layout(cx, |l| {
            l.rem_size = (next != DEFAULT_REM_SIZE).then_some(next)
        });
    }

    pub(super) fn open_menu(
        &mut self,
        kind: MenuKind,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some((kind, position));
        // Focus the workspace while the menu is open so Escape reaches it
        // through the `Dismiss` action.
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    // ---------- docks ----------

    /// The dock open as a drawer while compact: over the centre, elevated,
    /// closed by Escape, a click outside or its toggle.
    fn drawer(
        &self,
        dragging_panel: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let side = self.drawer.filter(|_| self.compact && !dragging_panel)?;
        let dock = self.dock(side, false, window, cx);
        Some(
            div()
                .id("dock-drawer")
                .absolute()
                .bottom_0()
                .map(|el| match side {
                    DockSide::Left => el.top_0().left_0().max_w(relative(0.9)),
                    DockSide::Right => el.top_0().right_0().max_w(relative(0.9)),
                    DockSide::Bottom => el.left_0().right_0().max_h(relative(0.9)),
                })
                .flex()
                .elevation(Elevation::Modal, cx)
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    if this.drawer.take().is_some() {
                        cx.notify();
                    }
                }))
                .child(dock)
                .into_any_element(),
        )
    }

    fn dock(
        &self,
        side: DockSide,
        dragging_panel: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let mut state = self.layout.dock(side).clone();
        // A drawer shows its dock whatever the stored open state.
        if self.compact && self.drawer == Some(side) && !state.panels.is_empty() {
            state.open = true;
        }
        let state = &state;
        if !state.visible() && !dragging_panel {
            return div().into_any_element();
        }
        let size = if state.visible() {
            rems(state.size)
        } else if side == DockSide::Bottom {
            // The strip and a line to drop on.
            rems(4.)
        } else {
            rems(3.)
        };
        let active = state.active.clone();
        let tabs: Vec<AnyElement> = state
            .panels
            .iter()
            .enumerate()
            .filter_map(|(ix, id)| self.panel(id).map(|p| (ix, p)))
            .map(|(ix, p)| {
                self.rail_tab(side, ix, p, active.as_deref() == Some(p.id().as_ref()), cx)
            })
            .collect();
        let accent = c.text.accent;
        let drop_bg = c.drop_target;
        let body = match active.as_deref().and_then(|id| self.panel(id)) {
            Some(panel) if state.visible() => div()
                .flex_1()
                .min_h_0()
                .child(cached_fill(panel.view(), window))
                .into_any_element(),
            _ => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_1()
                .child(
                    Label::new("Drop here")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .into_any_element(),
        };
        let has_hidden = !self.layout.hidden.is_empty();
        let line = c.border.default;
        let rail = h_flex()
            .flex_none()
            .h(TAB_BAR_HEIGHT)
            .items_stretch()
            .bg(c.surface.chrome_track)
            .id(SharedString::from(format!("rail-{}", side.label())))
            .role(Role::TabList)
            .aria_label(format!("{} dock", side.label()))
            .children(tabs)
            .child(
                div()
                    .id(SharedString::from(format!("rail-end-{}", side.label())))
                    .flex_1()
                    .border_b_1()
                    .border_color(line)
                    .drag_over::<DraggedPanel>(move |s, _, _, _| {
                        s.border_l_2().border_color(accent)
                    })
                    .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                        cx.stop_propagation();
                        this.update_layout(cx, |l| l.move_panel(&d.id, side, None));
                    })),
            )
            .when(has_hidden && state.visible(), |el| {
                el.child(
                    h_flex().px_0p5().border_b_1().border_color(line).child(
                        IconButton::new(
                            SharedString::from(format!("show-hidden-{}", side.label())),
                            IconName::Plus,
                            "Show hidden panel",
                        )
                        .on_click(cx.listener(
                            move |this, e: &ClickEvent, window, cx| {
                                this.open_menu(
                                    MenuKind::HiddenPanels(side),
                                    e.position(),
                                    window,
                                    cx,
                                )
                            },
                        )),
                    ),
                )
            });

        // Like the web's resizable handle: the hit area is wider than the
        // line, and only the 1px border line takes the ring (primary)
        // colour on hover.
        let ring = accent;
        let handle_group = SharedString::from(format!("dock-handle-group-{}", side.label()));
        let handle = div()
            .id(SharedString::from(format!("dock-handle-{}", side.label())))
            .group(handle_group.clone())
            .absolute()
            // The left dock's handle straddles its border, mostly outside, so
            // it never covers the dock's scrollbar lane on that edge. The
            // right dock's handle sits on its inner edge, away from the
            // transcript's lane.
            .map(|el| match side {
                DockSide::Left => el.top_0().bottom_0().right(px(-4.)).w(px(5.)),
                DockSide::Right => el.top_0().bottom_0().left_0().w(px(5.)),
                DockSide::Bottom => el.left_0().right_0().top_0().h(px(5.)),
            })
            .cursor(if side == DockSide::Bottom {
                CursorStyle::ResizeUpDown
            } else {
                CursorStyle::ResizeLeftRight
            })
            // Both handles start on the dock's border pixel.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .map(|el| match side {
                        DockSide::Bottom => el.right_0().h(px(1.)),
                        _ => el.bottom_0().w(px(1.)),
                    })
                    .group_hover(handle_group, move |s| s.bg(ring)),
            )
            .on_drag(DraggedHandle(side), |_, _, _, cx| cx.new(|_| EmptyView))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() >= 2 {
                    this.update_layout(cx, |l| l.dock_mut(side).size = side.default_size());
                }
            }));

        div()
            .id(SharedString::from(format!("dock-{}", side.label())))
            .relative()
            .flex_none()
            .v_flex()
            .bg(c.surface.chrome)
            .border_color(c.border.default)
            .map(|el| match side {
                DockSide::Left => el.w(size).h_full().border_r_1(),
                DockSide::Right => el.w(size).h_full().border_l_1(),
                DockSide::Bottom => el.h(size).w_full().border_t_1(),
            })
            .drag_over::<DraggedPanel>(move |s, _, _, _| s.bg(drop_bg))
            .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                this.update_layout(cx, |l| l.move_panel(&d.id, side, None));
            }))
            .child(rail)
            .child(body)
            .when(state.visible(), |el| el.child(deferred(handle)))
            .into_any_element()
    }

    fn rail_tab(
        &self,
        side: DockSide,
        index: usize,
        panel: &dyn PanelHandle,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let id = panel.id();
        let title = panel.title(cx);
        let badge = panel.badge(cx);
        let accent = c.text.accent;
        let dragged = DraggedPanel {
            id: id.clone(),
            icon: panel.icon(),
            title: title.clone(),
        };
        div()
            .id(SharedString::from(format!("panel-tab-{id}")))
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(active)
            .tab_index(0)
            .relative()
            .w(TAB_BAR_HEIGHT)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .focus_visible(|s| s.border_1().border_color(c.border.focused))
            .child(Icon::new(panel.icon()).color(if active {
                TextColor::Default
            } else {
                TextColor::Muted
            }))
            // The active tab is the panel's surface filling the track: side
            // hairlines, no top rule and no bottom line.
            .map(|el| {
                if active {
                    el.bg(c.surface.chrome)
                        .border_x_1()
                        .border_color(c.border.default)
                } else {
                    el.border_b_1()
                        .border_color(c.border.default)
                        .hover(|s| s.bg(c.ghost.hover))
                }
            })
            .when(badge, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_1()
                        .right(rems(0.1875))
                        .size(rems(0.375))
                        .rounded_full()
                        .bg(c.warning.fg),
                )
            })
            .on_click(cx.listener({
                let id = id.clone();
                move |this, _, _, cx| {
                    this.update_layout(cx, |l| l.dock_mut(side).active = Some(id.to_string()));
                }
            }))
            .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, window, cx| {
                this.open_menu(MenuKind::PanelTab(id.clone()), *at, window, cx)
            }))
            .on_drag(dragged, {
                let this = cx.entity().downgrade();
                move |d, _, _, cx| {
                    let _ = this.update(cx, |w, cx| {
                        w.dragging_panel = true;
                        cx.notify();
                    });
                    cx.new(|_| DragPreview {
                        icon: Some(d.icon),
                        title: d.title.clone(),
                    })
                }
            })
            .drag_over::<DraggedPanel>(move |s, _, _, _| s.border_l_2().border_color(accent))
            .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                cx.stop_propagation();
                this.update_layout(cx, |l| l.move_panel(&d.id, side, Some(index)));
            }))
            .into_any_element()
    }

    // ---------- centre ----------

    /// The active project's tabs, ready to draw.
    fn centre_tabs(&self, cx: &App) -> Vec<CentreTab> {
        let hub = self.hub.read(cx);
        hub.tabs(cx)
            .items()
            .iter()
            .map(|tab| match tab {
                Tab::Conversation(id) => {
                    let summary = hub.summary(id, cx);
                    CentreTab {
                        key: tab.key(),
                        title: summary
                            .map(|s| s.title.clone())
                            .unwrap_or_else(|| "Conversation".into())
                            .into(),
                        indicator: summary
                            .map(|s| hub.indicator(s, cx))
                            .unwrap_or(Indicator::Idle),
                        tooltip: None,
                        unsaved: false,
                        icon: None,
                        glyph: None,
                        toggle: None,
                        reading: false,
                    }
                }
                Tab::Draft(draft) => CentreTab {
                    key: tab.key(),
                    title: DRAFT_TITLE.into(),
                    indicator: Indicator::Idle,
                    tooltip: Some(draft_tooltip(hub, draft, cx).into()),
                    unsaved: draft.has_text,
                    icon: None,
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::Diagram(diagram) => CentreTab {
                    key: tab.key(),
                    title: diagram.title.clone().into(),
                    indicator: Indicator::Idle,
                    tooltip: None,
                    unsaved: false,
                    icon: Some(IconName::Network),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::GitDiff(diff) => CentreTab {
                    key: tab.key(),
                    title: diff.file_name().to_string().into(),
                    indicator: Indicator::Idle,
                    tooltip: Some(diff.tooltip().into()),
                    unsaved: false,
                    icon: Some(IconName::Diff),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::Compare(compare) => CentreTab {
                    key: tab.key(),
                    title: crate::files::compare::title(compare).into(),
                    indicator: Indicator::Idle,
                    tooltip: Some(compare.path.clone().into()),
                    unsaved: false,
                    icon: Some(IconName::Diff),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::File(file) => {
                    let pane = self.file_panes.get(&file.id());
                    let mode = pane
                        .and_then(|p| p.read(cx).display_mode())
                        .or(file.display)
                        .unwrap_or_else(|| kind::default_display_mode(&file.path, None, file.line));
                    let has_rendered = pane.map_or_else(
                        || kind::has_rendered_view(&file.path),
                        |p| p.read(cx).supports_rendered(),
                    );
                    let toggle = has_rendered.then(|| TabToggle {
                        icon: if mode == DisplayMode::Rendered {
                            IconName::BookOpenText
                        } else {
                            IconName::Code2
                        },
                        label: if mode == DisplayMode::Rendered {
                            "Show code"
                        } else {
                            "Show preview"
                        }
                        .into(),
                    });
                    let dirty = hub.is_file_dirty(&tab.key(), cx);
                    CentreTab {
                        key: tab.key(),
                        title: file.file_name().to_string().into(),
                        indicator: Indicator::Idle,
                        tooltip: Some(
                            if dirty {
                                format!("{} · Unsaved changes", file.path)
                            } else {
                                file.path.clone()
                            }
                            .into(),
                        ),
                        unsaved: dirty,
                        icon: Some(IconName::FileText),
                        reading: self.reading_source.is_some()
                            && pane.and_then(|p| p.read(cx).reading_source())
                                == self.reading_source,
                        glyph: None,
                        toggle,
                    }
                }
                Tab::Settings(_) => CentreTab {
                    key: tab.key(),
                    title: "Settings".into(),
                    indicator: Indicator::Idle,
                    tooltip: None,
                    unsaved: false,
                    icon: Some(IconName::Settings),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::RequestPreview(_) => CentreTab {
                    key: tab.key(),
                    title: "Next request".into(),
                    indicator: Indicator::Idle,
                    tooltip: Some("System prompt and tools for the next request".into()),
                    unsaved: false,
                    icon: Some(IconName::TextAlignStart),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::History(id) => {
                    let of = hub.summary(id, cx).map(|s| s.title.clone());
                    let of = of.unwrap_or_default();
                    CentreTab {
                        key: tab.key(),
                        title: format!("History: {of}").into(),
                        indicator: Indicator::Idle,
                        tooltip: Some(of.into()),
                        unsaved: false,
                        icon: Some(IconName::History),
                        glyph: None,
                        toggle: None,
                        reading: false,
                    }
                }
                Tab::Logs => CentreTab {
                    key: tab.key(),
                    title: "Logs".into(),
                    indicator: Indicator::Idle,
                    tooltip: Some("Application logs".into()),
                    unsaved: false,
                    icon: Some(IconName::TextAlignStart),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::ToolCall(call) => CentreTab {
                    key: tab.key(),
                    title: call.title.clone().into(),
                    indicator: Indicator::Idle,
                    tooltip: (!call.detail.is_empty()).then(|| call.detail.clone().into()),
                    unsaved: false,
                    icon: Some(IconName::Wrench),
                    glyph: None,
                    toggle: None,
                    reading: false,
                },
                Tab::PullRequest(pr) => {
                    let summary = hub.prs.read(cx).pr(&pr.repo, pr.number);
                    CentreTab {
                        key: tab.key(),
                        title: summary
                            .map_or_else(|| format!("#{}", pr.number), |s| s.title.clone())
                            .into(),
                        indicator: Indicator::Idle,
                        tooltip: summary.map(|s| format!("#{} {}", s.number, s.title).into()),
                        unsaved: false,
                        icon: Some(IconName::GitPullRequest),
                        glyph: None,
                        toggle: None,
                        reading: false,
                    }
                }
                Tab::Issue(issue) => {
                    let pane = self.issue_panes.get(&issue.id());
                    let title = pane.and_then(|pane| pane.read(cx).title(cx));
                    let number = SharedString::from(format!("#{}", issue.number));
                    CentreTab {
                        key: tab.key(),
                        tooltip: title.as_ref().map(|t| format!("{number} {t}").into()),
                        title: title.unwrap_or(number),
                        indicator: Indicator::Idle,
                        unsaved: false,
                        icon: Some(IconName::CircleDot),
                        glyph: None,
                        toggle: None,
                        reading: false,
                    }
                }
                Tab::Command(command) => {
                    let facts = self
                        .command_panes
                        .get(&command.id)
                        .map(|p| p.read(cx).tab_facts());
                    let title = facts.as_ref().map_or_else(
                        || command_output::title(&command.command, &command.id).into(),
                        |f| f.title.clone(),
                    );
                    let tooltip = facts.as_ref().map_or_else(
                        || format!("Bash · {}", command.id).into(),
                        |f| f.tooltip.clone(),
                    );
                    let status = facts.as_ref().and_then(|f| f.status);
                    CentreTab {
                        key: tab.key(),
                        title,
                        indicator: Indicator::Idle,
                        tooltip: Some(tooltip),
                        unsaved: false,
                        icon: Some(IconName::Terminal),
                        glyph: status
                            .map(command_output::status::status_glyph)
                            .or_else(|| {
                                Some(
                                    Icon::new(IconName::Terminal)
                                        .size(IconSize::XSmall)
                                        .color(TextColor::Muted)
                                        .into_any_element(),
                                )
                            }),
                        toggle: None,
                        reading: false,
                    }
                }
                Tab::LaunchOutput(launch) => {
                    let facts = self
                        .launch_panes
                        .get(&launch.id)
                        .map(|p| p.read(cx).tab_facts());
                    CentreTab {
                        key: tab.key(),
                        title: facts.as_ref().map_or("Launch".into(), |f| f.title.clone()),
                        indicator: Indicator::Idle,
                        tooltip: facts.as_ref().map(|f| f.tooltip.clone()),
                        unsaved: false,
                        icon: Some(IconName::Terminal),
                        glyph: facts.and_then(|f| f.status).map(status_glyph).or_else(|| {
                            Some(
                                Icon::new(IconName::Terminal)
                                    .size(IconSize::XSmall)
                                    .color(TextColor::Muted)
                                    .into_any_element(),
                            )
                        }),
                        toggle: None,
                        reading: false,
                    }
                }
            })
            .collect()
    }

    fn tab_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let active = self.hub.read(cx).tabs(cx).active().cloned();
        let tabs = self.centre_tabs(cx);
        let accent = c.text.accent;
        let line = c.border.default;
        // Keep the active tab fully visible: scroll it in when it changes.
        if let Some(ix) = tabs.iter().position(|t| active.as_ref() == Some(&t.key))
            && self.revealed_tab.borrow().as_ref() != active.as_ref()
        {
            self.tab_scroll.scroll_to_item(ix);
            *self.revealed_tab.borrow_mut() = active.clone();
        }
        let max = self.tab_scroll.max_offset().x;
        let width = self.tab_scroll.bounds().size.width;
        // Known once this draw is laid out: the arrows depend on it.
        cx.on_next_frame(window, move |this, _, cx| {
            let resized = this.tab_scroll.bounds().size.width != width;
            if resized {
                // A narrower strip (the window, a dock, the arrows) can cut
                // the active tab off.
                this.revealed_tab.take();
            }
            if resized || this.tab_scroll.max_offset().x != max {
                this.tab_strip.update(cx, |_, cx| cx.notify());
            }
        });
        let offset = self.tab_scroll.offset().x;
        let overflowing = max > px(0.);
        let mut strip = h_flex()
            .id("tab-strip")
            .flex_1()
            .min_w_0()
            .h_full()
            .items_stretch()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll)
            .on_scroll(
                cx.listener(|this, _, _, cx| this.tab_strip.update(cx, |_, cx| cx.notify())),
            );
        for (ix, tab) in tabs.into_iter().enumerate() {
            let selected = active.as_ref() == Some(&tab.key);
            strip = strip.child(self.centre_tab(ix, tab, selected, cx));
        }
        let strip = strip.child(
            div()
                .id("tab-bar-end")
                .flex_1()
                .border_b_1()
                .border_color(line)
                .drag_over::<DraggedTab>(move |s, _, _, _| s.border_l_2().border_color(accent))
                .on_drop(cx.listener(|this, d: &DraggedTab, _, cx| {
                    let end = this.hub.read(cx).tabs(cx).items().len();
                    this.hub.update(cx, |s, cx| s.move_tab(&d.key, end, cx));
                })),
        );
        let arrow =
            |id: &'static str, icon: IconName, label: &'static str, dir: f32, enabled: bool| {
                let handle = self.tab_scroll.clone();
                let hover = c.ghost.hover;
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .flex_none()
                    .w(rems(1.5))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_b_1()
                    .map(|el| {
                        if dir < 0. {
                            el.border_r_1()
                        } else {
                            el.border_l_1()
                        }
                    })
                    .border_color(line)
                    .when(enabled, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let viewport = handle.bounds().size.width;
                                let max = handle.max_offset().x;
                                let x =
                                    (handle.offset().x - viewport * 0.6 * dir).clamp(-max, px(0.));
                                handle.set_offset(point(x, handle.offset().y));
                                cx.notify();
                            }))
                    })
                    .child(Icon::new(icon).size(IconSize::XSmall).color(if enabled {
                        TextColor::Default
                    } else {
                        TextColor::Disabled
                    }))
            };
        h_flex()
            .id("tab-bar")
            .w_full()
            .role(Role::TabList)
            .aria_label("Open conversations")
            .flex_none()
            .h(TAB_BAR_HEIGHT)
            .items_stretch()
            .bg(c.surface.chrome_track)
            .when(overflowing, |el| {
                el.child(arrow(
                    "tab-scroll-left",
                    IconName::ChevronLeft,
                    "Scroll tabs left",
                    -1.,
                    offset < px(0.),
                ))
            })
            .child(strip)
            .when(overflowing, |el| {
                el.child(arrow(
                    "tab-scroll-right",
                    IconName::ChevronRight,
                    "Scroll tabs right",
                    1.,
                    offset > -max,
                ))
            })
            .child(
                h_flex().px_1().border_b_1().border_color(line).child(
                    IconButton::new("tab-new", IconName::Plus, "New chat")
                        .tooltip(hint(&NewConversation, cx))
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(NewConversation), cx)
                        }),
                ),
            )
            .into_any_element()
    }

    fn centre_tab(
        &self,
        ix: usize,
        tab: CentreTab,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let accent = c.text.accent;
        let CentreTab {
            key,
            title,
            indicator,
            tooltip,
            unsaved,
            icon,
            glyph,
            toggle,
            reading,
        } = tab;
        let slug = match &key {
            // Its conversation's tab has the same id.
            TabKey::History(id) => format!("history-{id}"),
            _ => key.id().to_string(),
        };
        let close_key = key.clone();
        let open_key = key.clone();
        let middle_key = key.clone();
        let toggle_key = key.clone();
        let right_key = key.clone();
        let drag = DraggedTab {
            key: key.clone(),
            title: title.clone(),
        };
        let drag_icon = icon.unwrap_or(if matches!(key, TabKey::Draft(_)) {
            IconName::Pencil
        } else {
            IconName::MessageSquare
        });
        let glyph = match glyph.or_else(|| {
            icon.map(|icon| {
                Icon::new(icon)
                    .size(IconSize::XSmall)
                    .color(TextColor::Muted)
                    .into_any_element()
            })
        }) {
            Some(glyph) => glyph,
            None => indicator.glyph(),
        };
        let preview = self.hub.read(cx).tabs(cx).is_preview(&key);
        let tab = TabShell::new(SharedString::from(format!("tab-{slug}")), title.clone())
            .selected(selected)
            .italic(preview);
        let tab = if unsaved {
            // An unsaved file or draft shows an accent dot in the leading
            // glyph slot, instead of the kind icon or the view toggle.
            tab.glyph(
                div()
                    .flex_none()
                    .size(rems(0.5))
                    .rounded_full()
                    .bg(accent)
                    .into_any_element(),
            )
        } else {
            match toggle {
                Some(toggle) => tab.glyph_button(
                    SharedString::from(format!("tab-toggle-{slug}")),
                    toggle.label.clone(),
                    Icon::new(toggle.icon)
                        .size(IconSize::XSmall)
                        .color(TextColor::Muted),
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle_file_display(&toggle_key, window, cx);
                    }),
                ),
                None => tab.glyph(glyph),
            }
        };
        let tab = tab.when(reading, |tab| {
            tab.mark(
                div()
                    .id(SharedString::from(format!("tab-reading-{slug}")))
                    .role(Role::Image)
                    .aria_label("Reading aloud")
                    .tooltip(Tooltip::text("Reading aloud · click to return"))
                    .child(
                        Icon::new(IconName::AudioLines)
                            .size(IconSize::XSmall)
                            .color(TextColor::Accent),
                    ),
            )
        });
        tab.on_close(
            SharedString::from(format!("tab-close-{slug}")),
            format!("Close {title}"),
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.hub.update(cx, |s, cx| s.close_tab(&close_key, cx));
            }),
        )
        .when_some(tooltip, |el, text| el.tooltip(Tooltip::text(text)))
        .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
            this.select_tab(&open_key, window, cx);
            // A double click keeps a preview tab.
            if e.click_count() >= 2 {
                this.hub.update(cx, |s, cx| s.keep_tab(&open_key, cx));
            }
        }))
        .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, window, cx| {
            cx.stop_propagation();
            this.open_menu(MenuKind::CentreTab(right_key.clone()), *at, window, cx);
        }))
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, _, _, cx| {
                this.hub.update(cx, |s, cx| s.close_tab(&middle_key, cx));
            }),
        )
        .on_drag(drag, move |d, _, _, cx| {
            cx.new(|_| DragPreview {
                icon: Some(drag_icon),
                title: d.title.clone(),
            })
        })
        .drag_over::<DraggedTab>(move |s, _, _, _| s.border_l_2().border_color(accent))
        .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| {
            this.hub.update(cx, |s, cx| s.move_tab(&d.key, ix, cx));
        }))
        .into_any_element()
    }

    /// Flips a file tab between its rendered and source views (the leading
    /// icon of the tab). Runs in the pane when it has one, else saves the
    /// choice for when the tab's project is next shown.
    fn toggle_file_display(&mut self, key: &TabKey, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane) = self.file_panes.get(key.id()).cloned() {
            pane.update(cx, |p, cx| p.toggle_display_mode(window, cx));
            return;
        }
        let file = self
            .hub
            .read(cx)
            .tabs(cx)
            .items()
            .iter()
            .find_map(|tab| match tab {
                Tab::File(file) if TabKey::File(file.id()) == *key => Some(file.clone()),
                _ => None,
            });
        let Some(file) = file else { return };
        let mode = file
            .display
            .unwrap_or_else(|| kind::default_display_mode(&file.path, None, file.line));
        let next = if mode == DisplayMode::Rendered {
            DisplayMode::Source
        } else {
            DisplayMode::Rendered
        };
        self.hub
            .update(cx, |s, cx| s.set_file_display(key, next, cx));
    }

    /// Opens a new draft in the selected project, focused.
    fn new_conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |s, cx| s.new_draft(None, cx));
        window.focus(&self.composer.focus_handle(cx), cx);
    }

    /// What the active tab shows, and whether the composer goes below it.
    fn tab_content(&self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let hub = self.hub.read(cx);
        let connected = hub.is_connected(cx);
        let no_tabs = hub.tabs(cx).active().is_none();
        let diagram = hub.tabs(cx).active_diagram();
        let on_diagram = diagram.is_some();
        let launch = hub
            .tabs(cx)
            .active_launch_output()
            .and_then(|tab| self.launch_panes.get(&tab.id).cloned());
        let on_launch = hub.tabs(cx).active_launch_output().is_some();
        let command = hub
            .tabs(cx)
            .active_command()
            .and_then(|tab| self.command_panes.get(&tab.id).cloned());
        let on_command = hub.tabs(cx).active_command().is_some();
        let git_diff = hub
            .tabs(cx)
            .active_git_diff()
            .and_then(|tab| self.diff_panes.get(&tab.id()).cloned());
        let on_git_diff = hub.tabs(cx).active_git_diff().is_some();
        let file = hub
            .tabs(cx)
            .active_file()
            .and_then(|tab| self.file_panes.get(&tab.id()).cloned());
        let on_file = hub.tabs(cx).active_file().is_some();
        let on_compare = matches!(hub.tabs(cx).active(), Some(TabKey::Compare(_)));
        let compare = match hub.tabs(cx).active() {
            Some(key @ TabKey::Compare(_)) => self.links.compare_panes.get(key.id()).cloned(),
            _ => None,
        };
        let pull_request = hub
            .tabs(cx)
            .active_pull_request()
            .and_then(|(repo, number)| {
                self.pr_panes
                    .get(&crate::tabs::PullRequestTab { repo, number }.id())
                    .cloned()
            });
        let on_pull_request = hub.tabs(cx).active_pull_request().is_some();
        let issue = match hub.tabs(cx).active() {
            Some(TabKey::Issue(id)) => self.issue_panes.get(id).cloned(),
            _ => None,
        };
        let on_issue = matches!(hub.tabs(cx).active(), Some(TabKey::Issue(_)));
        let preview = hub
            .tabs(cx)
            .active_request_preview()
            .and_then(|tab| self.preview_panes.get(&tab.id()).cloned());
        let on_preview = hub.tabs(cx).active_request_preview().is_some();
        let tool_call = match hub.tabs(cx).active() {
            Some(TabKey::ToolCall(id)) => self.tool_panes.get(id).cloned(),
            _ => None,
        };
        let on_tool_call = matches!(hub.tabs(cx).active(), Some(TabKey::ToolCall(_)));
        let on_history = hub.active_history(cx).is_some();
        let logs = matches!(hub.tabs(cx).active(), Some(TabKey::Logs))
            .then(|| self.logs_pane.clone())
            .flatten();
        let history = (hub.active_history(cx)).and_then(|id| self.history_panes.get(id).cloned());
        let settings = self.active_settings(cx);
        let on_settings = matches!(hub.tabs(cx).active(), Some(TabKey::Settings(_)));
        let content = if let Some(view) = settings {
            div()
                .flex_1()
                .min_h_0()
                .child(cached_fill(view, window))
                .into_any_element()
        } else if on_settings {
            div().flex_1().into_any_element()
        } else if let Some(pane) = logs {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = file {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if on_file {
            div().flex_1().into_any_element()
        } else if let Some(pane) = compare {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = pull_request {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = issue {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = git_diff {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = launch {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = command {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if let Some(pane) = preview {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if on_preview {
            div().flex_1().into_any_element()
        } else if let Some(pane) = tool_call {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if on_tool_call {
            div().flex_1().into_any_element()
        } else if let Some(pane) = history {
            div().flex_1().min_h_0().child(pane).into_any_element()
        } else if on_history {
            div().flex_1().into_any_element()
        } else if let Some(diagram) = diagram {
            div()
                .flex_1()
                .min_h_0()
                .child(
                    MermaidCanvas::new(
                        SharedString::from(format!("tab-{}", diagram.id)),
                        diagram.source.clone(),
                    )
                    .in_tab(),
                )
                .into_any_element()
        } else if connected && (no_tabs || hub.tabs(cx).active_draft().is_some()) {
            div()
                .flex_1()
                .min_h_0()
                .child(cached_fill(self.launchpad.clone(), window))
                .into_any_element()
        } else {
            match hub
                .viewed_conversation(cx)
                .and_then(|id| self.thread_views.get(id))
            {
                Some(view) => div()
                    .flex_1()
                    .min_h_0()
                    .child(cached_fill(view.clone(), window))
                    .into_any_element(),
                // A tab's view is being built, or the daemon is away (the
                // backend overlay says so).
                None => div().flex_1().into_any_element(),
            }
        };
        let show_composer = !no_tabs
            && !on_diagram
            && !on_launch
            && !on_command
            && !on_git_diff
            && !on_pull_request
            && !on_issue
            && !on_file
            && !on_compare
            && !on_preview
            && !on_tool_call
            && !on_history
            && !on_settings;
        (content, show_composer)
    }

    fn centre(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let (content, show_composer) = self.tab_content(window, cx);
        v_flex().flex_1().min_w_0().min_h_0().child(
            v_flex()
                .flex_1()
                .min_h_0()
                .bg(c.surface.editor)
                .child(cached_view(
                    self.tab_strip.clone(),
                    StyleRefinement::default()
                        .w_full()
                        .h(TAB_BAR_HEIGHT)
                        .flex_none(),
                    window,
                ))
                .child(
                    v_flex()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(content)
                        // Over the top of a conversation or a draft.
                        .when(show_composer, |el| {
                            el.child(div().absolute().top_0().left_0().right_0().child(
                                cached_view(
                                    self.review_marker.clone(),
                                    StyleRefinement::default().w_full().h(rems(3.5)),
                                    window,
                                ),
                            ))
                        }),
                )
                .when(show_composer, |el| el.child(self.composer.clone())),
        )
    }

    // ---------- overlays ----------

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (kind, position) = self.menu.clone()?;
        let this = cx.entity().downgrade();
        let entries: Vec<MenuEntry> = match kind {
            MenuKind::PanelTab(id) => {
                let side = self.layout.side_of(&id)?;
                let dock = self.layout.dock(side);
                let ix = dock.panels.iter().position(|p| id == p.as_str())?;
                let last = dock.panels.len() - 1;
                let title = self.panel(&id).map(|p| p.title(cx)).unwrap_or_default();
                let act = |f: Box<dyn Fn(&mut Layout)>| {
                    let this = this.clone();
                    move |_: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |w, cx| w.update_layout(cx, |l| f(l)));
                    }
                };
                let mut entries = Vec::new();
                for (to, icon, label) in [
                    (DockSide::Left, IconName::PanelLeft, "Move to left panel"),
                    (DockSide::Right, IconName::PanelRight, "Move to right panel"),
                    (
                        DockSide::Bottom,
                        IconName::PanelBottom,
                        "Move to bottom panel",
                    ),
                ] {
                    entries.push(
                        MenuEntry::item(
                            label,
                            act(Box::new({
                                let id = id.clone();
                                move |l| l.move_panel(&id, to, None)
                            })),
                        )
                        .icon(icon)
                        .disabled(to == side),
                    );
                }
                entries.push(MenuEntry::Separator);
                entries.push(
                    MenuEntry::item(
                        "Move left",
                        act(Box::new({
                            let id = id.clone();
                            move |l| l.shift_panel(&id, -1)
                        })),
                    )
                    .icon(IconName::ArrowLeft)
                    .disabled(ix == 0),
                );
                entries.push(
                    MenuEntry::item(
                        "Move right",
                        act(Box::new({
                            let id = id.clone();
                            move |l| l.shift_panel(&id, 1)
                        })),
                    )
                    .icon(IconName::ArrowRight)
                    .disabled(ix == last),
                );
                entries.push(MenuEntry::Separator);
                entries.push(
                    MenuEntry::item(
                        format!("Hide \u{201c}{title}\u{201d}"),
                        act(Box::new(move |l| l.hide_panel(&id))),
                    )
                    .icon(IconName::EyeOff),
                );
                entries
            }
            MenuKind::HiddenPanels(side) => {
                let mut entries = vec![MenuEntry::Header("Show panel".into())];
                for id in self.layout.hidden.clone() {
                    let Some(panel) = self.panel(&id) else {
                        continue;
                    };
                    let pid = panel.id();
                    let this = this.clone();
                    entries.push(
                        MenuEntry::item(panel.title(cx), move |_, cx| {
                            let _ = this.update(cx, |w, cx| {
                                w.update_layout(cx, |l| l.move_panel(&pid, side, None))
                            });
                        })
                        .icon(panel.icon()),
                    );
                }
                entries
            }
            MenuKind::CentreTab(key) => tab_menu::entries(self, &key, position, cx)?,
            MenuKind::Phone(menu) => self.phone_entries(menu, cx)?,
            MenuKind::Project(project_id) => {
                let hub = self.hub.read(cx);
                let directory = hub.project(&project_id, cx)?.directory.clone();
                let label = crate::projects::short_label(&directory, hub.index.read(cx).home());
                let select = {
                    let hub = self.hub.clone();
                    let id = project_id.clone();
                    let composer = self.composer.clone();
                    move |window: &mut Window, cx: &mut App| {
                        hub.update(cx, |s, cx| {
                            s.select_project(id.clone(), cx);
                            s.new_draft(None, cx);
                        });
                        window.focus(&composer.focus_handle(cx), cx);
                    }
                };
                let remove = {
                    let hub = self.hub.clone();
                    let id = project_id.clone();
                    move |window: &mut Window, cx: &mut App| {
                        let hub = hub.clone();
                        let id = id.clone();
                        ConfirmDialog::open(
                            Confirm {
                                title: "Remove project?".into(),
                                description: Some(
                                    format!(
                                        "This removes “{label}” from Nerve and deletes its Nerve conversations. Files on disk are not deleted."
                                    )
                                    .into(),
                                ),
                                confirm_label: "Remove".into(),
                                destructive: true,
                            },
                            move |_, cx| {
                                hub.update(cx, |s, cx| s.delete_project(id.clone(), cx))
                            },
                            window,
                            cx,
                        );
                    }
                };
                vec![
                    MenuEntry::item("New conversation", select).icon(IconName::Plus),
                    MenuEntry::item("Copy path", move |_, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(directory.clone()))
                    })
                    .icon(IconName::Copy),
                    MenuEntry::Separator,
                    MenuEntry::item("Remove", remove)
                        .icon(IconName::Trash2)
                        .destructive(),
                ]
            }
        };
        let dismiss = this.clone();
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                        .child(ContextMenu::new("menu", entries).on_dismiss(move |_, cx| {
                            let _ = dismiss.update(cx, |w, cx| w.close_menu(cx));
                        })),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// What a close guard ends in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    Tabs,
    Quit,
}

/// How the Quit action reaches the workspace (and its close guard).
pub struct QuitHook(gpui::WeakEntity<Workspace>);

impl gpui::Global for QuitHook {}

/// Whether the window shows a workspace, rather than why the start failed.
pub fn has_workspace(cx: &App) -> bool {
    cx.try_global::<QuitHook>().is_some()
}

/// Quits, asking about unsaved files and running work first. Deferred: the
/// action runs while the window is being updated, so the window cannot be
/// borrowed again yet.
pub fn request_quit(cx: &mut App) {
    cx.defer(|cx| {
        let Some(workspace) = cx.try_global::<QuitHook>().map(|h| h.0.clone()) else {
            return cx.quit();
        };
        let Some(window) = cx.windows().into_iter().next() else {
            return cx.quit();
        };
        let allowed = window
            .update(cx, |_, window, cx| {
                workspace
                    .update(cx, |w, cx| w.allow_close(window, cx))
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        if allowed {
            cx.quit();
        }
    });
}

/// Back, by `levels` of open sheets and phone pages ([`nerve_ui::phone::depth`]).
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn go_back(levels: usize, cx: &mut App) {
    let Some(workspace) = cx.try_global::<QuitHook>().map(|h| h.0.clone()) else {
        return;
    };
    let Some(window) = cx.windows().into_iter().next() else {
        return;
    };
    let _ = window.update(cx, |_, window, cx| {
        let sheets = nerve_ui::phone::sheets().min(levels);
        nerve_ui::phone::close_sheets(sheets, window, cx);
        if levels > sheets {
            let _ = workspace.update(cx, |w, cx| w.phone_back(levels - sheets, window, cx));
        }
    });
}

/// Window width (rem) below which docks open as drawers: the web's compact
/// tier (`max-width: 1023px`).
const COMPACT_WIDTH_REM: f32 = 64.;

const DRAFT_TITLE: &str = "New Conversation";

/// A tab of the centre strip, ready to draw.
struct CentreTab {
    key: TabKey,
    title: SharedString,
    indicator: Indicator,
    tooltip: Option<SharedString>,
    /// A draft with unsent text.
    unsaved: bool,
    /// The tab's kind icon (the drag preview; replaces the activity
    /// indicator unless `glyph` is set).
    icon: Option<IconName>,
    /// Replaces the glyph (a launch's status).
    glyph: Option<AnyElement>,
    /// A button in the glyph slot for a file tab with both a rendered and a
    /// source view; the icon shows the current mode.
    toggle: Option<TabToggle>,
    /// Read aloud is reading this file's preview.
    reading: bool,
}

struct TabToggle {
    icon: IconName,
    /// The action, for the tooltip and accessible name ("Show code").
    label: SharedString,
}

fn draft_tooltip(hub: &Hub, draft: &DraftTab, cx: &App) -> String {
    let project = hub
        .project(&draft.project_id, cx)
        .map(|p| p.name.as_str())
        .unwrap_or("Unknown project");
    format!("{DRAFT_TITLE} · {project} · created on first send")
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.phone_layout(window, cx);
        let c = cx.theme().colors.clone();
        if !cx.has_active_drag() {
            self.dragging_panel = false;
        }
        // Below the web's compact width the docks leave the row and open
        // one at a time as drawers over the centre.
        let width = window.viewport_size().width / window.rem_size();
        self.compact = width < COMPACT_WIDTH_REM;
        if !self.compact {
            self.drawer = None;
        }
        // Keep shortcuts working after focus is dropped (e.g. a menu closed).
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        self.reclaim_focus(window, cx);
        self.sync_panel_visibility(cx);
        let dragging_panel = self.dragging_panel;
        let menu = self.menu_overlay(cx);
        let (health, ever_connected) = {
            let connection = self.hub.read(cx).connection.read(cx);
            (connection.health(), connection.ever_connected())
        };
        // Until the first connection the workspace has nothing to show.
        let startup = !ever_connected && !health.is_ready();
        let corners = FrameGeometry::of(window).content_radius();
        let root = div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .v_flex()
            .font_family(FONT_SANS)
            .corners(corners)
            .bg(c.surface.chrome)
            .text_color(c.text.default)
            .text_role(TextRole::Ui)
            .child(self.smooth_scroll.layer())
            .child(self.input_probe(cx))
            .on_action(cx.listener(|this, _: &NewConversation, window, cx| {
                this.new_conversation(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                window.focus(&this.composer.focus_handle(cx), cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| {
                // Cmd+W with no tab left closes the window.
                if app_window::stays_running() && this.hub.read(cx).tabs(cx).active().is_none() {
                    app_window::hide();
                }
                this.hub.update(cx, |s, cx| s.close_active_tab(cx));
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                let target = SettingsTarget::page("");
                this.hub.update(cx, |s, cx| s.open_settings(target, cx));
            }))
            .on_action(cx.listener(|this, _: &OpenAbout, _, cx| {
                let target = SettingsTarget::page("about");
                this.hub.update(cx, |s, cx| s.open_settings(target, cx));
            }))
            .on_action(
                cx.listener(|this, _: &CloseOtherTabs, _, cx| this.close_other_active_tabs(cx)),
            )
            .on_action(
                cx.listener(|this, _: &RefreshTab, window, cx| this.refresh_active_tab(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleLeftDock, _, cx| this.toggle_dock(DockSide::Left, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleRightDock, _, cx| {
                    this.toggle_dock(DockSide::Right, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleBottomDock, _, cx| {
                this.toggle_dock(DockSide::Bottom, cx)
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.zoom(Some(1.), window, cx)))
            .on_action(
                cx.listener(|this, _: &ZoomOut, window, cx| this.zoom(Some(-1.), window, cx)),
            )
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(None, window, cx)))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                if this.menu.is_none() {
                    if this.drawer.take().is_some() {
                        cx.notify();
                    } else if let Some(view) = this.active_settings(cx) {
                        view.update(cx, |view, cx| view.back(cx));
                    } else {
                        // Nothing here to dismiss: the key goes on to the
                        // views' own handlers and `escape_unused`.
                        cx.propagate();
                    }
                }
                this.close_menu(cx)
            }))
            .on_key_down(cx.listener(Self::escape_unused))
            .map(|root| self.key_handlers(root, cx))
            .on_drag_move(
                cx.listener(move |this, e: &DragMoveEvent<DraggedHandle>, window, cx| {
                    let side = e.drag(cx).0;
                    let rem = f32::from(window.rem_size());
                    let pos = e.event.position;
                    let b = e.bounds;
                    let px_size = match side {
                        DockSide::Left => pos.x - b.left(),
                        DockSide::Right => b.right() - pos.x,
                        // The bounds take in the status bar under the dock.
                        DockSide::Bottom => {
                            b.bottom() - pos.y - STATUS_BAR_HEIGHT.to_pixels(px(rem))
                        }
                    };
                    let (min, max) = side.limits();
                    let size = (f32::from(px_size) / rem).clamp(min, max);
                    this.layout.dock_mut(side).size = size;
                    cx.notify();
                }),
            )
            .on_drop(cx.listener(|this, _: &DraggedHandle, _, cx| {
                this.layout.save(cx);
                cx.notify();
            }))
            .when(!self.phone.on, |root| {
                root.child(cached_view(
                    self.title_bar.clone(),
                    StyleRefinement::default()
                        .w_full()
                        .h(TITLE_BAR_HEIGHT)
                        .flex_none(),
                    window,
                ))
            });
        let root = if self.phone.on && !startup {
            root.child(self.phone_page(window, cx))
                .when(!health.is_ready(), |el| {
                    el.child(backend_status(&self.hub, &health, Placement::Overlay, cx))
                })
        } else if startup {
            root.child(backend_status(&self.hub, &health, Placement::Startup, cx))
        } else {
            root.child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .when(!self.compact || dragging_panel, |el| {
                        el.child(self.dock(DockSide::Left, dragging_panel, window, cx))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.centre(window, cx))
                            .when(!self.compact || dragging_panel, |el| {
                                el.child(self.dock(DockSide::Bottom, dragging_panel, window, cx))
                            }),
                    )
                    .when(!self.compact || dragging_panel, |el| {
                        el.child(self.dock(DockSide::Right, dragging_panel, window, cx))
                    })
                    .children(self.drawer(dragging_panel, window, cx))
                    .when(!health.is_ready(), |el| {
                        el.child(backend_status(&self.hub, &health, Placement::Overlay, cx))
                    }),
            )
            .child(cached_view(
                self.status_bar.clone(),
                StyleRefinement::default()
                    .w_full()
                    .h(STATUS_BAR_HEIGHT)
                    .flex_none(),
                window,
            ))
        };
        let root = root
            .children(menu)
            .children(self.tab_rename_overlay(cx))
            .children(nerve_ui::prelude::ModalLayer::render(window, cx));
        window_frame(root.into_any_element(), window, cx)
    }
}

#[cfg(test)]
#[path = "tests/render_counts.rs"]
mod render_counts;
