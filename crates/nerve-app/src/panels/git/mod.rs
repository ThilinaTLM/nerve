//! The Git panel: the project's repositories and worktrees with the selected
//! branch's pull request below them, and that branch's changes (Staged and
//! Unstaged over the shared tree, as a tree or a flat list, with stage,
//! unstage, discard and stash on a file, a folder, a section or the
//! selection, and drag between the sections). A port of the web's
//! `GitPanel.svelte`, `GitRepoTree.svelte` and `GitChangesArea.svelte`. Rules
//! live in [`model`] (changes), [`repos`] (list) and [`remote`] (actions,
//! menus); the daemon operations in [`ops`]; the rows in [`list`]; the
//! selected branch in [`branch`]; the dialogs in [`dialogs`]. A phone shows
//! the same state as one list ([`phone`]).

mod branch;
mod dialogs;
mod list;
mod model;
pub use self::model::GitKey;
mod ops;
mod phone;
mod remote;
mod repos;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use gpui::KeyBinding;
use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window,
    actions, anchored, deferred, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::operations::{
    GitFileDiscard, GitFileStage, GitFileUnstage, GitStashCreate, GitWorkspaceRefresh,
};
use nerve_client::contracts::{
    Activity, ActivityUpdatedNotice, GitFileStageParams, GitProjectFilesStatusGetResult,
    GitStashCreateParams, GitStashCreateParamsArea, GitWorkspaceRefreshParams,
};
use nerve_ui::NavKey;
use nerve_ui::components::tree::{
    DropEffect, DropTarget, Placeholder, RowKind, RowState, TreeEvent, TreeRow, TreeView,
};
use nerve_ui::components::{
    PANEL_BODY_BOTTOM_PADDING, PanelSections, SearchField, Section, SectionsLayout, SegmentOption,
    SegmentedControl, panel_scroll_body,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::TextArea;
use nerve_ui::{FileIcon, IconSize, Spinner, TextAreaEvent};
use serde::{Deserialize, Serialize};

use crate::actions::Dismiss;
use crate::git::{GitEvent, GitRepo, GitWorkspace, read_files_status};
use crate::git_ui::BranchPicker;
use crate::git_ui::pr_menu::{PrMenu, PrMenuEvent};
use crate::github::PrModel;
use crate::github::watch::Interest;
use crate::hub::{Hub, HubEvent};
use crate::local_storage::LocalStorage;
use crate::sections_storage;
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;
use crate::views::composer::ComposerHost;

use self::list::Target;
use self::model::{
    Area, Change, MenuItem, MenuKind, Op, ViewMode, changes_meta, copy_text, counts,
    discard_message, drop_op, empty_label, expanded_keys, key_paths, layout, menu_items,
    not_a_repository, plan, resolve, status_letter, status_title, status_tone, sync_collapsed,
};
use self::repos::{
    Facts, Filter, Group, RemoteOp, Shown, build_groups, default_selected, filter_counts,
    filter_groups, nav_rows,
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
    let letters = Some("GitPanel && !editing && !TextArea");
    cx.bind_keys([
        // Not in the filter field, where Option+letter types on macOS.
        KeyBinding::new("alt-s", StageSelection, letters),
        KeyBinding::new("alt-u", UnstageSelection, letters),
        KeyBinding::new("delete", DiscardSelection, ctx),
    ]);
}

/// The key of the view mode preference in [`LocalStorage`].
const MODE_KEY: &str = "git.changes.viewMode";
const PANEL_ID: &str = "git";
/// The pull request card's height until it was measured.
const CARD_PX: f32 = 104.;

fn collapsed_key(project: &str, repo: &str) -> String {
    format!("git.changeTreeCollapsed.v1:{project}:{repo}")
}

/// v1 remembered a single checkout's repository as open, though its list was
/// not shown; now it starts closed, on one line.
fn view_key(project: &str) -> String {
    format!("git.panelView.v2:{project}")
}

/// The remembered list choices of a project.
#[derive(Default, Serialize, Deserialize)]
struct ViewPrefs {
    #[serde(default)]
    filter: String,
    /// `None` until the user or the first snapshot decided what is open.
    #[serde(default)]
    expanded: Option<Vec<String>>,
    #[serde(default)]
    selected: Option<String>,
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
    hub: Entity<Hub>,
    git: Entity<GitWorkspace>,
    prs: Entity<PrModel>,
    tree: Entity<TreeView<GitKey>>,
    rows: Rc<RefCell<RowData>>,
    /// The project the changes belong to.
    project: Option<String>,
    changes: Vec<Change>,
    /// The status has been read for `project`.
    loaded: bool,
    /// Why the first read for `project` failed; `None` once one is running.
    load_error: Option<String>,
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
    /// The rows a context menu is open on, and where.
    menu: Option<(Vec<GitKey>, Point<Pixels>)>,
    /// A repository, worktree or all-repositories menu.
    repo_menu: Option<(Target, Point<Pixels>)>,
    /// The branch's pull request card's menu.
    pr_menu: Entity<PrMenu>,
    menu_focus: FocusHandle,
    // The repository list.
    layout: SectionsLayout,
    search: Entity<TextArea>,
    query: String,
    filter: Filter,
    expanded: HashSet<String>,
    expansion_known: bool,
    selected: Option<String>,
    cursor: Option<String>,
    list_focus: FocusHandle,
    list_scroll: ScrollHandle,
    hint_task: Option<Task<()>>,
    last_hint: Option<String>,
    // Remote operations.
    activities: Vec<Activity>,
    cancelling: HashSet<String>,
    /// Brings the selected row into view.
    reveal_task: Option<Task<()>>,
    // The selected branch.
    picker: Option<Entity<BranchPicker>>,
    _picker_subscription: Option<Subscription>,
    expanded_pr: Option<u64>,
    /// The height the pull request card last had.
    card_px: f32,
    interests: Vec<Interest>,
    visible: bool,
    phone: phone::PhoneChanges,
    _subscriptions: Vec<Subscription>,
}

impl GitPanel {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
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
        let search = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .placeholder("Filter repos or branches")
                .single_line(true);
            area.set_intercept_navigation(true);
            area
        });
        let mode = LocalStorage::get::<String>(cx, MODE_KEY)
            .and_then(|m| ViewMode::parse(&m))
            .unwrap_or(ViewMode::Tree);
        let (git, prs) = {
            let s = hub.read(cx);
            (s.git.clone(), s.prs.clone())
        };
        let pr_menu = cx.new(|cx| PrMenu::new(hub.clone(), cx));
        let subscriptions = vec![
            cx.observe(&hub.read(cx).index.clone(), |this, _, cx| {
                this.follow_project(cx)
            }),
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| match event {
                HubEvent::WorkbenchConnected => {
                    this.fetch(false, cx);
                    this.load_activities(cx);
                }
                HubEvent::WorkbenchNotice { event_type, data }
                    if event_type == "activity.updated" =>
                {
                    if let Ok(notice) =
                        serde_json::from_value::<ActivityUpdatedNotice>(data.clone())
                    {
                        this.apply_activity(notice, cx);
                    }
                }
                _ => {}
            }),
            cx.subscribe(&git, |this, _, event: &GitEvent, cx| {
                let GitEvent::Changed { project_id } = event;
                if this.project.as_ref() == Some(project_id) {
                    this.fetch(false, cx);
                }
            }),
            // The repositories the snapshot found.
            cx.observe(&git, |this, _, cx| {
                this.on_git(cx);
                cx.notify();
            }),
            cx.observe(&prs, |this, _, cx| {
                this.sync_picker(cx);
                cx.notify();
            }),
            cx.subscribe(&pr_menu, |this, _, event: &PrMenuEvent, cx| {
                let PrMenuEvent::ToggleChecks { number, .. } = event;
                this.toggle_checks(*number, cx);
            }),
            cx.observe(&tree, |this, _, cx| this.sync_expansion(cx)),
            cx.subscribe(&tree, |this, _, event: &TreeEvent<GitKey>, cx| {
                this.on_tree_event(event, cx)
            }),
            cx.subscribe(&search, |this, search, e: &TextAreaEvent, cx| match e {
                TextAreaEvent::Changed => {
                    this.query = search.read(cx).text().to_string();
                    cx.notify();
                }
                TextAreaEvent::Navigate(NavKey::Escape) => {
                    search.update(cx, |s, cx| s.clear(cx));
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            hub,
            git,
            prs,
            tree,
            rows,
            project: None,
            changes: Vec::new(),
            loaded: false,
            load_error: None,
            mode,
            collapsed: HashMap::new(),
            branches: Vec::new(),
            seen_revision: 0,
            generation: 0,
            fetch: None,
            refreshing: false,
            busy: 0,
            menu: None,
            repo_menu: None,
            pr_menu,
            menu_focus: cx.focus_handle(),
            layout: SectionsLayout::default(),
            search,
            query: String::new(),
            filter: Filter::All,
            expanded: HashSet::new(),
            expansion_known: false,
            selected: None,
            cursor: None,
            list_focus: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            hint_task: None,
            last_hint: None,
            activities: Vec::new(),
            cancelling: HashSet::new(),
            reveal_task: None,
            picker: None,
            _picker_subscription: None,
            expanded_pr: None,
            card_px: CARD_PX,
            interests: Vec::new(),
            visible: false,
            phone: Default::default(),
            _subscriptions: subscriptions,
        };
        this.follow_project(cx);
        this.load_activities(cx);
        this
    }

    fn project_directory(&self, cx: &App) -> Option<String> {
        let hub = self.hub.read(cx);
        let id = self.project.as_deref()?;
        hub.project(id, cx).map(|p| p.directory.clone())
    }

    // ---------- repositories ----------

    /// Every repository and worktree of the snapshot.
    fn repos(&self, cx: &App) -> Vec<GitRepo> {
        self.git
            .read(cx)
            .snapshot()
            .map(|s| s.summaries.clone())
            .unwrap_or_default()
    }

    fn groups(&self, cx: &App) -> Vec<Group> {
        build_groups(&self.repos(cx))
    }

    fn group_of(&self, repo: &GitRepo, cx: &App) -> Option<Group> {
        self.groups(cx)
            .into_iter()
            .find(|g| g.key == repo.worktree_group)
    }

    fn selected_repo(&self, cx: &App) -> Option<GitRepo> {
        let path = self.selected.as_deref()?;
        self.repos(cx).into_iter().find(|r| r.relative_path == path)
    }

    /// What the rules need besides the summaries.
    fn facts(&self, cx: &App) -> Facts {
        let project = self.project.as_deref();
        let repos = self.repos(cx);
        let prs = repos
            .iter()
            .filter_map(|r| Some((r.relative_path.clone(), self.pr_of(r, cx)?.1)))
            .collect();
        Facts {
            activities: self
                .activities
                .iter()
                .filter(|a| {
                    a.scope
                        .as_ref()
                        .and_then(|s| s.project_id.as_deref())
                        .is_none_or(|id| Some(id) == project)
                })
                .cloned()
                .collect(),
            errors: self
                .git
                .read(cx)
                .snapshot()
                .map(|s| s.errors.clone())
                .unwrap_or_default(),
            prs,
        }
    }

    fn shown(&self, facts: &Facts, cx: &App) -> Vec<Shown> {
        let (filter, query) = if self.filters(cx) {
            (self.filter, self.query.as_str())
        } else {
            (Filter::All, "")
        };
        filter_groups(&self.groups(cx), filter, query, facts)
    }

    fn select_repo(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() == Some(path) {
            return;
        }
        self.selected = Some(path.to_string());
        self.expanded_pr = None;
        self.save_view(cx);
        self.sync_picker(cx);
        self.relayout(cx);
        self.reveal_selected(cx);
    }

    fn save_view(&self, cx: &mut App) {
        let Some(project) = &self.project else { return };
        let mut expanded: Vec<String> = self.expanded.iter().cloned().collect();
        expanded.sort();
        LocalStorage::set(
            cx,
            &view_key(project),
            &ViewPrefs {
                filter: self.filter.id().to_string(),
                expanded: self.expansion_known.then_some(expanded),
                selected: self.selected.clone(),
            },
        );
    }

    fn save_layout(&self, cx: &mut App) {
        if let Some(project) = &self.project {
            sections_storage::save(cx, PANEL_ID, project, &self.layout);
        }
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.save_view(cx);
        self.reveal_selected(cx);
        cx.notify();
    }

    /// A discovery snapshot arrived: forget what is gone, pick a selection
    /// and, on the first load, open the selected repository.
    fn on_git(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        if !repos.is_empty() {
            let valid = self
                .selected
                .as_ref()
                .is_some_and(|s| repos.iter().any(|r| &r.relative_path == s));
            if !valid {
                self.selected = default_selected(&repos);
                self.save_view(cx);
            }
            let keys: HashSet<&str> = repos.iter().map(|r| r.worktree_group.as_str()).collect();
            let before = self.expanded.len();
            self.expanded.retain(|k| keys.contains(k.as_str()));
            let mut changed = before != self.expanded.len();
            if !self.expansion_known {
                let key = self
                    .selected_repo(cx)
                    .map(|r| r.worktree_group)
                    .or_else(|| self.groups(cx).first().map(|g| g.key.clone()))
                    // A single checkout says it all on one line.
                    .filter(|_| repos.len() > 1);
                self.expanded.extend(key);
                self.expansion_known = true;
                changed = true;
            }
            if changed {
                self.save_view(cx);
            }
        }
        self.sync_interests(cx);
        self.sync_picker(cx);
        self.relayout(cx);
    }

    // ---------- data ----------

    fn follow_project(&mut self, cx: &mut Context<Self>) {
        let selected = self.hub.read(cx).selected_project(cx).map(str::to_string);
        if selected == self.project {
            return;
        }
        self.project = selected;
        self.changes.clear();
        self.collapsed.clear();
        self.loaded = false;
        self.load_error = None;
        self.menu = None;
        self.repo_menu = None;
        self.picker = None;
        self._picker_subscription = None;
        self.interests.clear();
        self.last_hint = None;
        self.cursor = None;
        self.expanded_pr = None;
        self.layout = SectionsLayout::default();
        self.selected = None;
        self.expanded.clear();
        self.expansion_known = false;
        self.filter = Filter::All;
        if let Some(project) = self.project.clone() {
            self.layout = sections_storage::load(cx, PANEL_ID, &project);
            if let Some(prefs) = LocalStorage::get::<ViewPrefs>(cx, &view_key(&project)) {
                self.filter = Filter::from_id(&prefs.filter);
                self.selected = prefs.selected;
                if let Some(expanded) = prefs.expanded {
                    self.expanded = expanded.into_iter().collect();
                    self.expansion_known = true;
                }
            }
        }
        self.on_git(cx);
        self.fetch(false, cx);
    }

    /// Reads the files' status. A read that crossed a poll (`stale`) is
    /// repeated once.
    fn fetch(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        if self.load_error.take().is_some() {
            self.phone.invalidate();
            cx.notify();
        }
        self.generation += 1;
        let generation = self.generation;
        let client = self.hub.read(cx).workbench.clone();
        self.fetch = Some(cx.spawn(async move |this, cx| {
            for attempt in 0..2 {
                let result = read_files_status(&client, &project, refresh && attempt == 0).await;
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
                    // Like the web, whose changes come from the overview: no ignored paths.
                    .filter(|c| !c.is_ignored())
                    .collect();
                for e in response.errors.iter().flatten() {
                    self.fail(
                        "Could not read a repository",
                        format!("{}: {}", e.repo, e.message),
                        cx,
                    );
                }
                self.loaded = true;
                self.relayout(cx);
            }
            // Nothing to show yet: the section says why and offers a retry.
            Err(e) if !self.loaded => {
                self.load_error = Some(e.to_string());
                self.phone.invalidate();
                cx.notify();
            }
            // Keep what is shown; say why it may be out of date.
            Err(e) => {
                self.fail("Could not read changes", e.to_string(), cx);
                cx.notify();
            }
        }
        true
    }

    /// The changes of the selected worktree.
    fn selected_changes(&self) -> Vec<Change> {
        let Some(selected) = &self.selected else {
            return Vec::new();
        };
        self.changes
            .iter()
            .filter(|c| &c.repo == selected)
            .cloned()
            .collect()
    }

    fn ensure_collapsed(&mut self, repo: &str, cx: &App) {
        let Some(project) = self.project.clone() else {
            return;
        };
        if !self.collapsed.contains_key(repo) {
            let stored: Vec<String> =
                LocalStorage::get(cx, &collapsed_key(&project, repo)).unwrap_or_default();
            self.collapsed
                .insert(repo.to_string(), stored.into_iter().collect());
        }
    }

    /// Rebuilds the tree from the selected worktree's changes and the mode.
    fn relayout(&mut self, cx: &mut Context<Self>) {
        let repos: Vec<String> = self.selected.iter().cloned().collect();
        for repo in &repos {
            self.ensure_collapsed(repo, cx);
        }
        let mine = self.selected_changes();
        let laid = layout(&repos, &mine, self.mode);
        let expanded = expanded_keys(&laid.branches, &self.collapsed);
        self.branches = laid.branches;
        {
            let mut rows = self.rows.borrow_mut();
            rows.files = mine
                .iter()
                .flat_map(|c| {
                    Area::ALL
                        .into_iter()
                        .filter(|a| c.in_area(*a))
                        .map(|a| (c.key(a), c.clone()))
                })
                .collect();
            rows.counts = counts(&mine);
            rows.mode = Some(self.mode);
            rows.busy = self.busy > 0;
        }
        let revision = self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |model| {
                if laid.levels.is_empty() {
                    model.set_children(None, Vec::new());
                }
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
        self.phone.invalidate();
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
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<GitWorkspaceRefresh>(&GitWorkspaceRefreshParams {
                    force: true,
                    project_id: project,
                    repo: None,
                })
                .await;
            if let Err(e) = result {
                tracing::debug!("git.workspace.refresh: {e}");
            }
            let _ = this.update(cx, |this, cx| {
                this.git.update(cx, |g, cx| g.refresh(cx));
                this.fetch(true, cx)
            });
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

    fn execute(&mut self, op: Op, targets: Vec<model::Target>, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.busy += 1;
        self.rows.borrow_mut().busy = true;
        let client = self.hub.read(cx).workbench.clone();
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
                    failure = Some((
                        format!("{} failed for {}", op.label(), target.path),
                        ops::message(&e),
                    ));
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.busy -= 1;
                this.rows.borrow_mut().busy = this.busy > 0;
                if let Some((title, detail)) = failure {
                    this.fail(title, detail, cx);
                }
                this.fetch(true, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Stashes the changes of `area` in the selected worktree: all of them,
    /// or those at `paths`.
    fn stash(&mut self, area: Area, paths: Vec<String>, cx: &mut Context<Self>) {
        let (Some(project), Some(repo)) = (self.project.clone(), self.selected.clone()) else {
            return;
        };
        if self.busy > 0 {
            return;
        }
        self.busy += 1;
        self.rows.borrow_mut().busy = true;
        let client = self.hub.read(cx).workbench.clone();
        let params = GitStashCreateParams {
            area: match area {
                Area::Staged => GitStashCreateParamsArea::Staged,
                Area::Unstaged => GitStashCreateParamsArea::Unstaged,
            },
            paths: (!paths.is_empty()).then_some(paths),
            project_id: project,
            repo,
        };
        cx.spawn(async move |this, cx| {
            let result = client.request::<GitStashCreate>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.busy -= 1;
                this.rows.borrow_mut().busy = this.busy > 0;
                if let Err(e) = result {
                    this.fail("Could not stash the changes", ops::message(&e), cx);
                }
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
            TreeEvent::Activate(GitKey::File(repo, area, path))
            | TreeEvent::Secondary(GitKey::File(repo, area, path)) => {
                let diff = crate::git_diff::GitDiffTab {
                    repo: repo.clone(),
                    path: path.clone(),
                    staged: *area == Area::Staged,
                };
                self.hub.update(cx, |hub, cx| hub.open_git_diff(diff, cx));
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
        let count: u64 = self.repos(cx).iter().map(|r| r.change_count).sum();
        let multi = self.repos(cx).len() > 1;
        // Several repositories, not one with linked worktrees: that one has
        // the button on its own row.
        let back_to_base = (self.groups(cx).len() > 1).then(|| {
            IconButton::new(
                "git-all-back-to-base",
                IconName::ArrowRightLeft,
                "Back to base in all repositories",
            )
            .size(ControlSize::Medium)
            .disabled(!self.bulk_enabled(ops::Bulk::SwitchBase, cx))
            .on_click(cx.listener(|this, _, window, cx| this.confirm_switch_all(window, cx)))
            .into_any_element()
        });
        let this = cx.entity().downgrade();
        PanelHeader::new("Git changes")
            .count(count.to_string())
            .actions(
                back_to_base.into_iter().chain(
                    multi
                        .then(|| {
                            IconButton::new("git-all-repos", IconName::Ellipsis, "All repositories")
                                .size(ControlSize::Medium)
                                .on_click(move |e, _, cx| {
                                    let position = e.position();
                                    let _ = this.update(cx, |p, cx| {
                                        p.open_target_menu(Target::Bulk, position, cx)
                                    });
                                })
                                .into_any_element()
                        })
                        .into_iter()
                        .chain([IconButton::new(
                            "git-refresh",
                            IconName::RefreshCw,
                            "Refresh Git changes",
                        )
                        .size(ControlSize::Medium)
                        .disabled(self.project.is_none() || self.refreshing)
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                        .into_any_element()]),
                ),
            )
    }

    /// Search and the All, Changed and Attention scope.
    fn filter_bar(&self, counts: [usize; 3], cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        v_flex()
            .flex_none()
            .gap_1p5()
            .px_2()
            .pb_1p5()
            .child(SearchField::new(&self.search))
            .child(
                SegmentedControl::new("git-filter", "Show")
                    .chips()
                    .size(ControlSize::Small)
                    .options([
                        SegmentOption::new("all", format!("All {}", counts[0])),
                        SegmentOption::new("changed", format!("Changed {}", counts[1])),
                        SegmentOption::new("attention", format!("Attention {}", counts[2])),
                    ])
                    .selected(Some(self.filter.id()))
                    .on_select(move |id, _, cx| {
                        let filter = Filter::from_id(id.as_ref());
                        let _ = this.update(cx, |p, cx| p.set_filter(filter, cx));
                    }),
            )
            .into_any_element()
    }

    fn load_failed(error: &str, cx: &mut Context<Self>) -> EmptyState {
        EmptyState::new("Could not read changes", error.to_string())
            .icon(IconName::TriangleAlert)
            .action(
                Button::new("git-changes-retry", "Retry")
                    .icon(IconName::RefreshCw)
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(|this, _, _, cx| this.fetch(false, cx))),
            )
    }

    fn changes_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(error) = &self.load_error {
            return Self::load_failed(error, cx).into_any_element();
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
        if self.selected_changes().is_empty() {
            return div()
                .px_2()
                .py_1()
                .child(Label::new("Working tree clean.").color(TextColor::Muted))
                .into_any_element();
        }
        let handle = self.tree.read(cx).scroll_handle().clone();
        panel_scroll_body("git-scrollbar", &handle, self.tree.clone()).into_any_element()
    }

    /// Whose changes the section lists: the selected row may be scrolled or
    /// filtered away. The repository's name tells one `main` from another.
    fn changes_of(&self, repo: &GitRepo, cx: &App) -> AnyElement {
        let groups = self.groups(cx);
        let c = &cx.theme().colors;
        let name = (groups.len() > 1)
            .then(|| groups.iter().find(|g| g.key == repo.worktree_group))
            .flatten()
            .map(|group| group.name.clone());
        h_flex()
            .min_w_0()
            .gap_1()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .when_some(name, |el, name| {
                el.child(div().flex_none().max_w(rems(7.)).truncate().child(name))
                    .child(div().flex_none().child("/"))
            })
            .child(list::branch_name(
                repo,
                false,
                false,
                cx.theme().status(Tone::Warning).fg,
                c.text.default,
            ))
            .into_any_element()
    }

    /// The mode toggle and the stash count of the Changes header.
    fn changes_actions(&self, repo: &GitRepo, cx: &mut Context<Self>) -> AnyElement {
        let (icon, name) = match self.mode {
            ViewMode::Tree => (IconName::List, "Show as list"),
            ViewMode::Flat => (IconName::FolderTree, "Show as tree"),
        };
        let this = cx.entity().downgrade();
        let stashes = repo.stash_count;
        let busy = ops_busy(repo, &self.facts(cx));
        let repo_c = repo.clone();
        h_flex()
            .gap_0p5()
            .when(stashes > 0, |row| {
                let this = this.clone();
                row.child(
                    div()
                        .id("git-stashes-wrap")
                        .tooltip(Tooltip::text(format!(
                            "{stashes} {} in {} (shared by all worktrees). Open stashes",
                            if stashes == 1 { "stash" } else { "stashes" },
                            repo.name
                        )))
                        .child(
                            Button::new("git-stashes", stashes.to_string())
                                .icon(IconName::Archive)
                                .size(ControlSize::Compact)
                                .style(ButtonStyle::Ghost)
                                .disabled(busy)
                                .on_click(move |_, window, cx| {
                                    let repo = repo_c.clone();
                                    let _ =
                                        this.update(cx, |p, cx| p.open_stashes(&repo, window, cx));
                                }),
                        ),
                )
            })
            .child(
                IconButton::new("git-view-mode", icon, name)
                    .size(ControlSize::Medium)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mode = this.mode.toggled();
                        this.set_mode(mode, cx)
                    })),
            )
            .into_any_element()
    }

    fn sections(
        &mut self,
        repos: &[GitRepo],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let facts = self.facts(cx);
        let selected = self.selected_repo(cx);
        let shown = self.shown(&facts, cx);
        let forced = self.forced_open(cx);
        let rows = nav_rows(&shown, |k| self.is_open(k, forced)).len();
        let rem = f32::from(window.rem_size());
        let list = self.repo_list(&shown, &facts, window, cx);
        // The card goes with its row: below other branches only, it would
        // seem to belong to one of them.
        let card = selected
            .as_ref()
            .filter(|repo| {
                let mut listed = shown.iter().flat_map(|s| &s.repos);
                listed.any(|r| r.relative_path == repo.relative_path)
            })
            .and_then(|repo| self.selected_pr_card(repo, cx));
        let card_px = if card.is_some() { self.card_px } else { 0. };
        let mut sections = PanelSections::new("git-sections", self.layout.clone()).section(
            Section::new("list", "Repositories")
                .headerless()
                .fit_content()
                .min_height(3.5 + card_px / rem)
                .auto_max_share(if card.is_some() { 0.6 } else { 0.5 })
                .content_height(Self::list_rems(rows) * rem + card_px)
                .body(v_flex().size_full().child(list).children(card)),
        );
        if let Some(repo) = selected {
            let mine = self.selected_changes();
            let staged = mine.iter().filter(|c| c.staged).count();
            let mut changes = Section::new("changes", "Changes");
            if let Some(meta) = changes_meta(self.loaded, mine.len(), staged) {
                changes = changes.count(meta);
            }
            if repos.len() > 1 {
                changes = changes.header_extra(self.changes_of(&repo, cx));
            }
            sections = sections.section(
                changes
                    .min_height(6.)
                    .actions(self.changes_actions(&repo, cx))
                    .body(self.changes_body(cx)),
            );
        }
        let this = cx.entity().downgrade();
        sections
            .on_change(move |layout, _, cx| {
                let _ = this.update(cx, |p, cx| {
                    p.layout = layout;
                    p.save_layout(cx);
                    p.reveal_selected(cx);
                    cx.notify();
                });
            })
            .into_any_element()
    }

    /// What the panel shows while it has no repository to show.
    fn no_repositories(&self, cx: &App) -> Option<AnyElement> {
        if self.hub.read(cx).selected_project(cx).is_none() {
            return Some(
                EmptyState::new(
                    "No project selected.",
                    "Use the projects button in the title bar to get started.",
                )
                .into_any_element(),
            );
        }
        let (loaded, is_repo) = self
            .git
            .read(cx)
            .snapshot()
            .map_or((false, false), |s| (s.loaded, s.project_is_repo));
        let repos = self.repos(cx).len();
        if repos > 0 {
            return None;
        }
        Some(if not_a_repository(loaded, is_repo, repos) {
            EmptyState::new(
                "Not a Git repository",
                "This project's folder has no repository.",
            )
            .icon(IconName::GitBranch)
            .into_any_element()
        } else {
            h_flex()
                .flex_1()
                .justify_center()
                .items_center()
                .gap_2()
                .child(Spinner::new())
                .child(Label::new("Loading Git repositories…").color(TextColor::Muted))
                .into_any_element()
        })
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(instead) = self.no_repositories(cx) {
            return instead;
        }
        let repos = self.repos(cx);
        self.sections(&repos, window, cx)
    }

    /// A context menu popup at `position`; any choice or a click outside
    /// closes it.
    fn menu_popup(
        &self,
        id: &'static str,
        entries: Vec<MenuEntry>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        deferred(
            anchored().position(position).snap_to_window().child(
                div()
                    .track_focus(&self.menu_focus)
                    .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                        this.close_menus(cx);
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.close_menus(cx);
                    }))
                    .child(ContextMenu::new(id, entries).on_dismiss(move |_, cx| {
                        let _ = this.update(cx, |p, cx| p.close_menus(cx));
                    })),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn close_menus(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.repo_menu = None;
        cx.notify();
    }

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some((entries, position)) = self.target_menu(cx) {
            return Some(self.menu_popup("git-repo-menu", entries, position, cx));
        }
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
            // These act on the computer the client runs on, not on the phone.
            if nerve_ui::phone::touch_sizes()
                && matches!(
                    kind,
                    MenuKind::OpenWithDefault | MenuKind::ShowInFileManager
                )
            {
                continue;
            }
            let keys = keys.clone();
            let paths = paths.clone();
            let directory = directory.clone();
            let panel = panel.clone();
            let entries = entries.clone();
            let first = paths.first().map(|(p, _)| format!("{directory}/{p}"));
            let hub = self.hub.clone();
            let handler = move |window: &mut Window, cx: &mut App| match kind {
                MenuKind::OpenDiff => {
                    if let Some(GitKey::File(repo, area, path)) = keys.first() {
                        let diff = crate::git_diff::GitDiffTab {
                            repo: repo.clone(),
                            path: path.clone(),
                            staged: *area == Area::Staged,
                        };
                        hub.update(cx, |hub, cx| hub.open_git_diff(diff, cx));
                    }
                }
                MenuKind::OpenFile => {
                    if let Some(path) = &first {
                        crate::files::open::open_path(path, None, cx);
                    }
                }
                MenuKind::Stage | MenuKind::Unstage | MenuKind::Discard => {
                    let op = match kind {
                        MenuKind::Stage => Op::Stage,
                        MenuKind::Unstage => Op::Unstage,
                        _ => Op::Discard,
                    };
                    let keys = keys.clone();
                    let _ = panel.update(cx, |p, cx| p.request(op, keys, window, cx));
                }
                MenuKind::Stash => {
                    let Some(area) = keys.first().and_then(|k| k.area()) else {
                        return;
                    };
                    let whole = matches!(keys.first(), Some(GitKey::Section(..)));
                    let paths: Vec<String> = if whole {
                        Vec::new()
                    } else {
                        entries
                            .iter()
                            .filter(|e| e.area == area)
                            .map(|e| e.path.clone())
                            .collect()
                    };
                    let _ = panel.update(cx, |p, cx| p.stash(area, paths, cx));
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
                MenuKind::OpenDiff => IconName::Diff,
                MenuKind::OpenFile => IconName::FileText,
                MenuKind::Stage => IconName::Plus,
                MenuKind::Unstage => IconName::Minus,
                MenuKind::Discard => IconName::Undo2,
                MenuKind::Stash => IconName::Archive,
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
        while matches!(menu.last(), Some(MenuEntry::Separator)) {
            menu.pop();
        }
        if menu.is_empty() {
            return None;
        }
        Some(self.menu_popup("git-changes-menu", menu, position, cx))
    }
}

/// Another operation is running in the repository.
fn ops_busy(repo: &GitRepo, facts: &Facts) -> bool {
    repos::running_operation(&facts.activities, &repo.relative_path).is_some()
}

impl Panel for GitPanel {
    const ID: &'static str = "git";
    const ICON: IconName = IconName::GitBranch;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Git Changes".into()
    }

    fn count(&self, cx: &App) -> Option<SharedString> {
        let count: u64 = self.repos(cx).iter().map(|r| r.change_count).sum();
        Some(count.to_string().into())
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        self.sync_interests(cx);
    }
}

impl Render for GitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if (self.menu.is_some() || self.repo_menu.is_some())
            && !self.menu_focus.contains_focused(window, cx)
        {
            window.focus(&self.menu_focus, cx);
        }
        let counts = {
            let facts = self.facts(cx);
            filter_counts(&self.repos(cx), &facts)
        };
        let show_filter = self.repos(cx).len() > 1;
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
            .map(|el| {
                if nerve_ui::phone::touch_sizes() {
                    return el.child(self.phone_body(window, cx));
                }
                el.child(self.header(cx))
                    .when(show_filter, |el| el.child(self.filter_bar(counts, cx)))
                    .child(div().flex_1().min_h_0().child(self.body(window, cx)))
            })
            .children(self.menu_overlay(cx))
            .child(self.pr_menu.clone())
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
            .size(ControlSize::Compact)
            .disabled(busy)
            .when(on_hover, |b| b.visible_on_hover("git-row"))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let keys = vec![key.clone()];
                let _ = panel.update(cx, |p, cx| p.request(op, keys, window, cx));
            })
            .into_any_element()
    })
    .collect::<Vec<_>>()
    .into_iter()
    .chain(all.then(|| {
        let panel = panel.clone();
        IconButton::new(
            ElementId::Name(format!("git-stash-{key:?}").into()),
            IconName::Archive,
            format!("Stash all {} changes", area.id()),
        )
        .size(ControlSize::Compact)
        .disabled(busy)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let _ = panel.update(cx, |p, cx| p.stash(area, Vec::new(), cx));
        })
        .into_any_element()
    }))
    .collect()
}
