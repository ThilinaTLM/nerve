//! The Files panel: the project's tree, as in the web app's panel. The shared
//! [`FilesModel`] (in `Hub`) loads and watches the folders; this view maps
//! its cache onto a [`TreeView`], draws rows and toolbar, and turns menus,
//! keys and drops into file operations.
//!
//! The decision logic is pure and tested: [`plan`] (drops, copy names, name
//! validation), [`menu`] (which items a menu offers), [`listing`] (hidden
//! entries and the name filter), [`compact`] (which folder chains open at
//! once), [`clipboard`] (what a paste means), [`undo`] (what can be reversed)
//! and [`prefs`]. [`ops`] runs the operations; [`row`] draws a row.
//!
//! Hook for a later work package: the global filter (`ViewOptions::filter` is
//! where it plugs in).

mod clipboard;
mod compact;
mod listing;
mod menu;
mod ops;
mod plan;
mod prefs;
mod row;
mod undo;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render,
    SharedString, Styled, Subscription, Window, actions, anchored, deferred, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::tree::{
    DropEffect, DropTarget, EditTarget, Placeholder, TreeEvent, TreeView,
};
use nerve_ui::components::{PANEL_BODY_BOTTOM_PADDING, panel_scroll_body};
use nerve_ui::prelude::*;
use nerve_ui::secondary;
use nerve_ui::text_area::{NavKey, TextAreaEvent};

use self::clipboard::AppClip;
use self::compact::Chains;
use self::listing::ViewOptions;
use self::menu::{MenuItem, MenuTarget, Shortcuts};
use self::plan::{DropMode, plan_drop, validate_name};
use self::prefs::Preferences;
use self::row::SharedRef;
use self::undo::UndoStack;
use crate::actions::Dismiss;
use crate::files::git_status::is_entry_dimmed;
use crate::files::paths::{base_name, parent_path};
use crate::files::{FilePath, FilesModel};
use crate::hub::Hub;
use crate::notifications::Level;
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;

actions!(
    files_panel,
    [
        RenameEntry,
        TrashEntries,
        CutEntries,
        CopyEntries,
        PasteEntries,
        DuplicateEntries,
        UndoOperation,
    ]
);

/// Binds the panel's keys, next to the tree's own (`tree::bind_keys`).
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("TreeView && !editing");
    cx.bind_keys([
        KeyBinding::new("f2", RenameEntry, ctx),
        KeyBinding::new("delete", TrashEntries, ctx),
        KeyBinding::new(secondary!("backspace"), TrashEntries, ctx),
        KeyBinding::new(secondary!("x"), CutEntries, ctx),
        KeyBinding::new(secondary!("c"), CopyEntries, ctx),
        KeyBinding::new(secondary!("v"), PasteEntries, ctx),
        KeyBinding::new(secondary!("d"), DuplicateEntries, ctx),
        KeyBinding::new(secondary!("z"), UndoOperation, ctx),
    ]);
}

/// How long a created or renamed entry waits to be listed before the panel
/// stops trying to select it.
const SELECT_PATIENCE: Duration = Duration::from_secs(5);

/// A context menu: what it acts on and where it opened.
struct MenuState {
    target: MenuTarget,
    /// The paths it acts on (the selection, the row, or nothing for the root).
    paths: Vec<String>,
    /// The folder New file, New folder and Paste work in.
    directory: String,
    /// Something can be pasted (read once, as reading the clipboard can be
    /// slow).
    can_paste: bool,
    position: Point<Pixels>,
}

pub struct FilesPanel {
    hub: Entity<Hub>,
    files: Entity<FilesModel>,
    tree: Entity<TreeView<FilePath>>,
    filter: Entity<TextArea>,
    filter_open: bool,
    prefs: Preferences,
    /// What the filter and preferences ask for.
    options: ViewOptions,
    /// What the tree was last built for.
    synced_options: ViewOptions,
    /// Folders the name filter holds open.
    forced_open: HashSet<String>,
    /// Folder chains being opened after a click on the first.
    chains: Chains,
    /// Completed moves and copies, to reverse.
    undo: UndoStack,
    project: Option<String>,
    /// The revision of each folder's listing as last put in the tree.
    synced: HashMap<String, u64>,
    shared: SharedRef,
    /// Cut or copied entries.
    clip: Option<AppClip>,
    /// A created or renamed entry to select once it is listed.
    pending_select: Option<(String, Instant)>,
    menu: Option<MenuState>,
    menu_focus: FocusHandle,
    more_open: bool,
    /// Issues already posted: (project, message).
    reported_issues: HashSet<(String, String)>,
    _subscriptions: Vec<Subscription>,
}

impl FilesPanel {
    pub fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let files = hub.read(cx).files.clone();
        let prefs = Preferences::load(cx);
        let shared: SharedRef = Rc::default();
        let tree = cx.new(|cx| {
            let (row_files, row_shared) = (files.clone(), shared.clone());
            let (drop_shared, edit_shared, dim_shared) =
                (shared.clone(), shared.clone(), shared.clone());
            TreeView::new(
                "files-tree",
                move |row, state, window, cx| {
                    row::render_row(row, state, &row_files, &row_shared, window, cx)
                },
                cx,
            )
            .can_drop(move |target, drag| {
                if drop_shared.borrow().tree_id != Some(drag.tree) {
                    return DropEffect::None;
                }
                let sources: Vec<String> =
                    drag.items.iter().map(|k| k.as_str().to_string()).collect();
                match plan_drop(&sources, drop_directory(target), DropMode::Move) {
                    Ok(_) => DropEffect::Move,
                    Err(_) => DropEffect::None,
                }
            })
            .validate_edit(move |target, text| {
                let current = match target {
                    EditTarget::Rename(key) => Some(base_name(key.as_str())),
                    EditTarget::Create { .. } => None,
                };
                validate_name(text, &edit_shared.borrow().siblings, current).map(SharedString::from)
            })
            .dimmed(move |key| dim_shared.borrow().dim.contains(key.as_str()))
            // Folder icons already show open and closed.
            .disclosure(false)
            .bottom_padding(PANEL_BODY_BOTTOM_PADDING)
        });
        shared.borrow_mut().tree_id = Some(tree.entity_id());

        let filter = cx.new(|cx| {
            let mut field = TextArea::new(cx)
                .placeholder("Filter loaded files")
                .single_line(true);
            field.set_intercept_navigation(true);
            field
        });
        let subscriptions = vec![
            cx.observe(&files, |this, _, cx| {
                this.report_issues(cx);
                this.sync_tree(cx);
                cx.notify();
            }),
            cx.subscribe_in(&tree, window, Self::on_tree_event),
            cx.subscribe_in(
                &filter,
                window,
                |this, _, event: &TextAreaEvent, window, cx| match event {
                    TextAreaEvent::Changed => this.filter_changed(cx),
                    TextAreaEvent::Navigate(NavKey::Escape) => this.close_filter(window, cx),
                    TextAreaEvent::Navigate(NavKey::Down | NavKey::Enter) => {
                        this.focus_tree(window, cx)
                    }
                    _ => {}
                },
            ),
        ];
        let mut panel = Self {
            hub,
            files,
            tree,
            filter,
            filter_open: false,
            options: ViewOptions {
                hide_ignored: prefs.hide_ignored,
                hide_dotfiles: !prefs.show_dotfiles,
                filter: String::new(),
            },
            synced_options: ViewOptions::default(),
            forced_open: HashSet::new(),
            chains: Chains::default(),
            undo: UndoStack::default(),
            prefs,
            project: None,
            synced: HashMap::new(),
            shared,
            clip: None,
            pending_select: None,
            menu: None,
            menu_focus: cx.focus_handle(),
            more_open: false,
            reported_issues: HashSet::new(),
            _subscriptions: subscriptions,
        };
        panel.sync_tree(cx);
        panel
    }

    // ---------- the tree follows the model ----------

    /// Brings the tree up to date with the cache: the folders that changed,
    /// the expansion, and what the row closures read.
    fn sync_tree(&mut self, cx: &mut Context<Self>) {
        let options = self.options.clone();
        let mut reset = options != self.synced_options;
        let mut updates: Vec<DirUpdate> = Vec::new();
        let mut desired_expanded: Vec<FilePath> = Vec::new();
        let mut forced_open = HashSet::new();
        {
            let files = self.files.read(cx);
            let project = files.active_project().map(str::to_string);
            if project != self.project {
                self.project = project;
                self.chains.clear();
                reset = true;
            }
            if reset {
                self.synced.clear();
            }
            if let Some(cache) = files.cache() {
                let listing = |d: &str| {
                    cache
                        .directory(d)
                        .filter(|d| d.pages_loaded > 0)
                        .map(|d| d.entries.as_slice())
                };
                let visible = listing::compute_visible(&options, &listing);
                let model = self.tree.read(cx).model();
                let mut directories: Vec<_> = cache.directories().collect();
                directories.sort_by_key(|d| depth(&d.path));
                let mut gathered: HashSet<&str> = HashSet::new();
                for dir in directories {
                    let listed = dir.pages_loaded > 0;
                    if !listed && dir.error.is_none() {
                        continue;
                    }
                    let key = FilePath::new(&dir.path);
                    let changed = self.synced.get(&dir.path) != Some(&dir.revision);
                    // A folder whose node a changed parent creates is built
                    // from its cached listing.
                    let fresh = !dir.path.is_empty()
                        && !model.is_loaded(&key)
                        && (model.contains(&key) || gathered.contains(parent_path(&dir.path)));
                    if !(changed || fresh) {
                        continue;
                    }
                    gathered.insert(&dir.path);
                    updates.push(DirUpdate {
                        path: dir.path.clone(),
                        revision: dir.revision,
                        specs: listed
                            .then(|| listing::child_specs(&dir.entries, &options, &visible)),
                        error: dir.error.clone(),
                    });
                }
                desired_expanded = cache
                    .expanded()
                    .iter()
                    .chain(visible.forced_open.iter())
                    .map(|p| FilePath::new(p))
                    .collect();
                forced_open = visible.forced_open;
            }
        }
        for update in &updates {
            self.synced.insert(update.path.clone(), update.revision);
        }
        self.synced_options = options;
        self.forced_open = forced_open;

        let pending = self
            .pending_select
            .as_ref()
            .filter(|(_, since)| since.elapsed() < SELECT_PATIENCE)
            .map(|(p, _)| FilePath::new(p));
        let fold = self.prefs.compact_folders;
        let selected = self.tree.update(cx, |tree, cx| {
            let found = tree.update_model(cx, |m| {
                m.set_fold_single_children(fold);
                if reset {
                    m.set_children(None, Vec::new());
                }
                for update in updates {
                    let parent = (!update.path.is_empty()).then(|| FilePath::new(&update.path));
                    if parent.as_ref().is_some_and(|p| !m.contains(p)) {
                        continue;
                    }
                    if let Some(specs) = update.specs {
                        m.set_children(parent.as_ref(), specs);
                    }
                    // The root's failure is the panel's own empty state.
                    if parent.is_some() {
                        let error = update
                            .error
                            .filter(|_| m.children(parent.as_ref()).is_empty())
                            .map(|e| Placeholder::Error(e.into()));
                        m.set_placeholder(parent.as_ref(), error);
                    }
                }
                let wanted: HashSet<&FilePath> = desired_expanded.iter().collect();
                if m.expanded().collect::<HashSet<_>>() != wanted {
                    m.set_expanded(desired_expanded.iter().cloned());
                }
                pending.filter(|p| m.contains(p)).inspect(|p| {
                    m.select(p);
                })
            });
            if let Some(key) = &found {
                tree.scroll_to(key, cx);
            }
            found
        });
        if selected.is_some() {
            self.pending_select = None;
        }
        self.refresh_shared(cx);
        self.open_chains(cx);
        cx.notify();
    }

    /// Opens the next folder of each chain the user opened, once its parent
    /// is listed.
    fn open_chains(&mut self, cx: &mut Context<Self>) {
        let next = match self.files.read(cx).cache() {
            Some(cache) if self.prefs.compact_folders => self.chains.advance(cache, &self.options),
            _ => {
                self.chains.clear();
                return;
            }
        };
        if !next.is_empty() {
            self.files.update(cx, |files, cx| {
                for path in &next {
                    files.expand(path, cx);
                }
            });
        }
    }

    /// The user opened `path`. Naming a new entry opens its folder only.
    fn expand_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.tree.read(cx).model().edit().is_none() {
            self.chains.follow(path);
        }
        self.files.update(cx, |files, cx| files.expand(path, cx));
    }

    /// Shows a project-relative file: clears the name filter, expands its
    /// ancestors, selects it and scrolls it into view (the tab menu's
    /// "Reveal in Files"). The selection waits for the folders to load.
    pub fn reveal(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.filter.read(cx).text().trim().is_empty() {
            self.filter.update(cx, |filter, cx| filter.clear(cx));
            self.options.filter.clear();
        }
        let mut ancestors: Vec<String> = Vec::new();
        let mut dir = parent_path(path);
        while !dir.is_empty() {
            ancestors.push(dir.to_string());
            dir = parent_path(dir);
        }
        ancestors.reverse();
        if !ancestors.is_empty() {
            self.files.update(cx, |files, cx| {
                for dir in &ancestors {
                    files.expand(dir, cx);
                }
            });
        }
        self.pending_select = Some((path.to_string(), Instant::now()));
        self.sync_tree(cx);
        self.focus_tree(window, cx);
    }

    /// Rebuilds what the row closures read: dimmed and symlinked entries and
    /// the entries that ask for a folder's next page.
    fn refresh_shared(&mut self, cx: &App) {
        let files = self.files.read(cx);
        let mut shared = self.shared.borrow_mut();
        shared.dim.clear();
        shared.symlinks.clear();
        shared.page_triggers.clear();
        if let Some(cache) = files.cache() {
            let decorations = files.decorations();
            for dir in cache.directories() {
                for entry in &dir.entries {
                    if entry.symlink {
                        shared.symlinks.insert(entry.path.clone(), entry.is_dir());
                    }
                    let decoration = entry
                        .ignored
                        .is_none()
                        .then(|| decorations.and_then(|d| d.get(&entry.path)))
                        .flatten();
                    if is_entry_dimmed(entry.ignored, decoration.as_ref()) {
                        shared.dim.insert(entry.path.clone());
                    }
                }
                if dir.next_cursor.is_some() {
                    for path in listing::paging_triggers(&dir.entries) {
                        shared
                            .page_triggers
                            .insert(path.to_string(), dir.path.clone());
                    }
                }
            }
        }
        if let Some(clip) = self
            .clip
            .as_ref()
            .filter(|c| c.mode == clipboard::ClipMode::Cut)
        {
            shared
                .dim
                .extend(clip.entries.iter().map(|(p, _)| p.clone()));
        }
        let pending: Vec<String> = shared.pending.iter().cloned().collect();
        shared.dim.extend(pending);
    }

    /// The tree expanded or collapsed folders: the model follows (loading
    /// and watching them).
    fn expansion_changed(&mut self, cx: &mut Context<Self>) {
        let in_tree: HashSet<String> = self
            .tree
            .read(cx)
            .model()
            .expanded()
            .map(|k| k.as_str().to_string())
            .collect();
        let in_cache: HashSet<String> = self
            .files
            .read(cx)
            .cache()
            .map(|c| c.expanded().iter().cloned().collect())
            .unwrap_or_default();
        let mut expand: Vec<String> = in_tree
            .iter()
            .filter(|p| !in_cache.contains(*p) && !self.forced_open.contains(*p))
            .cloned()
            .collect();
        expand.sort_by_key(|p| depth(p));
        let collapse: Vec<&String> = in_cache.iter().filter(|p| !in_tree.contains(*p)).collect();
        if expand.is_empty() && collapse.is_empty() {
            return;
        }
        self.files.update(cx, |files, cx| {
            for path in collapse {
                files.collapse(path, cx);
            }
        });
        for path in expand {
            self.expand_folder(&path, cx);
        }
    }

    // ---------- events ----------

    fn on_tree_event(
        &mut self,
        _: &Entity<TreeView<FilePath>>,
        event: &TreeEvent<FilePath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TreeEvent::LoadChildren(key) => {
                let known = self.files.read(cx).cache();
                if known.is_some_and(|c| c.is_expanded(key.as_str())) {
                    // Opened by the panel (a reveal, a chain), not the user.
                    self.files.update(cx, |f, cx| f.expand(key.as_str(), cx));
                } else {
                    self.expand_folder(key.as_str(), cx);
                }
            }
            TreeEvent::ExpansionChanged => self.expansion_changed(cx),
            TreeEvent::Retry(key) => {
                let path = key.as_ref().map_or("", |k| k.as_str()).to_string();
                self.files.update(cx, |f, cx| f.retry(&path, cx));
            }
            // A click (or Enter) previews the file; a double click or
            // Mod+Enter keeps it.
            TreeEvent::Activate(key) => self.preview_entry(key.as_str(), cx),
            TreeEvent::Secondary(key) => self.open_entry(key.as_str(), cx),
            TreeEvent::ContextMenu {
                target,
                selection,
                position,
            } => self.open_menu(target.as_ref(), selection, *position, window, cx),
            TreeEvent::EditCommitted { target, text } => self.commit_edit(target, text, cx),
            TreeEvent::EditCancelled(_)
            | TreeEvent::SelectionChanged
            | TreeEvent::Reorder { .. } => {}
            TreeEvent::Drop {
                target,
                items,
                effect,
            } => self.drop_items(target, items, *effect, cx),
            TreeEvent::DropExternal { target, paths } => self.drop_external(target, paths, cx),
        }
    }

    fn focus_tree(&self, window: &mut Window, cx: &mut App) {
        let handle = self.tree.focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.options.filter = self.filter.read(cx).text().to_string();
        self.sync_tree(cx);
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_open {
            self.close_filter(window, cx);
        } else {
            self.filter_open = true;
            self.filter
                .read(cx)
                .focus_handle_ref()
                .clone()
                .focus(window, cx);
            cx.notify();
        }
    }

    fn close_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter_open = false;
        self.filter.update(cx, |f, cx| f.clear(cx));
        self.options.filter.clear();
        self.focus_tree(window, cx);
        self.sync_tree(cx);
    }

    fn set_preferences(&mut self, prefs: Preferences, cx: &mut Context<Self>) {
        self.prefs = prefs;
        prefs.save(cx);
        self.options.hide_ignored = prefs.hide_ignored;
        self.options.hide_dotfiles = !prefs.show_dotfiles;
        self.sync_tree(cx);
    }

    /// Says something in the header notifications.
    fn say(&mut self, text: impl Into<SharedString>, error: bool, cx: &mut Context<Self>) {
        let level = if error { Level::Error } else { Level::Info };
        let text: SharedString = text.into();
        self.hub.update(cx, |hub, cx| {
            hub.notify(level, "Files", text.to_string(), cx)
        });
    }

    // ---------- context menu ----------

    fn open_menu(
        &mut self,
        target: Option<&FilePath>,
        selection: &[FilePath],
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<String> = selection.iter().map(|k| k.as_str().to_string()).collect();
        let (menu_target, directory) = match (paths.as_slice(), target) {
            ([], None) => (MenuTarget::Root, String::new()),
            ([_, _, ..], _) => (MenuTarget::Selection { count: paths.len() }, String::new()),
            (_, _) => {
                let path = paths
                    .first()
                    .map(String::as_str)
                    .or(target.map(FilePath::as_str))
                    .unwrap_or_default();
                let (is_dir, symlink) = self.entry_kind(path, cx);
                let directory = if is_dir && !symlink {
                    path.to_string()
                } else {
                    parent_path(path).to_string()
                };
                (MenuTarget::Entry { is_dir, symlink }, directory)
            }
        };
        let paths = if paths.is_empty() {
            target
                .map(|t| vec![t.as_str().to_string()])
                .unwrap_or_default()
        } else {
            paths
        };
        let (os_text, os_paths) = clipboard::read_os(cx);
        let can_paste = !matches!(
            clipboard::classify_paste(self.clip.as_ref(), os_text.as_deref(), &os_paths),
            clipboard::PasteSource::Nothing
        );
        self.menu = Some(MenuState {
            target: menu_target,
            paths,
            directory,
            can_paste,
            position,
        });
        window.focus(&self.menu_focus, cx);
        cx.notify();
    }

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.menu.as_ref()?;
        let shortcuts = Shortcuts::for_platform(nerve_ui::platform::Platform::current().is_mac());
        let items = menu::build_menu(
            state.target,
            state.can_paste,
            self.undo_label(cx).as_deref(),
            &shortcuts,
        );
        let snapshot = Rc::new((state.paths.clone(), state.directory.clone()));
        let panel = cx.entity().downgrade();
        let entries: Vec<MenuEntry> = items
            .into_iter()
            .map(|item| match item {
                MenuItem::Separator => MenuEntry::Separator,
                MenuItem::Header(text) => MenuEntry::Header(text.into()),
                MenuItem::Action {
                    action,
                    label,
                    shortcut,
                    destructive,
                    disabled,
                } => {
                    let (panel, snapshot) = (panel.clone(), snapshot.clone());
                    let mut entry = MenuEntry::item(label, move |window, cx| {
                        let (paths, directory) = (*snapshot).clone();
                        let _ = panel.update(cx, |p, cx| {
                            p.run_menu_action(action, paths, directory, window, cx)
                        });
                    })
                    .icon(action_icon(action))
                    .disabled(disabled);
                    if let Some(hint) = shortcut {
                        entry = entry.shortcut(hint);
                    }
                    if destructive {
                        entry = entry.destructive();
                    }
                    entry
                }
            })
            .collect();
        let this = cx.entity().downgrade();
        Some(
            deferred(
                anchored().position(state.position).snap_to_window().child(
                    div()
                        .track_focus(&self.menu_focus)
                        .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                            this.menu = None;
                            this.focus_tree(window, cx);
                            cx.notify();
                        }))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .child(
                            ContextMenu::new("files-menu", entries).on_dismiss(move |_, cx| {
                                let _ = this.update(cx, |p, cx| {
                                    p.menu = None;
                                    cx.notify();
                                });
                            }),
                        ),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    // ---------- toolbar ----------

    /// Posts what the model reports (live updates degraded, git status
    /// failing) to the header notifications, once per project and message.
    fn report_issues(&mut self, cx: &mut Context<Self>) {
        let files = self.files.read(cx);
        let Some(project) = files.active_project().map(str::to_string) else {
            return;
        };
        let issues: Vec<String> = [files.monitor_issue(), files.git_issue()]
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect();
        for issue in issues {
            if self
                .reported_issues
                .insert((project.clone(), issue.clone()))
            {
                self.hub
                    .update(cx, |hub, cx| hub.notify(Level::Warning, "Files", issue, cx));
            }
        }
    }

    fn more_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.more_open;
        let prefs = self.prefs;
        let this = cx.entity().downgrade();
        let dismiss = this.clone();
        let switch = |id: &'static str,
                      label: &'static str,
                      on: bool,
                      change: fn(&mut Preferences, bool)| {
            let this = this.clone();
            Switch::new(id, label, on)
                .full_width()
                .on_toggle(move |value, _, cx| {
                    let _ = this.update(cx, |p, cx| {
                        let mut prefs = p.prefs;
                        change(&mut prefs, value);
                        p.set_preferences(prefs, cx);
                    });
                })
        };
        Popover::new(
            "files-options-popover",
            IconButton::new("files-options", IconName::Ellipsis, "Files options")
                .size(ControlSize::Medium)
                .selected(open)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.more_open = !this.more_open;
                    cx.notify();
                })),
        )
        .placement(PopoverPlacement::BelowEnd)
        .when(open, |p| {
            p.content(
                v_flex()
                    .w(rems(16.))
                    .p_2()
                    .gap_1()
                    .child(switch(
                        "hide-ignored",
                        "Hide ignored files",
                        prefs.hide_ignored,
                        |p, v| p.hide_ignored = v,
                    ))
                    .child(switch(
                        "show-dotfiles",
                        "Show dotfiles",
                        prefs.show_dotfiles,
                        |p, v| p.show_dotfiles = v,
                    ))
                    .child(switch(
                        "auto-reveal",
                        "Auto reveal active file",
                        prefs.auto_reveal,
                        |p, v| p.auto_reveal = v,
                    ))
                    .child(switch(
                        "compact-folders",
                        "Compact folders",
                        prefs.compact_folders,
                        |p, v| p.compact_folders = v,
                    )),
            )
        })
        .on_dismiss(move |_, cx| {
            let _ = dismiss.update(cx, |p, cx| {
                p.more_open = false;
                cx.notify();
            });
        })
        .into_any_element()
    }

    fn header(&self, has_project: bool, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let has_expanded = self
            .files
            .read(cx)
            .cache()
            .is_some_and(|c| !c.expanded().is_empty());
        let mut actions: Vec<AnyElement> = Vec::new();
        actions.push(
            IconButton::new("files-filter", IconName::ListFilter, "Filter files")
                .size(ControlSize::Medium)
                .selected(self.filter_open)
                .disabled(!has_project)
                .tooltip(None)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_filter(window, cx)))
                .into_any_element(),
        );
        actions.push(
            IconButton::new(
                "files-collapse",
                IconName::ChevronsDownUp,
                "Collapse all folders",
            )
            .size(ControlSize::Medium)
            .disabled(!has_project || !has_expanded)
            .tooltip(None)
            .on_click(
                cx.listener(|this, _, _, cx| this.files.update(cx, |f, cx| f.collapse_all(cx))),
            )
            .into_any_element(),
        );
        actions.push(if busy {
            div()
                .h_flex()
                .justify_center()
                .size(ControlSize::Medium.height())
                .child(Spinner::new())
                .into_any_element()
        } else {
            IconButton::new("files-refresh", IconName::RefreshCw, "Refresh files")
                .size(ControlSize::Medium)
                .disabled(!has_project)
                .tooltip(None)
                .on_click(
                    cx.listener(|this, _, _, cx| this.files.update(cx, |f, cx| f.refresh(cx))),
                )
                .into_any_element()
        });
        actions.push(self.more_button(cx));
        PanelHeader::new("Files").actions(actions)
    }

    fn body(&self, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let _ = busy;
        let files = self.files.read(cx);
        let root = files.cache().and_then(|c| c.directory(""));
        let has_project = files.active_project().is_some();
        let empty_menu = cx.listener(|this, e: &MouseDownEvent, window, cx| {
            this.open_menu(None, &[], e.position, window, cx)
        });
        let centered = |child: AnyElement| {
            div()
                .id("files-empty")
                .flex_1()
                .min_h_0()
                .on_mouse_down(MouseButton::Right, empty_menu)
                .child(child)
                .into_any_element()
        };
        if !has_project {
            return EmptyState::new(
                "No project selected",
                "Select a project to browse its files.",
            )
            .icon(IconName::FolderTree)
            .into_any_element();
        }
        match root {
            None => div()
                .flex_1()
                .h_flex()
                .justify_center()
                .items_center()
                .child(Spinner::new())
                .into_any_element(),
            Some(root) if root.pages_loaded == 0 => match &root.error {
                Some(error) => EmptyState::new("Could not load files", error.clone())
                    .icon(IconName::TriangleAlert)
                    .action(
                        Button::new("files-retry", "Retry")
                            .icon(IconName::RefreshCw)
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.files.update(cx, |f, cx| f.retry("", cx))
                            })),
                    )
                    .into_any_element(),
                None => div()
                    .flex_1()
                    .h_flex()
                    .justify_center()
                    .items_center()
                    .child(Spinner::new())
                    .into_any_element(),
            },
            Some(_) if self.tree.read(cx).model().is_empty() => {
                if self.options.filtering() {
                    centered(
                        EmptyState::new(
                            "No matching files",
                            "Only folders that are already open are searched.",
                        )
                        .icon(IconName::ListFilter)
                        .into_any_element(),
                    )
                } else {
                    centered(
                        EmptyState::new("This project is empty", "")
                            .icon(IconName::Folder)
                            .into_any_element(),
                    )
                }
            }
            Some(_) => {
                let handle = self.tree.read(cx).scroll_handle().clone();
                panel_scroll_body("files-scrollbar", &handle, self.tree.clone()).into_any_element()
            }
        }
    }
}

struct DirUpdate {
    path: String,
    revision: u64,
    /// `None` while the folder only has an error.
    specs: Option<Vec<nerve_ui::components::tree::NodeSpec<FilePath>>>,
    error: Option<String>,
}

fn depth(path: &str) -> usize {
    if path.is_empty() {
        0
    } else {
        path.matches('/').count() + 1
    }
}

/// The folder a drop on `target` lands in.
fn drop_directory(target: &DropTarget<FilePath>) -> &str {
    match target {
        DropTarget::Root => "",
        DropTarget::Row(key) => key.as_str(),
    }
}

fn action_icon(action: menu::MenuAction) -> IconName {
    use menu::MenuAction::*;
    match action {
        Open => IconName::FileText,
        NewFile => IconName::FilePlus,
        NewFolder => IconName::FolderPlus,
        Rename => IconName::NotebookPen,
        Duplicate => IconName::CopyPlus,
        Cut => IconName::Scissors,
        Copy | CopyPath | CopyRelativePath => IconName::Copy,
        Paste => IconName::ClipboardPaste,
        Undo => IconName::Undo2,
        Mention => IconName::AtSign,
        OpenDefault => IconName::ExternalLink,
        Reveal => IconName::Locate,
        Trash => IconName::Trash2,
    }
}

impl Panel for FilesPanel {
    const ID: &'static str = "files";
    const ICON: IconName = IconName::FolderTree;
    const DEFAULT_SIDE: DockSide = DockSide::Left;

    fn title(&self, _cx: &App) -> SharedString {
        "Files".into()
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.files
            .update(cx, |files, cx| files.set_visible(visible, cx));
    }
}

impl Render for FilesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let (has_project, busy) = {
            let files = self.files.read(cx);
            (files.active_project().is_some(), files.is_busy())
        };
        v_flex()
            .id("files-panel")
            .key_context("FilesPanel")
            .size_full()
            .on_action(
                cx.listener(|this, _: &RenameEntry, window, cx| this.rename_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &TrashEntries, window, cx| {
                let paths = this.selected_paths(cx);
                this.request_delete(paths, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CutEntries, _, cx| {
                let paths = this.selected_paths(cx);
                this.set_clipboard(clipboard::ClipMode::Cut, paths, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyEntries, _, cx| {
                let paths = this.selected_paths(cx);
                this.set_clipboard(clipboard::ClipMode::Copy, paths, cx)
            }))
            .on_action(cx.listener(|this, _: &PasteEntries, _, cx| {
                let directory = this.cursor_directory(cx);
                this.paste(directory, cx)
            }))
            .on_action(cx.listener(|this, _: &DuplicateEntries, _, cx| {
                let paths = this.selected_paths(cx);
                this.duplicate(paths, cx)
            }))
            .on_action(cx.listener(|this, _: &UndoOperation, window, cx| this.undo(window, cx)))
            .child(self.header(has_project, busy, cx))
            .children(
                self.filter_open
                    .then(|| div().mx_2().mb_1p5().child(SearchField::new(&self.filter))),
            )
            .child(self.body(busy, cx))
            .children(self.menu_overlay(cx))
    }
}
