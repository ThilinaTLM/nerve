//! "Open folder" when the server runs on another machine, or this client runs
//! in a browser: the system's folder dialog would show the wrong computer, so
//! this one browses the server's folders.
//!
//! Tapping a folder goes into it, and the main button opens the one being
//! shown. On a phone, a repository or project also has a button of its own that
//! opens it at once. The search, the path and the name of
//! a new folder each have a field of their own, shown when it is asked for.

mod path;
mod rows;
mod view;

use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Pixels, Point, ScrollHandle,
    ScrollStrategy, SharedString, Subscription, Task, UniformListScrollHandle, Window,
};
use nerve_client::contracts::{
    FilesystemDirectoriesCreate, FilesystemDirectoriesCreateParams, FilesystemDirectoriesList,
    FilesystemDirectoriesListParams, FilesystemDirectoriesListResult, FilesystemLocationsGet,
    FilesystemLocationsGetParams, FilesystemLocationsGetResult,
};
use nerve_ui::phone::touch_sizes;
use nerve_ui::prelude::*;
use nerve_ui::text_area::{Backspace, Down, Escape, ForceSubmit, Up};

pub(super) use self::path::typed_path;
use self::path::{Crumb, child_towards, crumbs, is_name, parent};
use self::rows::{FolderRow, Item, Place, folder_rows, items, places};
use crate::hub::Hub;

/// How long a request runs before it shows; most are done sooner.
const SLOW: Duration = Duration::from_millis(200);

/// The field that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Editing {
    Search,
    Path,
    NewFolder,
}

/// Why a folder is asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
    Browse,
    /// From the path field, which shows why it failed.
    Typed,
    /// The same folder again, with or without its hidden folders.
    Reload,
}

struct Loading {
    path: Option<String>,
    slow: bool,
    /// Dropped with this, so a newer request replaces an older one.
    _tasks: [Task<()>; 2],
}

/// A folder that could not be shown.
struct Failure {
    path: Option<String>,
    kind: FailureKind,
}

#[derive(Debug, PartialEq, Eq)]
enum FailureKind {
    NotFound,
    Denied,
    NotAFolder,
    Other(SharedString),
}

impl FailureKind {
    /// The server passes on the system's error for a folder it cannot list.
    fn of(error: &str) -> Self {
        let has = |codes: &[&str]| codes.iter().any(|code| error.contains(code));
        if has(&["ENOENT"]) {
            Self::NotFound
        } else if has(&["EACCES", "EPERM"]) {
            Self::Denied
        } else if has(&["ENOTDIR", "is not a directory"]) {
            Self::NotAFolder
        } else {
            Self::Other(error.to_string().into())
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::NotFound => "This folder does not exist",
            Self::Denied => "Nerve is not allowed to read this folder",
            Self::NotAFolder => "This is a file, not a folder",
            Self::Other(_) => "Could not read this folder",
        }
    }
}

pub struct FolderDialog {
    focus: FocusHandle,
    hub: Entity<Hub>,
    filter: Entity<TextArea>,
    path_input: Entity<TextArea>,
    name_input: Entity<TextArea>,
    editing: Option<Editing>,
    /// Why the open field's text was refused.
    edit_error: Option<SharedString>,
    locations: Option<FilesystemLocationsGetResult>,
    places: Vec<Place>,
    listing: Option<FilesystemDirectoriesListResult>,
    rows: Vec<FolderRow>,
    /// The list as it is grouped or searched.
    shown: Vec<Item>,
    /// The filter's text that `shown` is for.
    query: String,
    /// The same text, when it is a path.
    typed: Option<String>,
    crumbs: Vec<Crumb>,
    /// What the arrow keys are at, in `shown`.
    highlighted: usize,
    show_hidden: bool,
    /// Where the menu is open.
    menu: Option<Point<Pixels>>,
    failure: Option<Failure>,
    loading: Option<Loading>,
    list_scroll: UniformListScrollHandle,
    crumb_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl FolderDialog {
    pub fn open(hub: Entity<Hub>, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self::new(hub, window, cx));
        ModalLayer::open_page(view.clone(), ModalOptions::default(), window, cx);
        view.update(cx, |this, cx| this.focus_list(window, cx));
    }

    fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field = |name: &'static str, placeholder: &'static str| {
            cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .tab_stop()
                    .accessible_name(name)
                    .placeholder(placeholder)
            })
        };
        let filter = field("Filter folders", "Filter folders");
        let path_input = field("Path", "/path/to/folder");
        let name_input = field("Name of the new folder", "Name of the new folder");
        let index = hub.read(cx).index.clone();
        let subscriptions = vec![
            cx.observe(&index, |this, _, cx| {
                this.projects_changed(cx);
                cx.notify();
            }),
            cx.subscribe_in(&filter, window, |this, _, event, window, cx| match event {
                // Clearing it while going to another folder is done there,
                // and must not move the highlight again.
                TextAreaEvent::Changed if this.filter.read(cx).text() == this.query => {}
                TextAreaEvent::Changed => {
                    this.failure = None;
                    this.filter_changed(cx);
                }
                TextAreaEvent::Submit => this.confirm(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&path_input, window, |this, _, event, window, cx| {
                match event {
                    TextAreaEvent::Changed => this.edit_error = None,
                    TextAreaEvent::Submit => this.submit_path(window, cx),
                    _ => return,
                }
                cx.notify();
            }),
            cx.subscribe_in(&name_input, window, |this, _, event, window, cx| {
                match event {
                    TextAreaEvent::Changed => this.edit_error = None,
                    TextAreaEvent::Submit => this.submit_name(window, cx),
                    _ => return,
                }
                cx.notify();
            }),
        ];
        let mut this = Self {
            focus: cx.focus_handle(),
            hub,
            filter,
            path_input,
            name_input,
            editing: None,
            edit_error: None,
            locations: None,
            places: Vec::new(),
            listing: None,
            rows: Vec::new(),
            shown: Vec::new(),
            query: String::new(),
            typed: None,
            crumbs: Vec::new(),
            highlighted: 0,
            show_hidden: false,
            menu: None,
            failure: None,
            loading: None,
            list_scroll: UniformListScrollHandle::new(),
            crumb_scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.projects_changed(cx);
        this.load_locations(cx);
        // The next project is most likely beside the others.
        let start = this.places.iter().find(|place| place.projects);
        let start = start.map(|place| place.path.clone());
        this.go(start, Reason::Browse, window, cx);
        this
    }

    // ---------- the server ----------

    fn load_locations(&self, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            // Browsing works without them, and the listing reports real errors.
            if let Ok(found) = client
                .request::<FilesystemLocationsGet>(&FilesystemLocationsGetParams::default())
                .await
            {
                let _ = this.update(cx, |this, cx| {
                    this.locations = Some(found);
                    this.projects_changed(cx);
                    this.path_changed();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Shows `path`, or the server's default folder.
    fn go(
        &mut self,
        path: Option<String>,
        reason: Reason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if reason == Reason::Browse {
            self.editing = None;
            self.edit_error = None;
            self.focus_list(window, cx);
        }
        let client = self.hub.read(cx).workbench.clone();
        let params = FilesystemDirectoriesListParams {
            path: path.clone(),
            show_hidden: Some(self.show_hidden),
        };
        let request = cx.spawn_in(window, async move |this, cx| {
            let result = client.request::<FilesystemDirectoriesList>(&params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.loading = None;
                match result {
                    Ok(listing) => this.arrived(listing, reason, window, cx),
                    // The folder to start from is gone.
                    Err(_) if this.listing.is_none() && params.path.is_some() => {
                        this.go(None, reason, window, cx)
                    }
                    Err(e) => this.refused(params.path, &e.to_string(), reason),
                }
                cx.notify();
            });
        });
        self.start(path, request, cx);
    }

    fn start(&mut self, path: Option<String>, request: Task<()>, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(loading) = &mut this.loading {
                    loading.slow = true;
                    cx.notify();
                }
            });
        });
        self.loading = Some(Loading {
            path,
            slow: false,
            _tasks: [request, timer],
        });
        cx.notify();
    }

    fn arrived(
        &mut self,
        listing: FilesystemDirectoriesListResult,
        reason: Reason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Going up, the arrow keys start at the folder one came from; after a
        // reload, where they were.
        let from = match reason {
            Reason::Reload => self.highlighted_row().map(|row| row.path.clone()),
            _ => self.listing.as_ref().map(|listing| listing.path.clone()),
        };
        let from = from
            .and_then(|from| child_towards(&from, &listing.path).map(|(name, _)| name.to_string()));
        self.listing = Some(listing);
        self.failure = None;
        self.path_changed();
        self.rebuild_rows(cx);
        if reason != Reason::Reload {
            self.filter.update(cx, |filter, cx| filter.clear(cx));
        }
        self.filter_changed(cx);
        if let Some(ix) = from.and_then(|from| {
            let is_it =
                |item: &Item| matches!(item, Item::Folder(ix) if self.rows[*ix].name == from);
            self.shown.iter().position(is_it)
        }) {
            self.highlight(ix, cx);
        }
        if reason == Reason::Typed {
            self.stop_editing(window, cx);
        }
    }

    fn refused(&mut self, path: Option<String>, error: &str, reason: Reason) {
        let kind = FailureKind::of(error);
        if reason == Reason::Typed && self.editing == Some(Editing::Path) {
            self.edit_error = Some(match kind {
                FailureKind::Other(error) => error,
                kind => format!("{}.", kind.title()).into(),
            });
            return;
        }
        self.failure = Some(Failure { path, kind });
        self.path_changed();
    }

    /// Creates a folder in the one being shown, and goes into it.
    fn create(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(listing) = &self.listing else { return };
        if self.loading.is_some() {
            return;
        }
        let client = self.hub.read(cx).workbench.clone();
        let params = FilesystemDirectoriesCreateParams {
            parent: listing.path.clone(),
            name,
        };
        let request = cx.spawn_in(window, async move |this, cx| {
            let result = client.request::<FilesystemDirectoriesCreate>(&params).await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(created) => this.go(Some(created.path), Reason::Browse, window, cx),
                Err(e) => {
                    this.loading = None;
                    if this.editing != Some(Editing::NewFolder) {
                        this.edit(Editing::NewFolder, window, cx);
                        this.name_input
                            .update(cx, |input, cx| input.set_text(params.name, cx));
                    }
                    this.edit_error = Some(match e {
                        nerve_client::ClientError::Protocol { message, .. } => message.into(),
                        e => e.to_string().into(),
                    });
                    cx.notify();
                }
            });
        });
        self.start(None, request, cx);
    }

    // ---------- what is shown ----------

    fn home(&self) -> Option<&str> {
        self.locations.as_ref().map(|found| found.home.as_str())
    }

    /// The folder the breadcrumbs lead to: the one shown, or the one that
    /// could not be.
    fn path(&self) -> Option<&str> {
        match &self.failure {
            Some(failure) if failure.path.is_some() => failure.path.as_deref(),
            _ => self.listing.as_ref().map(|listing| listing.path.as_str()),
        }
    }

    /// What the breadcrumbs call `path`.
    fn name_of(&self, path: &str) -> String {
        let last = crumbs(path, self.home()).pop();
        last.map(|crumb| crumb.label).unwrap_or_default()
    }

    fn path_changed(&mut self) {
        self.crumbs = self
            .path()
            .map(|path| crumbs(path, self.home()))
            .unwrap_or_default();
        self.crumb_scroll
            .scroll_to_item(self.crumbs.len().saturating_sub(1));
    }

    fn projects_changed(&mut self, cx: &mut Context<Self>) {
        let index = self.hub.read(cx).index.clone();
        self.places = places(self.locations.as_ref(), index.read(cx).projects());
        self.rebuild_rows(cx);
    }

    fn rebuild_rows(&mut self, cx: &mut Context<Self>) {
        if let Some(listing) = &self.listing {
            let index = self.hub.read(cx).index.clone();
            self.rows = folder_rows(listing, index.read(cx).projects());
            self.shown = self.lines();
        }
    }

    fn lines(&self) -> Vec<Item> {
        let mut lines = items(&self.rows, &self.query);
        // A card says itself what the folder is.
        if touch_sizes() {
            lines.retain(|line| matches!(line, Item::Folder(_)));
        }
        lines
    }

    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.query = self.filter.read(cx).text().to_string();
        self.typed = typed_path(&self.query, self.home());
        self.shown = self.lines();
        self.path_changed();
        self.highlight(0, cx);
        // The first line can be a group's name.
        self.step(true, 0, cx);
        cx.notify();
    }

    fn highlight(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.highlighted = ix;
        self.list_scroll.scroll_to_item(
            ix,
            if ix == 0 {
                ScrollStrategy::Top
            } else {
                ScrollStrategy::Nearest
            },
        );
        cx.notify();
    }

    fn highlighted_row(&self) -> Option<&FolderRow> {
        match self.shown.get(self.highlighted)? {
            Item::Folder(ix) => self.rows.get(*ix),
            Item::Group(..) => None,
        }
    }

    /// The name a new folder could take from the filter.
    fn new_name(&self, cx: &App) -> Option<String> {
        let name = self.filter.read(cx).text().trim().to_string();
        let taken = self.rows.iter().any(|row| row.name == name);
        (is_name(&name) && self.typed.is_none() && !taken).then_some(name)
    }

    /// The folder the main button opens.
    fn target(&self) -> Option<&str> {
        if self.failure.is_some() {
            return None;
        }
        self.listing.as_ref().map(|listing| listing.path.as_str())
    }

    // ---------- actions ----------

    /// With no field open the list takes the keys: arrows move in it, and
    /// typing starts a search.
    fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    fn filter_focused(&self, window: &Window, cx: &App) -> bool {
        self.filter.read(cx).focus_handle_ref().is_focused(window)
    }

    fn edit(&mut self, editing: Editing, window: &mut Window, cx: &mut Context<Self>) {
        let (input, text) = match editing {
            Editing::Search => (self.filter.clone(), String::new()),
            Editing::Path => (
                self.path_input.clone(),
                self.path().unwrap_or_default().to_string(),
            ),
            Editing::NewFolder => (
                self.name_input.clone(),
                self.new_name(cx).unwrap_or_default(),
            ),
        };
        self.editing = Some(editing);
        self.edit_error = None;
        // No list stays filtered without the text that says so.
        self.filter.update(cx, |filter, cx| filter.clear(cx));
        input.update(cx, |input, cx| {
            input.set_text(text, cx);
            input.select_all_text(cx);
        });
        let handle = input.read(cx).focus_handle_ref().clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.edit_error = None;
        self.filter.update(cx, |filter, cx| filter.clear(cx));
        self.focus_list(window, cx);
        cx.notify();
    }

    fn submit_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.path_input.read(cx).text().trim().to_string();
        match typed_path(&text, self.home()) {
            Some(path) => self.go(Some(path), Reason::Typed, window, cx),
            None if text.is_empty() => self.stop_editing(window, cx),
            None => self.edit_error = Some("Type a full path, or one that starts with ~/.".into()),
        }
    }

    fn submit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).text().trim().to_string();
        if is_name(&name) {
            self.create(name, window, cx);
        } else if !name.is_empty() {
            self.edit_error = Some("A name cannot contain slashes.".into());
        }
    }

    /// Enter in the filter: to the typed path or into the highlighted folder.
    /// An unknown name is offered for a new folder, not created at once.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .typed
            .clone()
            .or_else(|| self.highlighted_row().map(|row| row.path.clone()));
        if path.is_some() {
            self.go(path, Reason::Browse, window, cx);
        } else if self.new_name(cx).is_some() {
            self.edit(Editing::NewFolder, window, cx);
        }
    }

    fn up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(parent) = self.path().and_then(parent) {
            self.go(Some(parent), Reason::Browse, window, cx);
        }
    }

    /// Back from a folder that could not be shown.
    fn leave_failure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.failure = None;
        self.filter.update(cx, |filter, cx| filter.clear(cx));
        self.filter_changed(cx);
        self.focus_list(window, cx);
    }

    fn toggle_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_hidden = !self.show_hidden;
        self.focus_list(window, cx);
        let path = self.path().map(str::to_string);
        self.go(path, Reason::Reload, window, cx);
    }

    fn open_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While another folder loads, the button would open the one before.
        if self.loading.is_some() {
            return;
        }
        if let Some(path) = self.target().map(str::to_string) {
            self.open_path(path, window, cx);
        }
    }

    fn open_path(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| hub.open_folder(path, cx));
        ModalLayer::close(window, cx);
    }

    // ---------- keys ----------

    /// Highlights the folder `by` lines on, past the groups' names.
    fn step(&mut self, down: bool, by: usize, cx: &mut Context<Self>) {
        let is_folder = |ix: &usize| matches!(self.shown.get(*ix), Some(Item::Folder(_)));
        let next = if down {
            (self.highlighted + by..self.shown.len()).find(is_folder)
        } else {
            (0..=self.highlighted.saturating_sub(by))
                .rev()
                .find(is_folder)
        };
        if let Some(ix) = next.filter(|ix| *ix != self.highlighted) {
            self.highlight(ix, cx);
        }
    }

    fn on_up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_focused(window, cx) {
            self.step(false, 1, cx);
            cx.stop_propagation();
        }
    }

    fn on_down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_focused(window, cx) {
            self.step(true, 1, cx);
            cx.stop_propagation();
        }
    }

    fn on_backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_focused(window, cx) && self.filter.read(cx).is_empty() {
            self.up(window, cx);
            cx.stop_propagation();
        }
    }

    fn on_force_submit(&mut self, _: &ForceSubmit, window: &mut Window, cx: &mut Context<Self>) {
        // In the other fields it submits them.
        if self.filter_focused(window, cx) {
            self.open_target(window, cx);
            cx.stop_propagation();
        }
    }

    /// Escape takes back one thing at a time; the last one is the dialog.
    fn on_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.stop_editing(window, cx);
        } else {
            cx.propagate();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "up" if keys.modifiers.alt => self.up(window, cx),
            // The arrows also work from a button.
            "up" if self.editing.is_none() => self.step(false, 1, cx),
            "down" if self.editing.is_none() => self.step(true, 1, cx),
            "enter" if keys.modifiers.secondary(cx) => self.open_target(window, cx),
            "enter" if self.focus.is_focused(window) => self.confirm(window, cx),
            "backspace" if self.editing.is_none() => self.up(window, cx),
            _ => {
                let modifiers = keys.modifiers;
                let text = keys.key_char.clone().filter(|text| {
                    !text.trim().is_empty()
                        && !(modifiers.control || modifiers.alt || modifiers.platform)
                });
                let Some(text) = text.filter(|_| self.editing.is_none()) else {
                    return;
                };
                self.edit(Editing::Search, window, cx);
                self.filter
                    .update(cx, |filter, cx| filter.set_text(text, cx));
            }
        }
        cx.stop_propagation();
    }
}

impl Focusable for FolderDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
