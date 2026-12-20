//! The Git Changes panel: Staged and Unstaged sections over the shared tree,
//! as a tree or a flat list, with stage, unstage and discard on a file, a
//! folder, a section or the selection, and drag between the sections. A port
//! of the web's `GitChangesArea.svelte` (changes only: no commit, branches,
//! stashes or sync). Decisions live in [`model`].

mod model;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use gpui::KeyBinding;
use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, actions, anchored,
    deferred, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::operations::{
    GitFileDiscard, GitFileStage, GitFileUnstage, GitProjectFilesStatusGet, GitWorkspaceRefresh,
};
use nerve_client::contracts::{
    GitFileStageParams, GitProjectFilesStatusGetParams, GitProjectFilesStatusGetResult,
    GitWorkspaceRefreshParams,
};
use nerve_ui::components::tree::{
    DropEffect, DropTarget, Placeholder, RowKind, RowState, TreeEvent, TreeRow, TreeView,
};
use nerve_ui::components::{PANEL_BODY_BOTTOM_PADDING, panel_scroll_body};
use nerve_ui::prelude::*;
use nerve_ui::{FileIcon, IconSize, Spinner};

use crate::actions::Dismiss;
use crate::git::GitEvent;
use crate::local_storage::LocalStorage;
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;
use crate::store::{Store, StoreEvent};
use crate::views::composer::ComposerHost;

use self::model::{
    Area, Change, GitKey, MenuItem, MenuKind, Op, Target, ViewMode, changed_files, copy_text,
    counts, discard_message, drop_op, empty_label, expanded_keys, key_paths, layout, menu_items,
    plan, repo_list, resolve, status_letter, status_title, status_tone, sync_collapsed,
};

actions!(
    git_panel,
    [
        /// Stage the selected rows.
        StageSelection,
        /// Unstage the selected rows.
        UnstageSelection,
        /// Discard the selected rows' changes, after confirming.
        DiscardSelection,
    ]
);

/// Binds the panel's keys. Call once at startup, next to the tree's.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("GitPanel && !editing");
    cx.bind_keys([
        KeyBinding::new("alt-s", StageSelection, ctx),
        KeyBinding::new("alt-u", UnstageSelection, ctx),
        KeyBinding::new("delete", DiscardSelection, ctx),
    ]);
}

/// The key of the view mode preference in [`LocalStorage`].
const MODE_KEY: &str = "git.changes.viewMode";

fn collapsed_key(project: &str, repo: &str) -> String {
    format!("git.changeTreeCollapsed.v1:{project}:{repo}")
}

/// What the rows draw, shared with the tree's row closure.
#[derive(Default)]
struct RowData {
    files: HashMap<GitKey, Change>,
    counts: HashMap<GitKey, usize>,
    mode: Option<ViewMode>,
    busy: bool,
}

pub struct GitPanel {
    store: Entity<Store>,
    tree: Entity<TreeView<GitKey>>,
    rows: Rc<RefCell<RowData>>,
    /// The project the changes belong to.
    project: Option<String>,
    changes: Vec<Change>,
    /// The status has been read for `project`.
    loaded: bool,
    status_errors: Vec<String>,
    mode: ViewMode,
    /// Rows the user collapsed, by repository; loaded from storage per
    /// project and repository.
    collapsed: HashMap<String, HashSet<String>>,
    /// Every row of the last layout that can expand.
    branches: Vec<GitKey>,
    /// The tree revision the collapsed sets are in step with.
    seen_revision: u64,
    generation: u64,
    fetch: Option<Task<()>>,
    refreshing: bool,
    /// Requests in flight.
    busy: usize,
    error: Option<SharedString>,
    /// The rows a context menu is open on, and where.
    menu: Option<(Vec<GitKey>, Point<Pixels>)>,
    menu_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl GitPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let rows = Rc::new(RefCell::new(RowData::default()));
        let panel = cx.weak_entity();
        let tree = cx.new(|cx| {
            let row_rows = rows.clone();
            let row_panel = panel.clone();
            TreeView::new(
                "git-changes-tree",
                move |row, state, _window, cx| render_row(row, &state, &row_rows, &row_panel, cx),
                cx,
            )
            .can_drop(|target, dragged| match target {
                DropTarget::Row(k) if drop_op(k, &dragged.items).is_some() => DropEffect::Move,
                _ => DropEffect::None,
            })
            .can_drop_external(|_, _| DropEffect::None)
            .empty_label(|parent| empty_label(parent).into())
            // Folders show open and closed in their icon; only the section
            // and repository headers, which have none, keep a chevron.
            .disclosure_for(|row| matches!(row.key, Some(GitKey::Section(..) | GitKey::Repo(_))))
            .bottom_padding(PANEL_BODY_BOTTOM_PADDING)
        });
        let mode = LocalStorage::get::<String>(cx, MODE_KEY)
            .and_then(|m| ViewMode::parse(&m))
            .unwrap_or(ViewMode::Tree);
        let git = store.read(cx).git.clone();
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| this.follow_project(cx)),
            cx.subscribe(&store, |this, _, event: &StoreEvent, cx| {
                if matches!(event, StoreEvent::WorkbenchConnected) {
                    this.fetch(false, cx);
                }
            }),
            cx.subscribe(&git, |this, _, event: &GitEvent, cx| {
                let GitEvent::Changed { project_id } = event;
                if this.project.as_ref() == Some(project_id) {
                    this.fetch(false, cx);
                }
            }),
            // The repositories the snapshot found.
            cx.observe(&git, |this, _, cx| this.relayout(cx)),
            cx.observe(&tree, |this, _, cx| this.sync_expansion(cx)),
            cx.subscribe(&tree, |this, _, event: &TreeEvent<GitKey>, cx| {
                this.on_tree_event(event, cx)
            }),
        ];
        let mut this = Self {
            store,
            tree,
            rows,
            project: None,
            changes: Vec::new(),
            loaded: false,
            status_errors: Vec::new(),
            mode,
            collapsed: HashMap::new(),
            branches: Vec::new(),
            seen_revision: 0,
            generation: 0,
            fetch: None,
            refreshing: false,
            busy: 0,
            error: None,
            menu: None,
            menu_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.follow_project(cx);
        this
    }

    fn project_directory(&self, cx: &App) -> Option<String> {
        let store = self.store.read(cx);
        let id = self.project.as_deref()?;
        store.project(id).map(|p| p.directory.clone())
    }

    // ---------- data ----------

    fn follow_project(&mut self, cx: &mut Context<Self>) {
        let selected = self.store.read(cx).selected_project.clone();
        if selected == self.project {
            return;
        }
        self.project = selected;
        self.changes.clear();
        self.status_errors.clear();
        self.collapsed.clear();
        self.loaded = false;
        self.menu = None;
        self.error = None;
        self.relayout(cx);
        self.fetch(false, cx);
    }

    /// Reads the files' status. A read that crossed a poll (`stale`) is
    /// repeated once.
    fn fetch(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let client = self.store.read(cx).workbench.clone();
        self.fetch = Some(cx.spawn(async move |this, cx| {
            for attempt in 0..2 {
                let result = client
                    .request::<GitProjectFilesStatusGet>(&GitProjectFilesStatusGetParams {
                        project_id: project.clone(),
                        refresh: refresh && attempt == 0,
                    })
                    .await;
                let stale = result.as_ref().is_ok_and(|r| r.stale == Some(true));
                let applied = this.update(cx, |this, cx| {
                    this.apply_status(&project, generation, result, cx)
                });
                if !matches!(applied, Ok(true)) || !stale {
                    break;
                }
            }
        }));
    }

    fn apply_status(
        &mut self,
        project: &str,
        generation: u64,
        result: Result<GitProjectFilesStatusGetResult, nerve_client::ClientError>,
        cx: &mut Context<Self>,
    ) -> bool {
        if generation != self.generation || self.project.as_deref() != Some(project) {
            return false;
        }
        self.refreshing = false;
        match result {
            Ok(response) => {
                self.changes = response
                    .files
                    .iter()
                    .map(|f| Change {
                        repo: f.repo.clone(),
                        path: f.path.clone(),
                        renamed_from: f.renamed_from.clone(),
                        index: f.index.chars().next().unwrap_or(' '),
                        worktree: f.worktree.chars().next().unwrap_or(' '),
                        staged: f.staged,
                        untracked: f.untracked,
                    })
                    .collect();
                self.status_errors = response
                    .errors
                    .iter()
                    .map(|e| format!("{}: {}", e.repo, e.message))
                    .collect();
                self.loaded = true;
                self.relayout(cx);
            }
            // Keep what is shown; say why it may be out of date.
            Err(e) => {
                self.status_errors = vec![format!("Could not read changes: {e}")];
                cx.notify();
            }
        }
        true
    }

    /// The repositories listed: those the snapshot discovered and those the
    /// changes name.
    fn repos(&self, cx: &App) -> Vec<String> {
        let git = self.store.read(cx).git.read(cx);
        let discovered = git
            .snapshot()
            .map(|s| {
                s.summaries
                    .iter()
                    .filter(|r| r.is_repo)
                    .map(|r| r.relative_path.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        repo_list(discovered, &self.changes)
    }

    fn ensure_collapsed(&mut self, repos: &[String], cx: &App) {
        let Some(project) = self.project.clone() else {
            return;
        };
        for repo in repos {
            if !self.collapsed.contains_key(repo) {
                let stored: Vec<String> =
                    LocalStorage::get(cx, &collapsed_key(&project, repo)).unwrap_or_default();
                self.collapsed
                    .insert(repo.clone(), stored.into_iter().collect());
            }
        }
    }

    /// Rebuilds the tree from the changes, the repositories and the mode.
    fn relayout(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        self.ensure_collapsed(&repos, cx);
        let laid = layout(&repos, &self.changes, self.mode);
        let expanded = expanded_keys(&laid.branches, &self.collapsed);
        self.branches = laid.branches;
        {
            let mut rows = self.rows.borrow_mut();
            rows.files = self
                .changes
                .iter()
                .flat_map(|c| {
                    Area::ALL
                        .into_iter()
                        .filter(|a| c.in_area(*a))
                        .map(|a| (c.key(a), c.clone()))
                })
                .collect();
            rows.counts = counts(&self.changes);
            rows.mode = Some(self.mode);
            rows.busy = self.busy > 0;
        }
        let revision = self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |model| {
                for level in laid.levels {
                    let empty = level.children.is_empty();
                    model.set_children(level.parent.as_ref(), level.children);
                    if empty && level.parent.is_some() {
                        model.set_placeholder(level.parent.as_ref(), Some(Placeholder::Empty));
                    }
                }
                model.set_expanded(expanded);
                model.revision()
            })
        });
        self.seen_revision = revision;
        cx.notify();
    }

    /// Persists the folders the user opened or closed, per repository.
    fn sync_expansion(&mut self, cx: &mut Context<Self>) {
        let tree = self.tree.read(cx);
        let revision = tree.model().revision();
        if revision == self.seen_revision {
            return;
        }
        self.seen_revision = revision;
        let model = tree.model();
        let changed = sync_collapsed(&mut self.collapsed, &self.branches, |k| {
            model.is_expanded(k)
        });
        let Some(project) = self.project.clone() else {
            return;
        };
        for repo in changed {
            let mut ids: Vec<&String> = self.collapsed[&repo].iter().collect();
            ids.sort();
            LocalStorage::set(cx, &collapsed_key(&project, &repo), &ids);
        }
    }

    fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.mode = mode;
        LocalStorage::set(cx, MODE_KEY, mode.as_str());
        self.relayout(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.refreshing = true;
        let client = self.store.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<GitWorkspaceRefresh>(&GitWorkspaceRefreshParams {
                    force: true,
                    project_id: project,
                    repo: None,
                })
                .await;
            if let Err(e) = result {
                log::debug!("git.workspace.refresh: {e}");
            }
            let _ = this.update(cx, |this, cx| this.fetch(true, cx));
        })
        .detach();
        cx.notify();
    }

    // ---------- actions ----------

    /// Runs `op` over `keys`; discarding asks first.
    fn request(&mut self, op: Op, keys: Vec<GitKey>, window: &mut Window, cx: &mut Context<Self>) {
        let targets = plan(op, &resolve(&keys, &self.changes));
        if targets.is_empty() || self.busy > 0 {
            return;
        }
        if op != Op::Discard {
            self.execute(op, targets, cx);
            return;
        }
        let (title, description) = discard_message(&keys, targets.len());
        let panel = cx.weak_entity();
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(description.into()),
                confirm_label: "Discard".into(),
                destructive: true,
            },
            move |_, cx| {
                let targets = targets.clone();
                let _ = panel.update(cx, |p, cx| p.execute(Op::Discard, targets, cx));
            },
            window,
            cx,
        );
    }

    fn execute(&mut self, op: Op, targets: Vec<Target>, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.busy += 1;
        self.error = None;
        self.rows.borrow_mut().busy = true;
        let client = self.store.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let mut failure = None;
            for target in targets {
                let params = GitFileStageParams {
                    path: target.path.clone(),
                    project_id: project.clone(),
                    repo: target.repo.clone(),
                };
                let result = match op {
                    Op::Stage => client.request::<GitFileStage>(&params).await.map(drop),
                    Op::Unstage => client.request::<GitFileUnstage>(&params).await.map(drop),
                    Op::Discard => client.request::<GitFileDiscard>(&params).await.map(drop),
                };
                if let Err(e) = result {
                    failure = Some(format!("{} failed for {}: {e}", op.label(), target.path));
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.busy -= 1;
                this.rows.borrow_mut().busy = this.busy > 0;
                this.error = failure.map(SharedString::from);
                this.fetch(true, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn selection(&self, cx: &App) -> Vec<GitKey> {
        self.tree.read(cx).model().selected_keys()
    }

    fn on_tree_event(&mut self, event: &TreeEvent<GitKey>, cx: &mut Context<Self>) {
        match event {
            // The diff tab comes with the file viewer; until then a file
            // opens in the default app.
            TreeEvent::Activate(GitKey::File(repo, _, path))
            | TreeEvent::Secondary(GitKey::File(repo, _, path)) => {
                let deleted = self
                    .changes
                    .iter()
                    .any(|c| c.repo == *repo && c.repo_path() == path && c.deleted());
                if let (false, Some(dir)) = (deleted, self.project_directory(cx)) {
                    let full = format!("{dir}/{}", model::project_path(repo, path));
                    crate::files::local::open_with_default_app(Path::new(&full), cx);
                }
            }
            TreeEvent::ContextMenu {
                target,
                selection,
                position,
            } => {
                let keys = if selection.is_empty() {
                    target.iter().cloned().collect()
                } else {
                    selection.clone()
                };
                if !keys.is_empty() {
                    self.menu = Some((keys, *position));
                    cx.notify();
                }
            }
            // Staging and unstaging need no confirmation.
            TreeEvent::Drop {
                target: DropTarget::Row(target),
                items,
                ..
            } => {
                if let Some(op) = drop_op(target, items) {
                    let targets = plan(op, &resolve(items, &self.changes));
                    if !targets.is_empty() && self.busy == 0 {
                        self.execute(op, targets, cx);
                    }
                }
            }
            _ => {}
        }
    }

    // ---------- rendering ----------

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (mode_icon, mode_name) = match self.mode {
            ViewMode::Tree => (IconName::List, "Show as list"),
            ViewMode::Flat => (IconName::FolderTree, "Show as tree"),
        };
        let count = changed_files(&self.changes);
        PanelHeader::new("Git Changes")
            .when(count > 0, |h| h.count(count.to_string()))
            .actions([
                IconButton::new("git-view-mode", mode_icon, mode_name)
                    .size(ControlSize::Medium)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mode = this.mode.toggled();
                        this.set_mode(mode, cx)
                    }))
                    .into_any_element(),
                IconButton::new("git-refresh", IconName::RefreshCw, "Refresh")
                    .size(ControlSize::Medium)
                    .disabled(self.project.is_none() || self.refreshing)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                    .into_any_element(),
            ])
    }

    fn banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = cx.theme().colors.clone();
        let message = self
            .error
            .clone()
            .or_else(|| self.status_errors.first().cloned().map(SharedString::from))?;
        let dismissable = self.error.is_some();
        Some(
            h_flex()
                .flex_none()
                .gap_1()
                .mx_2()
                .mb_1()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(c.destructive.background)
                .text_color(c.destructive.fg)
                .text_role(TextRole::Caption)
                .child(div().flex_1().min_w_0().child(message))
                .when(dismissable, |el| {
                    el.child(
                        IconButton::new("git-dismiss-error", IconName::X, "Dismiss")
                            .size(ControlSize::Compact)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.error = None;
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        if store.selected_project.is_none() {
            return EmptyState::new(
                "No project selected.",
                "Use the projects button in the title bar to get started.",
            )
            .into_any_element();
        }
        if !self.loaded {
            return h_flex()
                .flex_1()
                .justify_center()
                .items_center()
                .gap_2()
                .child(Spinner::new())
                .child(Label::new("Loading changes…").color(TextColor::Muted))
                .into_any_element();
        }
        let not_a_repo = store.git.read(cx).snapshot().is_some_and(|s| {
            s.loaded && !s.project_is_repo && !s.summaries.iter().any(|r| r.is_repo)
        });
        if not_a_repo && self.changes.is_empty() {
            return EmptyState::new(
                "Not a Git repository",
                "This project's folder has no repository.",
            )
            .icon(IconName::GitBranch)
            .into_any_element();
        }
        let handle = self.tree.read(cx).scroll_handle().clone();
        panel_scroll_body("git-scrollbar", &handle, self.tree.clone()).into_any_element()
    }

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (keys, position) = self.menu.clone()?;
        let entries = resolve(&keys, &self.changes);
        let directory = self.project_directory(cx).unwrap_or_default();
        let paths: Vec<(String, bool)> = key_paths(&keys);
        let panel = cx.weak_entity();
        let mut menu: Vec<MenuEntry> = Vec::new();
        for item in menu_items(&keys, &entries) {
            let MenuItem::Action { kind, label } = item else {
                menu.push(MenuEntry::Separator);
                continue;
            };
            let keys = keys.clone();
            let paths = paths.clone();
            let directory = directory.clone();
            let panel = panel.clone();
            let first = paths.first().map(|(p, _)| format!("{directory}/{p}"));
            let handler = move |window: &mut Window, cx: &mut App| match kind {
                MenuKind::Stage | MenuKind::Unstage | MenuKind::Discard => {
                    let op = match kind {
                        MenuKind::Stage => Op::Stage,
                        MenuKind::Unstage => Op::Unstage,
                        _ => Op::Discard,
                    };
                    let keys = keys.clone();
                    let _ = panel.update(cx, |p, cx| p.request(op, keys, window, cx));
                }
                MenuKind::Mention => {
                    for (path, is_dir) in &paths {
                        ComposerHost::insert_mention(path, *is_dir, window, cx);
                    }
                }
                MenuKind::CopyPath | MenuKind::CopyRelativePath => {
                    let list: Vec<String> = paths.iter().map(|(p, _)| p.clone()).collect();
                    let text = copy_text(&list, &directory, kind == MenuKind::CopyRelativePath);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                MenuKind::OpenWithDefault => {
                    if let Some(path) = &first {
                        crate::files::local::open_with_default_app(Path::new(path), cx);
                    }
                }
                MenuKind::ShowInFileManager => {
                    if let Some(path) = &first {
                        crate::files::local::show_in_file_manager(Path::new(path), cx);
                    }
                }
            };
            let icon = match kind {
                MenuKind::Stage => IconName::Plus,
                MenuKind::Unstage => IconName::Minus,
                MenuKind::Discard => IconName::Undo2,
                MenuKind::Mention => IconName::AtSign,
                MenuKind::CopyPath | MenuKind::CopyRelativePath => IconName::Copy,
                MenuKind::OpenWithDefault => IconName::ExternalLink,
                MenuKind::ShowInFileManager => IconName::FolderOpen,
            };
            let entry = MenuEntry::item(label, handler).icon(icon);
            menu.push(if kind == MenuKind::Discard {
                entry.destructive()
            } else {
                entry
            });
        }
        if menu.is_empty() {
            return None;
        }
        let this = cx.entity().downgrade();
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .track_focus(&self.menu_focus)
                        .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .child(ContextMenu::new("git-changes-menu", menu).on_dismiss(
                            move |_, cx| {
                                let _ = this.update(cx, |p, cx| {
                                    p.menu = None;
                                    cx.notify();
                                });
                            },
                        )),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

impl Panel for GitPanel {
    const ID: &'static str = "git";
    const ICON: IconName = IconName::GitBranch;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Git Changes".into()
    }

    fn count(&self, _cx: &App) -> Option<SharedString> {
        let count = changed_files(&self.changes);
        (count > 0).then(|| count.to_string().into())
    }
}

impl Render for GitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.menu.is_some() && !self.menu_focus.contains_focused(window, cx) {
            window.focus(&self.menu_focus, cx);
        }
        v_flex()
            .size_full()
            .key_context("GitPanel")
            .on_action(cx.listener(|this, _: &StageSelection, window, cx| {
                let keys = this.selection(cx);
                this.request(Op::Stage, keys, window, cx)
            }))
            .on_action(cx.listener(|this, _: &UnstageSelection, window, cx| {
                let keys = this.selection(cx);
                this.request(Op::Unstage, keys, window, cx)
            }))
            .on_action(cx.listener(|this, _: &DiscardSelection, window, cx| {
                let keys = this.selection(cx);
                this.request(Op::Discard, keys, window, cx)
            }))
            .child(self.header(cx))
            .children(self.banner(cx))
            .child(self.body(cx))
            .children(self.menu_overlay(cx))
    }
}

// ---------- rows ----------

/// One row's content; the tree adds the indent and disclosure.
fn render_row(
    row: &TreeRow<GitKey>,
    state: &RowState,
    data: &Rc<RefCell<RowData>>,
    panel: &WeakEntity<GitPanel>,
    cx: &mut App,
) -> AnyElement {
    let Some(key) = row.key.clone() else {
        return div().into_any_element();
    };
    let data = data.borrow();
    let count = data.counts.get(&key).copied().unwrap_or(0);
    let busy = data.busy;
    let always = state.selected || state.sticky;
    match (&row.kind, &key) {
        (RowKind::Section, GitKey::Section(_, area)) => {
            let actions = (count > 0)
                .then(|| action_buttons(&key, *area, true, busy, false, panel))
                .into_iter()
                .flatten();
            h_flex()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(
                    Label::new(row.label.to_string())
                        .weight(gpui::FontWeight::MEDIUM)
                        .color(TextColor::Muted),
                )
                .child(Label::new(format!("({count})")).color(TextColor::Placeholder))
                .child(div().flex_1())
                .children(actions)
                .into_any_element()
        }
        (RowKind::Branch, GitKey::Repo(_)) => {
            let total: usize = Area::ALL
                .into_iter()
                .map(|a| {
                    data.counts
                        .get(&GitKey::Section(key.repo().to_string(), a))
                        .copied()
                        .unwrap_or(0)
                })
                .sum();
            h_flex()
                .w_full()
                .min_w_0()
                .gap_1p5()
                .child(
                    Icon::new(IconName::GitBranch)
                        .size(IconSize::Small)
                        .color(TextColor::Muted),
                )
                .child(div().min_w_0().truncate().child(row.label.to_string()))
                .when(total > 0, |el| {
                    el.child(Label::new(format!("({total})")).color(TextColor::Placeholder))
                })
                .into_any_element()
        }
        (RowKind::Branch, GitKey::Folder(_, area, _)) => {
            let actions = action_buttons(&key, *area, false, busy, !always, panel);
            h_flex()
                .group("git-row")
                .w_full()
                .min_w_0()
                .gap_1p5()
                .child(if state.loading {
                    Spinner::new().size(IconSize::Medium).into_any_element()
                } else {
                    FileIcon::new(&row.label, true, row.expanded)
                        .size(IconSize::Medium)
                        .into_any_element()
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(row.label.to_string()),
                )
                .children(actions)
                .into_any_element()
        }
        (RowKind::Leaf, GitKey::File(_, area, path)) => {
            let Some(change) = data.files.get(&key) else {
                return div().into_any_element();
            };
            let tone = status_tone(change);
            let color = cx.theme().status(tone).fg;
            let letter = status_letter(change, *area);
            let dir = (data.mode == Some(ViewMode::Flat))
                .then(|| path.rsplit_once('/').map(|(d, _)| d.to_string()))
                .flatten();
            let actions = action_buttons(&key, *area, false, busy, !always, panel);
            h_flex()
                .group("git-row")
                .w_full()
                .min_w_0()
                .gap_1p5()
                .child(FileIcon::new(&row.label, false, false).size(IconSize::Medium))
                .child(
                    h_flex()
                        .id(ElementId::Name(format!("git-file-{key:?}").into()))
                        .flex_1()
                        .min_w_0()
                        .gap_1p5()
                        .overflow_hidden()
                        .tooltip(Tooltip::text(status_title(change, *area)))
                        .child(
                            div()
                                .flex_shrink_0()
                                .max_w_full()
                                .truncate()
                                .text_color(color)
                                .child(row.label.to_string()),
                        )
                        .children(dir.map(|d| {
                            div()
                                .min_w_0()
                                .truncate()
                                .text_role(TextRole::Caption)
                                .text_color(cx.theme().colors.text.muted)
                                .child(d)
                        })),
                )
                .children(actions)
                .child(
                    div()
                        .flex_none()
                        .w(rems(0.875))
                        .text_color(color)
                        .child(letter.to_string()),
                )
                .into_any_element()
        }
        _ => div().into_any_element(),
    }
}

/// The stage or unstage button and the discard button of a row. Section
/// rows show them always; others when hovered, selected or focused.
fn action_buttons(
    key: &GitKey,
    area: Area,
    all: bool,
    busy: bool,
    on_hover: bool,
    panel: &WeakEntity<GitPanel>,
) -> Vec<AnyElement> {
    let (stage_op, stage_icon, stage_name) = match (area, all) {
        (Area::Staged, true) => (Op::Unstage, IconName::Minus, "Unstage all"),
        (Area::Staged, false) => (Op::Unstage, IconName::Minus, "Unstage"),
        (Area::Unstaged, true) => (Op::Stage, IconName::Plus, "Stage all"),
        (Area::Unstaged, false) => (Op::Stage, IconName::Plus, "Stage"),
    };
    let discard_name = if all { "Discard all" } else { "Discard" };
    [
        (stage_op, stage_icon, stage_name),
        (Op::Discard, IconName::Undo2, discard_name),
    ]
    .into_iter()
    .map(|(op, icon, name)| {
        let id = ElementId::Name(format!("git-{}-{key:?}", op.label()).into());
        let (key, panel) = (key.clone(), panel.clone());
        IconButton::new(id, icon, name)
            .disabled(busy)
            .when(on_hover, |b| b.visible_on_hover("git-row"))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let keys = vec![key.clone()];
                let _ = panel.update(cx, |p, cx| p.request(op, keys, window, cx));
            })
            .into_any_element()
    })
    .collect()
}
