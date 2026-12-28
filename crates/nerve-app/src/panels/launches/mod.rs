//! The Launches panel: the project's saved launches as a tree of folders
//! (reorderable by drag and Alt+arrows, persisted through the daemon), each
//! with its latest run's status, and the runs that belong to no saved launch
//! under it. A port of the web's `LaunchesPanel.svelte`,
//! `LaunchDefinitionTree.svelte` and `LaunchRunRow.svelte`. Decisions live in
//! [`crate::launches`] (tree, projection, menus); the data in the hub's
//! launches model.
//!
//! Not ported: the web's wide layout that shows the selected run's output
//! next to the list (output opens in a centre tab here), and dragging a
//! launch into the composer as a mention.

mod dialogs;
pub mod status_icon;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, Entity, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyBinding, ParentElement, Pixels, Point, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, actions,
    anchored, deferred, div, prelude::FluentBuilder,
};
use nerve_ui::components::tree::{
    DropEffect, NodeSpec, ReorderConfig, ReorderZone, RowKind, TreeEvent, TreeRow, TreeView,
};
use nerve_ui::phone::dense_row_height;
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_MONO, ROW_HEIGHT};

use self::dialogs::{DefinitionDialog, DefinitionMode, FolderDialog, FolderMode};
use self::status_icon::StatusIcon;
use crate::actions::Dismiss;
use crate::hub::Hub;
use crate::launches::menu::{
    self, Action, Capabilities, Item, MoveMenu, StepMenu, bulk_menu, definition_menu,
    empty_area_menu, entry_view, folder_menu, move_menu, run_menu,
};
use crate::launches::projection::{
    DefinitionEntry, RunEntry, port_conflict_description, project_launch_panel, run_label,
    run_time_label, status_title,
};
use crate::launches::tree::{
    DropZone, TreeNode, build_launch_tree, flatten_launch_tree, folder_subtree_ids,
    launch_folder_options, launch_step_target, plan_launch_moves, siblings_of,
};
use crate::launches::types::{EntryKind, EntryRef, LaunchStatus};
use crate::launches::{LaunchModel, tree::MovePlan};
use crate::notifications::Level;
use crate::sections_storage;
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;

actions!(
    launches_panel,
    [
        /// Rename the selected folder.
        RenameSelectedFolder,
        /// Delete the selected launches, or the selected empty folder.
        DeleteSelection,
    ]
);

/// Binds the panel's keys. Call once at startup, next to the tree's.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("LaunchesPanel && !editing");
    cx.bind_keys([
        KeyBinding::new("f2", RenameSelectedFolder, ctx),
        KeyBinding::new("delete", DeleteSelection, ctx),
    ]);
}

const PANEL_ID: &str = "launches";
/// Smallest height of the launch list, in rems: a few rows, or the empty state.
const LIST_MIN_REMS: f32 = 6.;
const EMPTY_LIST_MIN_REMS: f32 = 13.;

/// What a tree row draws.
enum Row {
    Folder { label: String, active: usize },
    Definition(Box<DefinitionEntry>),
}

/// What the rows and the reorder rules read, shared with their closures.
#[derive(Default)]
struct Shared {
    nodes: Vec<TreeNode>,
    rows: HashMap<EntryRef, Row>,
    runs: HashMap<String, RunEntry>,
    caps: Capabilities,
    /// The definition id or run id of the open output, for the row highlight.
    active_key: Option<String>,
}

type SharedRef = Rc<RefCell<Shared>>;

struct Menu {
    items: Vec<Item>,
    position: Point<Pixels>,
}

pub struct LaunchesPanel {
    hub: Entity<Hub>,
    model: Entity<LaunchModel>,
    tree: Entity<TreeView<EntryRef>>,
    runs: Entity<TreeView<String>>,
    shared: SharedRef,
    project: Option<String>,
    /// Folders the user closed (they start open); this session only, as on the web.
    collapsed: HashSet<String>,
    /// The catalog revision the tree shows: moves are planned against it.
    revision: Option<String>,
    /// The tree revision `collapsed` is in step with.
    seen_revision: u64,
    /// Collapsed state and sizes of the sections, per project.
    layout: SectionsLayout,
    refreshing: bool,
    /// A port conflict the panel is about to ask about.
    asking: bool,
    /// The catalog error already sent to the header notifications.
    reported_error: Option<String>,
    menu: Option<Menu>,
    menu_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl LaunchesPanel {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).launches.clone();
        let shared: SharedRef = Rc::default();
        let panel = cx.weak_entity();
        let tree = cx.new(|cx| {
            let row_shared = shared.clone();
            let row_panel = panel.clone();
            let rule_shared = shared.clone();
            TreeView::new(
                "launches-tree",
                move |row, _state, _window, cx| render_row(row, &row_shared, &row_panel, cx),
                cx,
            )
            // Folders show open and closed in their icon.
            .disclosure(false)
            .reorder(
                ReorderConfig::new(move |sources, target, zone| {
                    let shared = rule_shared.borrow();
                    shared.caps.manage
                        && plan_launch_moves(&shared.nodes, sources, target, drop_zone(zone))
                            .is_some_and(|plan| !plan.noop)
                })
                // Anyone can drag a definition into the composer; only
                // managers can move it within the tree (the rule above).
                .can_drag(|_| true),
            )
            .bottom_padding(PANEL_BODY_BOTTOM_PADDING)
        });
        let runs = cx.new(|cx| {
            let row_shared = shared.clone();
            let row_panel = panel.clone();
            TreeView::new(
                "launch-runs-tree",
                move |row, _state, _window, cx| render_run_row(row, &row_shared, &row_panel, cx),
                cx,
            )
            .disclosure(false)
            .indent_guides(false)
            .sticky_ancestors(false)
            .can_drop(|_, _| DropEffect::None)
            .bottom_padding(PANEL_BODY_BOTTOM_PADDING)
        });
        let subscriptions = vec![
            cx.observe(&hub.read(cx).index.clone(), |this, _, cx| this.sync(cx)),
            cx.observe(&model, |this, _, cx| this.sync(cx)),
            cx.observe(&tree, |this, _, cx| this.sync_expansion(cx)),
            cx.subscribe(&tree, |this, _, event: &TreeEvent<EntryRef>, cx| {
                this.on_tree_event(event, cx)
            }),
            cx.subscribe(&runs, |this, _, event: &TreeEvent<String>, cx| {
                this.on_run_event(event, cx)
            }),
        ];
        let mut this = Self {
            hub,
            model,
            tree,
            runs,
            shared,
            project: None,
            collapsed: HashSet::new(),
            revision: None,
            seen_revision: 0,
            layout: SectionsLayout::default(),
            refreshing: false,
            asking: false,
            reported_error: None,
            menu: None,
            menu_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    // ---------- data ----------

    /// Sends the catalog error (once per distinct text) and a failed action's
    /// notice to the header notifications.
    fn report_errors(&mut self, project: Option<&str>, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let error = project
            .and_then(|p| model.catalog_error(p))
            .map(str::to_string);
        let notice = model.notice().map(str::to_string);
        if error != self.reported_error {
            if let Some(error) = &error {
                self.hub.update(cx, |s, cx| {
                    s.notify(Level::Error, "Could not load launches", error.clone(), cx)
                });
            }
            self.reported_error = error;
        }
        if let Some(notice) = notice {
            self.hub.update(cx, |s, cx| {
                s.notify(Level::Error, "Launch action failed", notice, cx)
            });
            self.model.update(cx, |m, cx| m.dismiss_notice(cx));
        }
    }

    /// Rebuilds both trees from the model.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let project = self.hub.read(cx).selected_project(cx).map(str::to_string);
        self.report_errors(project.as_deref(), cx);
        if project != self.project {
            self.project = project.clone();
            self.collapsed.clear();
            self.menu = None;
            self.layout = project
                .as_deref()
                .map(|p| sections_storage::load(cx, PANEL_ID, p))
                .unwrap_or_default();
        }
        let model = self.model.read(cx);
        let (definitions, folders, launches, authoritative, blocked, revision) = match &project {
            Some(p) => (
                model.definitions(p),
                model.folders(p),
                model.project_launches(p),
                model.catalog_authoritative(p),
                model.configuration_issue(p).is_some(),
                model.catalog(p).map(|c| c.revision.clone()),
            ),
            None => Default::default(),
        };
        let active_key = model
            .active_launch()
            .and_then(|id| model.launch(id))
            .map(|l| l.definition_id.clone().unwrap_or_else(|| l.id.clone()));
        let available = project.is_some();
        let caps = Capabilities {
            start: available,
            cancel: available,
            restart: available,
            remove: available,
            logs: available,
            copy: true,
            manage: available && authoritative && !blocked,
        };
        let projection = project_launch_panel(&definitions, &launches, authoritative);
        // Like the web, a project's blocked file hides its launches.
        let (entries, runs) = if blocked {
            (Vec::new(), projection.runs)
        } else {
            (projection.definitions, projection.runs)
        };
        let nodes = build_launch_tree(&if blocked { Vec::new() } else { folders }, &entries);
        self.revision = revision;
        {
            let mut shared = self.shared.borrow_mut();
            shared.rows = rows_of(&nodes);
            shared.runs = runs.iter().map(|r| (r.run.id.clone(), r.clone())).collect();
            shared.nodes = nodes;
            shared.caps = caps;
            shared.active_key = active_key;
        }
        self.relayout(&runs, cx);
        cx.notify();
    }

    fn relayout(&mut self, runs: &[RunEntry], cx: &mut Context<Self>) {
        let shared = self.shared.borrow();
        let folders: Vec<EntryRef> = shared
            .rows
            .iter()
            .filter(|(k, _)| k.kind == EntryKind::Folder)
            .map(|(k, _)| k.clone())
            .collect();
        self.collapsed
            .retain(|id| folders.iter().any(|f| &f.id == id));
        let expanded: Vec<EntryRef> = folders
            .into_iter()
            .filter(|f| !self.collapsed.contains(&f.id))
            .collect();
        fn spec(node: &TreeNode) -> NodeSpec<EntryRef> {
            match node {
                TreeNode::Folder { folder, .. } => {
                    NodeSpec::branch(node.entry_ref(), folder.label.as_str())
                }
                TreeNode::Definition { entry, .. } => NodeSpec::leaf(
                    node.entry_ref(),
                    crate::launches::projection::definition_label(&entry.definition).text,
                ),
            }
        }
        let nodes = &shared.nodes;
        let revision = self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |model| {
                // Twice, so that a moved folder finds its new parent.
                for _ in 0..2 {
                    model.set_children(None, nodes.iter().map(spec).collect());
                    for node in flatten_launch_tree(nodes) {
                        if let TreeNode::Folder { children, .. } = node {
                            model.set_children(
                                Some(&node.entry_ref()),
                                children.iter().map(spec).collect(),
                            );
                        }
                    }
                }
                model.set_expanded(expanded);
                model.revision()
            })
        });
        self.seen_revision = revision;
        self.runs.update(cx, |tree, cx| {
            tree.update_model(cx, |model| {
                model.set_children(
                    None,
                    runs.iter()
                        .map(|r| NodeSpec::leaf(r.run.id.clone(), run_label(&r.run).text))
                        .collect(),
                );
            })
        });
    }

    /// Remembers the folders the user opened or closed.
    fn sync_expansion(&mut self, cx: &mut Context<Self>) {
        let tree = self.tree.read(cx);
        let revision = tree.model().revision();
        if revision == self.seen_revision {
            return;
        }
        self.seen_revision = revision;
        let model = tree.model();
        let shared = self.shared.borrow();
        self.collapsed = shared
            .rows
            .keys()
            .filter(|k| k.kind == EntryKind::Folder && !model.is_expanded(k))
            .map(|k| k.id.clone())
            .collect();
        // The list section fits its rows.
        cx.notify();
    }

    fn project_directory(&self, cx: &App) -> String {
        let hub = self.hub.read(cx);
        self.project
            .as_deref()
            .and_then(|p| hub.project(p, cx))
            .map(|p| p.directory.clone())
            .unwrap_or_default()
    }

    fn caps(&self) -> Capabilities {
        self.shared.borrow().caps
    }

    // ---------- actions ----------

    fn open_output(&mut self, launch_id: &str, cx: &mut Context<Self>) {
        if !self.caps().logs {
            return;
        }
        self.hub
            .update(cx, |hub, cx| hub.open_launch_output(launch_id, cx));
    }

    fn definition(&self, id: &str, cx: &App) -> Option<crate::launches::types::LaunchDefinition> {
        let project = self.project.as_deref()?;
        self.model
            .read(cx)
            .definitions(project)
            .into_iter()
            .find(|d| d.id == id)
    }

    fn confirm(
        &self,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        confirm_label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_confirm: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let panel = cx.weak_entity();
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(description.into()),
                confirm_label: confirm_label.into(),
                destructive: true,
            },
            move |_, cx| {
                let _ = panel.update(cx, |this, cx| on_confirm(this, cx));
            },
            window,
            cx,
        );
    }

    fn open_definition_dialog(
        &mut self,
        mode: DefinitionMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folders = launch_folder_options(&self.shared.borrow().nodes, None);
        let cwd = self.project_directory(cx);
        DefinitionDialog::open(self.model.clone(), mode, folders, cwd, window, cx);
    }

    fn open_folder_dialog(
        &mut self,
        mode: FolderMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folders = launch_folder_options(&self.shared.borrow().nodes, None);
        FolderDialog::open(self.model.clone(), mode, folders, window, cx);
    }

    fn submit_move(&mut self, plan: Option<MovePlan>, cx: &mut Context<Self>) {
        let Some(plan) = plan.filter(|p| !p.noop) else {
            return;
        };
        if !self.caps().manage {
            return;
        }
        if let Some(destination) = &plan.destination_folder_id {
            self.collapsed.remove(destination);
        }
        let revision = self.revision.clone();
        self.model
            .update(cx, |model, cx| model.move_entries(plan, revision, cx))
            .detach();
    }

    fn move_to(&mut self, entries: &[EntryRef], folder: Option<&str>, cx: &mut Context<Self>) {
        let target = folder.map(EntryRef::folder);
        let plan = plan_launch_moves(
            &self.shared.borrow().nodes,
            entries,
            target.as_ref(),
            DropZone::Inside,
        );
        self.submit_move(plan, cx);
    }

    fn delete_definitions(
        &mut self,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let many = ids.len() > 1;
        self.confirm(
            if many {
                format!("Delete {} saved launches?", ids.len())
            } else {
                "Delete saved launch?".to_string()
            },
            if many {
                "The saved definitions are removed. Existing run history and logs are retained."
            } else {
                "The saved definition is removed. Existing run history and logs are retained."
            },
            "Delete",
            window,
            cx,
            move |this, cx| {
                this.model
                    .update(cx, |model, cx| model.delete_definitions(ids.clone(), cx))
                    .detach();
            },
        );
    }

    fn delete_folder(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            "Delete empty folder?",
            "Only the empty folder is removed. Launch configurations are never deleted with it.",
            "Delete folder",
            window,
            cx,
            move |this, cx| {
                this.model
                    .update(cx, |model, cx| model.delete_folder(id.clone(), cx))
                    .detach();
            },
        );
    }

    fn rename_folder(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shared = self.shared.borrow();
        let Some(Row::Folder { label, .. }) = shared.rows.get(&EntryRef::folder(id)) else {
            return;
        };
        let label = label.clone();
        let parent = shared.rows.get(&EntryRef::folder(id)).and_then(|_| {
            flatten_launch_tree(&shared.nodes)
                .into_iter()
                .find(|n| n.id() == id && n.kind() == EntryKind::Folder)
                .and_then(|n| n.parent_id().map(str::to_string))
        });
        let siblings: Vec<String> = siblings_of(&shared.nodes, parent.as_deref())
            .iter()
            .filter_map(|node| match node {
                TreeNode::Folder { folder, .. } if folder.id != id => Some(folder.label.clone()),
                _ => None,
            })
            .collect();
        drop(shared);
        self.open_folder_dialog(
            FolderMode::Rename {
                folder_id: id.to_string(),
                label,
                siblings,
            },
            window,
            cx,
        );
    }

    /// Runs a menu item, a row button or a key.
    fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        match action {
            Action::OpenLogs(id) => self.open_output(&id, cx),
            Action::CleanUpRuns(ids) => {
                let n = ids.len();
                self.confirm(
                    "Clean up old launch runs?",
                    format!(
                        "This removes {n} old finished {} and their captured logs. The latest run is retained.",
                        if n == 1 { "run" } else { "runs" }
                    ),
                    "Clean up",
                    window,
                    cx,
                    move |this, cx| {
                        this.model
                            .update(cx, |model, cx| model.cleanup_runs(ids.clone(), cx))
                            .detach();
                    },
                );
            }
            Action::Run(ids) => {
                for id in ids {
                    if let Some(definition) = self.definition(&id, cx) {
                        self.model
                            .update(cx, |model, cx| model.start_definition(definition, None, cx))
                            .detach();
                    }
                }
            }
            Action::Restart(ids) => {
                for id in ids {
                    self.model
                        .update(cx, |model, cx| model.restart_launch(id, cx))
                        .detach();
                }
            }
            Action::Stop(ids) => {
                for id in ids {
                    self.model
                        .update(cx, |model, cx| model.cancel_launch(id, false, cx))
                        .detach();
                }
            }
            // A run stuck stopping was already asked once: kill it at once.
            Action::ForceKill(id) => self
                .model
                .update(cx, |model, cx| model.cancel_launch(id, true, cx))
                .detach(),
            Action::Edit(id) => {
                if let Some(definition) = self.definition(&id, cx) {
                    self.open_definition_dialog(DefinitionMode::Edit(definition), window, cx);
                }
            }
            Action::Duplicate(id) => {
                if let Some(definition) = self.definition(&id, cx) {
                    self.open_definition_dialog(DefinitionMode::Duplicate(definition), window, cx);
                }
            }
            Action::Delete(ids) => self.delete_definitions(ids, window, cx),
            Action::Copy(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Action::MoveTo(entries, folder) => self.move_to(&entries, folder.as_deref(), cx),
            Action::Step(entry, step) => {
                let plan = {
                    let shared = self.shared.borrow();
                    launch_step_target(&shared.nodes, &entry, step == menu::Step::Up).and_then(
                        |(target, zone)| {
                            plan_launch_moves(
                                &shared.nodes,
                                std::slice::from_ref(&entry),
                                Some(&target),
                                zone,
                            )
                        },
                    )
                };
                self.submit_move(plan, cx);
            }
            Action::NewLaunch(parent) => {
                self.open_definition_dialog(
                    DefinitionMode::Create {
                        parent_folder_id: parent,
                    },
                    window,
                    cx,
                );
            }
            Action::NewFolder(parent) => self.open_folder_dialog(
                FolderMode::Create {
                    parent_folder_id: parent,
                },
                window,
                cx,
            ),
            Action::RenameFolder(id) => self.rename_folder(&id, window, cx),
            Action::DeleteFolder(id) => self.delete_folder(id, window, cx),
            Action::RemoveRun(id) => self
                .model
                .update(cx, |model, cx| model.remove_launch(id, cx))
                .detach(),
            Action::SaveRunAsLaunch(id) => {
                if let Some(run) = self.model.read(cx).launch(&id).cloned() {
                    let project_cwd = self.project_directory(cx);
                    self.open_definition_dialog(
                        DefinitionMode::SaveRun { run, project_cwd },
                        window,
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    fn prune(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm(
            "Prune launch history",
            "This removes completed ad-hoc launch runs and their captured logs. Saved launches are retained.",
            "Prune",
            window,
            cx,
            |this, cx| {
                this.model
                    .update(cx, |model, cx| model.prune_launches(cx))
                    .detach();
            },
        );
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let task = self.model.update(cx, |model, cx| model.refresh_all(cx));
        cx.spawn(async move |this, cx| {
            let _ = task.await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks about a port conflict the model found; the answer is a new start.
    fn ask_about_conflict(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        let pending = self
            .project
            .as_deref()
            .is_some_and(|p| self.model.read(cx).port_conflict(p).is_some());
        if !pending {
            return;
        }
        self.asking = true;
        let model = self.model.clone();
        let panel = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let conflict = model.update(cx, |model, cx| model.take_port_conflict(cx));
            let _ = panel.update(cx, |this, _| this.asking = false);
            let Some(conflict) = conflict else {
                return;
            };
            let description = port_conflict_description(&conflict);
            ConfirmDialog::open(
                Confirm {
                    title: "Port already in use".into(),
                    description: Some(description.into()),
                    confirm_label: "Terminate and run".into(),
                    destructive: true,
                },
                move |_, cx| {
                    let (definition, listeners) =
                        (conflict.definition.clone(), conflict.listeners.clone());
                    model.update(cx, |model, cx| {
                        model
                            .start_definition(definition, Some(listeners), cx)
                            .detach()
                    });
                },
                window,
                cx,
            );
        });
    }

    // ---------- events ----------

    fn selected_entries(&self, cx: &App) -> Vec<EntryRef> {
        self.tree.read(cx).model().selected_keys()
    }

    fn on_tree_event(&mut self, event: &TreeEvent<EntryRef>, cx: &mut Context<Self>) {
        match event {
            TreeEvent::Activate(key) if key.kind == EntryKind::Definition => {
                let latest = match self.shared.borrow().rows.get(key) {
                    Some(Row::Definition(entry)) => entry.latest_run.as_ref().map(|r| r.id.clone()),
                    _ => None,
                };
                if let Some(id) = latest {
                    self.open_output(&id, cx);
                }
            }
            TreeEvent::ContextMenu {
                target,
                selection,
                position,
            } => {
                let targets: Vec<EntryRef> = match target {
                    Some(t) if selection.len() > 1 && selection.contains(t) => selection.clone(),
                    Some(t) => vec![t.clone()],
                    None => Vec::new(),
                };
                let items = self.menu_items(&targets);
                if !items.is_empty() {
                    self.menu = Some(Menu {
                        items,
                        position: *position,
                    });
                    cx.notify();
                }
            }
            TreeEvent::Reorder {
                sources,
                target,
                zone,
            } => {
                let plan = plan_launch_moves(
                    &self.shared.borrow().nodes,
                    sources,
                    target.as_ref(),
                    drop_zone(*zone),
                );
                self.submit_move(plan, cx);
            }
            _ => {}
        }
    }

    fn on_run_event(&mut self, event: &TreeEvent<String>, cx: &mut Context<Self>) {
        match event {
            TreeEvent::Activate(id) => self.open_output(id, cx),
            TreeEvent::ContextMenu {
                target: Some(id), ..
            } if self.shared.borrow().runs.contains_key(id) => {
                let position = match event {
                    TreeEvent::ContextMenu { position, .. } => *position,
                    _ => return,
                };
                let items = {
                    let shared = self.shared.borrow();
                    run_menu(&shared.runs[id], &shared.caps)
                };
                self.menu = Some(Menu { items, position });
                cx.notify();
            }
            _ => {}
        }
    }

    /// The context menu for `targets` (none: the empty space).
    fn menu_items(&self, targets: &[EntryRef]) -> Vec<Item> {
        let shared = self.shared.borrow();
        let caps = &shared.caps;
        if targets.is_empty() {
            return if caps.manage {
                empty_area_menu(caps)
            } else {
                Vec::new()
            };
        }
        // Folders in a selection travel with their contents.
        let unreachable: HashSet<String> = targets
            .iter()
            .filter(|t| t.kind == EntryKind::Folder)
            .flat_map(|t| folder_subtree_ids(&shared.nodes, &t.id))
            .collect();
        let folders: Vec<_> = launch_folder_options(&shared.nodes, None)
            .into_iter()
            .filter(|o| !unreachable.contains(&o.id))
            .collect();
        let parents: HashSet<Option<String>> = flatten_launch_tree(&shared.nodes)
            .into_iter()
            .filter(|n| targets.contains(&n.entry_ref()))
            .map(|n| n.parent_id().map(str::to_string))
            .collect();
        let single = (targets.len() == 1).then(|| targets[0].clone());
        let moves = MoveMenu {
            disabled: !caps.manage,
            entries: targets.to_vec(),
            folders: &folders,
            current_folder: (parents.len() == 1).then(|| parents.into_iter().next().flatten()),
            step: single.as_ref().map(|entry| StepMenu {
                entry: entry.clone(),
                up: launch_step_target(&shared.nodes, entry, true).is_some(),
                down: launch_step_target(&shared.nodes, entry, false).is_some(),
            }),
        };
        if targets.len() > 1 {
            let entries: Vec<&DefinitionEntry> = targets
                .iter()
                .filter_map(|t| match shared.rows.get(t) {
                    Some(Row::Definition(entry)) => Some(entry.as_ref()),
                    _ => None,
                })
                .collect();
            let mut items = bulk_menu(&entries, caps);
            if !items.is_empty() {
                items.push(Item::Separator);
            }
            items.extend(move_menu(&moves));
            return items;
        }
        match shared.rows.get(&targets[0]) {
            Some(Row::Folder { .. }) => {
                let empty = flatten_launch_tree(&shared.nodes)
                    .into_iter()
                    .find(|n| n.entry_ref() == targets[0])
                    .is_some_and(|n| n.children().is_empty());
                folder_menu(&targets[0].id, empty, caps, &moves)
            }
            Some(Row::Definition(entry)) => {
                let mut items = definition_menu(entry, caps);
                items.push(Item::Separator);
                items.extend(move_menu(&moves));
                items
            }
            None => Vec::new(),
        }
    }

    // ---------- rendering ----------

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let project = self.project.as_deref();
        let model = self.model.read(cx);
        let blocked = project.is_some_and(|p| model.configuration_issue(p).is_some());
        let loading = project.is_some_and(|p| model.catalog_loading(p));
        let manage = self.caps().manage;
        let count = self
            .shared
            .borrow()
            .rows
            .values()
            .filter(|r| matches!(r, Row::Definition(_)))
            .count();
        let mut actions: Vec<AnyElement> = Vec::new();
        if project.is_some() {
            actions.push(
                IconButton::new(
                    "launches-refresh",
                    IconName::RefreshCw,
                    "Reload launch configurations from disk",
                )
                .size(ControlSize::Medium)
                .disabled(self.refreshing || loading)
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                .into_any_element(),
            );
            if !blocked {
                actions.push(
                    IconButton::new("launches-new-folder", IconName::FolderPlus, "New folder")
                        .size(ControlSize::Medium)
                        .disabled(!manage)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.perform(Action::NewFolder(None), window, cx)
                        }))
                        .into_any_element(),
                );
                actions.push(
                    IconButton::new(
                        "launches-new-launch",
                        IconName::Plus,
                        "New launch configuration",
                    )
                    .size(ControlSize::Medium)
                    .disabled(!manage)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.perform(Action::NewLaunch(None), window, cx)
                    }))
                    .into_any_element(),
                );
            }
        }
        PanelHeader::new("Launches")
            .when(project.is_some(), |h| h.count(count.to_string()))
            .actions(actions)
    }

    /// The state notices under the header: no project, or a configuration
    /// that blocks the panel (with its actions). Errors go to `Hub::notify`.
    fn banners(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut banners = Vec::new();
        let Some(project) = self.project.as_deref() else {
            banners.push(strip(
                Tone::Neutral,
                div().child("Select a project to manage its launches."),
                cx,
            ));
            return banners;
        };
        let model = self.model.read(cx);
        if let Some(issue) = model.configuration_issue(project).cloned() {
            let resolving = model.resolving();
            let path = issue.path.clone();
            let reset = issue.classification == "corrupted" && issue.reset_offered;
            let (reload_issue, reset_issue) = (issue.clone(), issue.clone());
            banners.push(strip(
                Tone::Warning,
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Launch definitions can't be loaded"),
                    )
                    .child(format!(
                        "{} No launches are shown.",
                        issue.display_message()
                    ))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("launches-config-open", "Open file")
                                    .size(ControlSize::Small)
                                    .on_click(move |_, _, cx| {
                                        crate::files::local::open_with_default_app(
                                            std::path::Path::new(&path),
                                            cx,
                                        )
                                    }),
                            )
                            .child(
                                Button::new("launches-config-reload", "Reload")
                                    .size(ControlSize::Small)
                                    .disabled(resolving)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let issue = reload_issue.clone();
                                        this.model
                                            .update(cx, |m, cx| m.resolve_issue(&issue, false, cx))
                                            .detach();
                                    })),
                            )
                            .when(reset, |el| {
                                el.child(
                                    Button::new("launches-config-reset", "Reset")
                                        .size(ControlSize::Small)
                                        .disabled(resolving)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let issue = reset_issue.clone();
                                            this.confirm(
                                                format!("Reset {}?", issue.label.to_lowercase()),
                                                issue.reset_description.clone(),
                                                "Reset",
                                                window,
                                                cx,
                                                move |this, cx| {
                                                    let issue = issue.clone();
                                                    this.model
                                                        .update(cx, |m, cx| {
                                                            m.resolve_issue(&issue, true, cx)
                                                        })
                                                        .detach();
                                                },
                                            );
                                        })),
                                )
                            }),
                    ),
                cx,
            ));
        }
        banners
    }

    fn body(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.project.as_deref() else {
            return div().flex_1().into_any_element();
        };
        let model = self.model.read(cx);
        let blocked = model.configuration_issue(project).is_some();
        let loading = model.catalog_loading(project);
        let shared = self.shared.borrow();
        let tree_empty = shared.nodes.is_empty();
        let saved_count = shared
            .rows
            .values()
            .filter(|r| matches!(r, Row::Definition(_)))
            .count();
        let run_count = shared.runs.len();
        let prunable = shared.runs.values().filter(|r| r.is_removable).count();
        let manage = shared.caps.manage;
        let prune_allowed = shared.caps.remove && prunable > 0;
        drop(shared);
        let has_catalog_error = model.catalog_error(project).is_some();

        let list: AnyElement = if blocked {
            div().flex_1().into_any_element()
        } else if loading && tree_empty && !has_catalog_error {
            div()
                .flex_1()
                .px_3()
                .py_1()
                .child(Label::new("Loading launches…").color(TextColor::Muted))
                .into_any_element()
        } else if has_catalog_error && tree_empty {
            // No snapshot to show; the banner says why.
            div().flex_1().into_any_element()
        } else if tree_empty {
            EmptyState::new(
                "No launch configurations yet",
                "Create a launch configuration to run it anytime.",
            )
            .icon(IconName::ListTodo)
            .action(
                Button::new("launches-empty-new", "New launch")
                    .icon(IconName::Plus)
                    .style(ButtonStyle::Outlined)
                    .disabled(!manage)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.perform(Action::NewLaunch(None), window, cx)
                    })),
            )
            .into_any_element()
        } else {
            let handle = self.tree.read(cx).scroll_handle().clone();
            panel_scroll_body("launches-scrollbar", &handle, self.tree.clone()).into_any_element()
        };

        let rem = f32::from(window.rem_size());
        let rows_px = |rows: usize| {
            (dense_row_height(ROW_HEIGHT).0 * rows as f32 + PANEL_BODY_BOTTOM_PADDING.0) * rem
        };
        let mut saved = Section::new("saved", "Saved launches")
            .count(saved_count.to_string())
            .min_height(if tree_empty && !blocked {
                EMPTY_LIST_MIN_REMS
            } else {
                LIST_MIN_REMS
            })
            .auto_max_share(0.65)
            .content_height(rows_px(self.tree.read(cx).model().len()))
            .body(list);
        // Alone it is the whole panel, whose header already names it.
        if run_count == 0 {
            saved = saved.headerless();
        }
        let mut sections =
            PanelSections::new("launches-sections", self.layout.clone()).section(saved);
        if run_count > 0 {
            let handle = self.runs.read(cx).scroll_handle().clone();
            sections = sections.section(
                Section::new("runs", "Runs")
                    .count(run_count.to_string())
                    .min_height(LIST_MIN_REMS)
                    .content_height(rows_px(run_count))
                    .actions(
                        IconButton::new(
                            "launches-prune",
                            IconName::Trash2,
                            "Prune finished ad-hoc launch runs",
                        )
                        .size(ControlSize::Medium)
                        .disabled(!prune_allowed)
                        .on_click(cx.listener(|this, _, window, cx| this.prune(window, cx))),
                    )
                    .body(panel_scroll_body(
                        "launch-runs-scrollbar",
                        &handle,
                        self.runs.clone(),
                    )),
            );
        }
        let this = cx.entity().downgrade();
        div()
            .flex_1()
            .min_h_0()
            .child(sections.on_change(move |layout, _, cx| {
                let _ = this.update(cx, |p, cx| {
                    p.layout = layout;
                    if let Some(project) = &p.project {
                        sections_storage::save(cx, PANEL_ID, project, &p.layout);
                    }
                    cx.notify();
                });
            }))
            .into_any_element()
    }

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let panel = cx.weak_entity();
        let entries: Vec<MenuEntry> = menu
            .items
            .iter()
            .cloned()
            .map(|item| match item {
                Item::Separator => MenuEntry::Separator,
                Item::Header(text) => MenuEntry::Header(text.into()),
                Item::Action {
                    label,
                    icon,
                    disabled,
                    destructive,
                    shortcut,
                    action,
                } => {
                    let panel = panel.clone();
                    let mut entry = MenuEntry::item(label, move |window, cx| {
                        let action = action.clone();
                        let _ = panel.update(cx, |this, cx| this.perform(action, window, cx));
                    })
                    .disabled(disabled);
                    if let Some(icon) = icon {
                        entry = entry.icon(icon);
                    }
                    if destructive {
                        entry = entry.destructive();
                    }
                    if let Some(shortcut) = shortcut {
                        entry = entry.shortcut(shortcut);
                    }
                    entry
                }
            })
            .collect();
        let position = menu.position;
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
                        .child(ContextMenu::new("launches-menu", entries).on_dismiss(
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

impl Panel for LaunchesPanel {
    const ID: &'static str = PANEL_ID;
    const ICON: IconName = IconName::Terminal;
    const DEFAULT_SIDE: DockSide = DockSide::Left;

    fn title(&self, _cx: &App) -> SharedString {
        "Launches".into()
    }

    fn count(&self, _cx: &App) -> Option<SharedString> {
        let shared = self.shared.borrow();
        let count = shared
            .rows
            .values()
            .filter(|r| matches!(r, Row::Definition(_)))
            .count();
        (self.project.is_some() && count > 0).then(|| count.to_string().into())
    }
}

impl Render for LaunchesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if self.menu.is_some() && !self.menu_focus.contains_focused(window, cx) {
            window.focus(&self.menu_focus, cx);
        }
        self.ask_about_conflict(window, cx);
        v_flex()
            .size_full()
            .key_context("LaunchesPanel")
            .on_action(cx.listener(|this, _: &RenameSelectedFolder, window, cx| {
                if let [key] = this.selected_entries(cx).as_slice()
                    && key.kind == EntryKind::Folder
                    && this.caps().manage
                {
                    this.rename_folder(&key.id.clone(), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteSelection, window, cx| {
                if !this.caps().manage {
                    return;
                }
                let keys = this.selected_entries(cx);
                let definitions: Vec<String> = keys
                    .iter()
                    .filter(|k| k.kind == EntryKind::Definition)
                    .map(|k| k.id.clone())
                    .collect();
                if !definitions.is_empty() {
                    this.delete_definitions(definitions, window, cx);
                } else if let [key] = keys.as_slice() {
                    let empty = flatten_launch_tree(&this.shared.borrow().nodes)
                        .into_iter()
                        .find(|n| n.entry_ref() == *key)
                        .is_some_and(|n| n.children().is_empty());
                    if empty {
                        this.delete_folder(key.id.clone(), window, cx);
                    }
                }
            }))
            .child(self.header(cx))
            .children(self.banners(cx))
            .child(self.body(window, cx))
            .children(self.menu_overlay(cx))
    }
}

// ---------- rows ----------

fn drop_zone(zone: ReorderZone) -> DropZone {
    match zone {
        ReorderZone::Before => DropZone::Before,
        ReorderZone::After => DropZone::After,
        ReorderZone::Inside => DropZone::Inside,
    }
}

fn rows_of(nodes: &[TreeNode]) -> HashMap<EntryRef, Row> {
    flatten_launch_tree(nodes)
        .into_iter()
        .map(|node| {
            let row = match node {
                TreeNode::Folder {
                    folder,
                    active_count,
                    ..
                } => Row::Folder {
                    label: folder.label.clone(),
                    active: *active_count,
                },
                TreeNode::Definition { entry, .. } => Row::Definition(entry.clone()),
            };
            (node.entry_ref(), row)
        })
        .collect()
}

/// A notice strip under the header.
fn strip(tone: Tone, content: impl IntoElement, cx: &App) -> AnyElement {
    let colors = cx.theme().status(tone);
    div()
        .flex_none()
        .mx_2()
        .mb_1()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(colors.background)
        .text_color(colors.fg)
        .text_role(TextRole::Caption)
        .child(content)
        .into_any_element()
}

/// A button on a row: acts on the run or launch, not the row.
fn row_button(
    id: ElementId,
    icon: IconName,
    name: String,
    disabled: bool,
    action: Action,
    panel: &WeakEntity<LaunchesPanel>,
) -> AnyElement {
    let panel = panel.clone();
    IconButton::new(id, icon, name)
        .size(ControlSize::Compact)
        .disabled(disabled)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let action = action.clone();
            let _ = panel.update(cx, |this, cx| this.perform(action, window, cx));
        })
        .into_any_element()
}

fn label_element(text: String, mono: bool, strong: bool) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .when(mono, |el| el.font_family(FONT_MONO))
        .when(strong, |el| el.font_weight(FontWeight::MEDIUM))
        .child(text)
}

fn render_row(
    row: &TreeRow<EntryRef>,
    shared: &SharedRef,
    panel: &WeakEntity<LaunchesPanel>,
    cx: &mut App,
) -> AnyElement {
    let Some(key) = row.key.clone() else {
        return div().into_any_element();
    };
    let shared = shared.borrow();
    match shared.rows.get(&key) {
        Some(Row::Folder { label, active }) => h_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .child(
                Icon::new(if row.expanded {
                    IconName::FolderOpen
                } else {
                    IconName::Folder
                })
                .size(IconSize::Medium)
                .color(TextColor::Muted),
            )
            .child(label_element(label.clone(), false, false))
            .when(*active > 0, |el| {
                el.child(Badge::new(active.to_string()).tone(Tone::Info))
            })
            .into_any_element(),
        Some(Row::Definition(entry)) => {
            let view = entry_view(entry);
            let caps = shared.caps;
            let id = &entry.definition.id;
            let active = shared.active_key.as_deref() == Some(id.as_str());
            let latest = view.latest.as_ref();
            let title = status_title(view.status, latest);
            let running = entry.active_runs.len();
            let mut buttons: Vec<AnyElement> = Vec::new();
            let button = |suffix: &str, icon, name: &str, disabled, action| {
                row_button(
                    ElementId::Name(format!("launch-{suffix}-{id}").into()),
                    icon,
                    name.to_string(),
                    disabled,
                    action,
                    panel,
                )
            };
            if let Some(run) = &view.active_run {
                if run.status == LaunchStatus::Stopping {
                    buttons.push(button(
                        "kill",
                        IconName::Skull,
                        "Force kill launch",
                        !caps.cancel,
                        Action::ForceKill(run.id.clone()),
                    ));
                } else {
                    buttons.push(button(
                        "restart",
                        IconName::RotateCw,
                        "Restart launch",
                        !caps.restart,
                        Action::Restart(vec![run.id.clone()]),
                    ));
                    buttons.push(button(
                        "stop",
                        IconName::Square,
                        "Stop launch",
                        !caps.cancel,
                        Action::Stop(vec![run.id.clone()]),
                    ));
                }
            } else if view.can_start {
                buttons.push(button(
                    "run",
                    IconName::Play,
                    view.run_label,
                    !caps.start,
                    Action::Run(vec![id.clone()]),
                ));
            }
            let c = cx.theme().colors.clone();
            h_flex()
                .w_full()
                .min_w_0()
                .gap_1p5()
                .child(StatusIcon::new(
                    ElementId::Name(format!("launch-status-{id}").into()),
                    view.status,
                    title,
                ))
                .child(
                    label_element(view.label.text.clone(), view.label.is_command, active)
                        .id(ElementId::Name(format!("launch-label-{id}").into()))
                        .when(view.label.is_command, |el| el.text_color(c.text.muted))
                        .when(!view.tooltip.is_empty(), |el| {
                            el.tooltip(Tooltip::text(view.tooltip.clone()))
                        }),
                )
                .when(running > 1, |el| {
                    el.child(Badge::new(format!("{running} running")).tone(Tone::Info))
                })
                .when(entry.runs.len() > 1, |el| {
                    el.child(
                        h_flex()
                            .flex_none()
                            .gap_0p5()
                            .px_1()
                            .rounded_sm()
                            .bg(c.element.background)
                            .text_color(c.text.muted)
                            .text_role(TextRole::Caption)
                            .child(Icon::new(IconName::History).size(IconSize::XSmall))
                            .child(entry.runs.len().to_string()),
                    )
                })
                .children(buttons)
                .into_any_element()
        }
        None => div().into_any_element(),
    }
}

fn render_run_row(
    row: &TreeRow<String>,
    shared: &SharedRef,
    panel: &WeakEntity<LaunchesPanel>,
    cx: &mut App,
) -> AnyElement {
    let Some(id) = row.key.clone() else {
        return div().into_any_element();
    };
    debug_assert!(matches!(row.kind, RowKind::Leaf));
    let shared = shared.borrow();
    let Some(entry) = shared.runs.get(&id) else {
        return div().into_any_element();
    };
    let caps = shared.caps;
    let run = &entry.run;
    let label = run_label(run);
    let active = shared.active_key.as_deref() == Some(id.as_str());
    let mut description = run_time_label(&run.started_at);
    if entry.definition_unavailable {
        description.push_str(" · Definition unavailable");
    }
    let tooltip = [
        Some(run.command.as_str()),
        Some(run.cwd.as_str()),
        entry
            .definition_unavailable
            .then_some("Definition unavailable while the catalog is unreadable"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("\n");
    let button = |suffix: &str, icon, name: &str, disabled, action| {
        row_button(
            ElementId::Name(format!("run-{suffix}-{id}").into()),
            icon,
            format!("{name} {}", label.text),
            disabled,
            action,
            panel,
        )
    };
    let buttons = if run.status == LaunchStatus::Stopping {
        vec![button(
            "kill",
            IconName::Skull,
            "Force kill",
            !caps.cancel,
            Action::ForceKill(id.clone()),
        )]
    } else if entry.is_active {
        vec![
            button(
                "restart",
                IconName::RotateCw,
                "Restart",
                !caps.restart,
                Action::Restart(vec![id.clone()]),
            ),
            button(
                "stop",
                IconName::Square,
                "Stop",
                !caps.cancel,
                Action::Stop(vec![id.clone()]),
            ),
        ]
    } else {
        vec![button(
            "restart",
            IconName::RotateCw,
            "Restart",
            !caps.restart,
            Action::Restart(vec![id.clone()]),
        )]
    };
    let muted = cx.theme().colors.text.muted;
    h_flex()
        .w_full()
        .min_w_0()
        .gap_1p5()
        .child(StatusIcon::new(
            ElementId::Name(format!("run-status-{id}").into()),
            Some(run.status),
            status_title(Some(run.status), Some(run)),
        ))
        .child(
            label_element(label.text.clone(), label.is_command, active)
                .id(ElementId::Name(format!("run-label-{id}").into()))
                .when(label.is_command, |el| el.text_color(muted))
                .tooltip(Tooltip::text(tooltip)),
        )
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Caption)
                .text_color(muted)
                .child(description),
        )
        .children(buttons)
        .into_any_element()
}
