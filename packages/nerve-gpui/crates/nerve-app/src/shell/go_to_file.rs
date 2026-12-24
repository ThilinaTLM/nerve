//! "Go to file": opens a file of the project by name, as the web's quick
//! open. The daemon does the matching (`filesystem.project.paths.search`);
//! without a query the dialog lists the open files.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    ModalLayer, ModalOptions, Picker, PickerEvent, PickerItem, PickerMode, PickerSection,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::Tab;
use nerve_ui::{FileIcon, Spinner};

use crate::actions::{RevealFile, hint};
use crate::files::PathMatch;
use crate::hub::Hub;
use crate::search::file_query::{FileQuery, recent_files};
use crate::search::highlight::split_ranges;

const DEBOUNCE: Duration = Duration::from_millis(90);
const LIMIT: u64 = 50;
/// While the daemon still indexes the project, ask again.
const RETRY: Duration = Duration::from_millis(900);
const MAX_RETRIES: usize = 20;
/// The list keeps its height, so the field stays in place while typing.
const LIST_HEIGHT: f32 = 22.;

/// Shows a project's file in the Files panel.
type Reveal = Rc<dyn Fn(&str, &str, &mut Window, &mut App)>;

pub struct GoToFile {
    hub: Entity<Hub>,
    project: Option<String>,
    picker: Entity<Picker>,
    query: FileQuery,
    recent: Vec<String>,
    matches: Vec<PathMatch>,
    /// No answer to the current query yet.
    loading: bool,
    /// The daemon had not indexed the whole project; it is asked again.
    indexing: bool,
    error: Option<String>,
    /// Replacing it drops the answer to an older query.
    search: Option<Task<()>>,
    reveal: Reveal,
    _picked: Subscription,
}

impl GoToFile {
    pub fn open(
        hub: Entity<Hub>,
        reveal: impl Fn(&str, &str, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(hub, Rc::new(reveal), window, cx));
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }

    fn new(hub: Entity<Hub>, reveal: Reveal, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (project, recent) = {
            let hub = hub.read(cx);
            let tabs = hub.tabs(cx);
            let active = tabs.active_file().map(|file| file.path.as_str());
            (
                hub.selected_project(cx).map(str::to_string),
                recent_files(tabs.files().map(|file| file.path.as_str()), active),
            )
        };
        let picker = cx.new(|cx| {
            Picker::new("go-to-file", PickerMode::Single, window, cx)
                .prefiltered()
                .dismiss_on_confirm(false)
                .width(rems(36.))
                .max_list_height(rems(LIST_HEIGHT))
                .searchable("Go to file (name or path, :line)", window, cx)
        });
        let picked = cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
            PickerEvent::QueryChanged(text) => this.set_query(text, cx),
            // Alt+click reveals, like Alt+Enter.
            PickerEvent::Confirm(path) => this.choose(path, window.modifiers().alt, window, cx),
            PickerEvent::Dismiss => ModalLayer::close(window, cx),
            _ => {}
        });
        let mut this = Self {
            hub,
            project,
            picker,
            query: FileQuery::default(),
            recent,
            matches: Vec::new(),
            loading: false,
            indexing: false,
            error: None,
            search: None,
            reveal,
            _picked: picked,
        };
        this.show_rows(true, cx);
        this
    }

    fn set_query(&mut self, text: &str, cx: &mut Context<Self>) {
        let query = FileQuery::parse(text);
        let same_path = query.path == self.query.path;
        self.query = query;
        if !same_path {
            self.start_search(cx);
        }
        // Only the line changed: the rows show it, and stay highlighted.
        self.show_rows(!same_path, cx);
    }

    fn start_search(&mut self, cx: &mut Context<Self>) {
        self.search = None;
        self.error = None;
        self.indexing = false;
        if self.query.path.is_empty() || self.project.is_none() {
            self.matches.clear();
            self.loading = false;
            return;
        }
        self.loading = true;
        let path = self.query.path.clone();
        let files = self.hub.read(cx).files.clone();
        self.search = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            for attempt in 0..=MAX_RETRIES {
                if attempt > 0 {
                    cx.background_executor().timer(RETRY).await;
                }
                let found = files
                    .update(cx, |files, cx| files.search_paths(&path, LIMIT, cx))
                    .await;
                let again = this.update(cx, |this, cx| {
                    this.indexing =
                        attempt < MAX_RETRIES && found.as_ref().is_ok_and(|f| f.incomplete);
                    this.loading = false;
                    (this.matches, this.error) = match found {
                        Ok(found) => (found.matches, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    this.show_rows(attempt == 0, cx);
                    this.indexing
                });
                if !again.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// Puts the recent or found files in the list; `first` highlights the
    /// first one.
    fn show_rows(&mut self, first: bool, cx: &mut Context<Self>) {
        let recent = self.query.path.is_empty();
        let (title, rows) = if recent {
            let rows = self.recent.iter().map(|path| file_item(path, &[], None));
            (Some("Recent files"), rows.collect::<Vec<_>>())
        } else {
            let line = self.query.line;
            let rows = self.matches.iter();
            let rows = rows.map(|found| file_item(&found.path, &found.matched, line));
            (None, rows.collect())
        };
        let empty: SharedString = if self.project.is_none() {
            "Select a project to search its files.".into()
        } else if let Some(error) = &self.error {
            error.clone().into()
        } else if self.loading {
            "Searching…".into()
        } else if self.indexing {
            "Indexing…".into()
        } else if recent {
            "No recent files. Type to search.".into()
        } else {
            format!("No files match \"{}\".", self.query.path).into()
        };
        self.picker.update(cx, |picker, cx| {
            picker.set_empty_text(empty);
            picker.set_sections(vec![PickerSection::new(title, rows)], cx);
            if first {
                picker.highlight_first(cx);
            }
        });
        cx.notify();
    }

    fn choose(&mut self, path: &str, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        // First, so that the focus goes to the file and not back.
        ModalLayer::close(window, cx);
        if reveal {
            (self.reveal.clone())(&project, path, window, cx);
        } else {
            let line = self.query.line;
            self.hub.update(cx, |hub, cx| hub.open_file(path, line, cx));
        }
    }

    fn footer(&self, cx: &App) -> impl IntoElement + use<> {
        let key = |keys: SharedString, does: &'static str| {
            h_flex()
                .gap_1p5()
                .child(Label::new(keys).role(TextRole::Caption))
                .child(
                    Label::new(does)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
        };
        h_flex()
            .flex_none()
            .px_3()
            .py_1p5()
            .gap_3()
            .border_t_1()
            .border_color(cx.theme().colors.border.default)
            .child(key("Enter".into(), "Open"))
            .children(hint(&RevealFile, cx).map(|keys| key(keys, "Show in Files")))
            .when(self.indexing && !self.matches.is_empty(), |el| {
                el.child(
                    h_flex()
                        .ml_auto()
                        .gap_1p5()
                        .child(Spinner::new().size(IconSize::XSmall))
                        .child(
                            Label::new("Indexing…")
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        ),
                )
            })
    }
}

/// A file's row: icon, name, folder and the line to go to.
fn file_item(path: &str, matched: &[std::ops::Range<usize>], line: Option<u32>) -> PickerItem {
    let name_at = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
    let (folder, name) = path.split_at(name_at);
    let (in_folder, in_name) = split_ranges(matched, name_at);
    let icon = name.to_string();
    let mut item = PickerItem::new(path.to_string(), name.to_string())
        .monogram("")
        .tile(move |_, _| {
            FileIcon::new(&icon, false, false)
                .size(IconSize::Medium)
                .into_any_element()
        })
        .whole_label()
        .matched(in_name, in_folder);
    if !folder.is_empty() {
        item = item.secondary(folder.to_string());
    }
    if let Some(line) = line {
        item = item.trailing(format!(":{line}"));
    }
    item
}

impl Focusable for GoToFile {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.picker.focus_handle(cx)
    }
}

impl Render for GoToFile {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        v_flex()
            .id("go-to-file-dialog")
            .role(Role::Dialog)
            .aria_label("Go to file")
            .key_context("GoToFile")
            .w(rems(36.))
            .max_w_full()
            .max_h_full()
            .elevation(Elevation::Modal, cx)
            .overflow_hidden()
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .on_action(cx.listener(|this, _: &RevealFile, window, cx| {
                let path = this.picker.read(cx).highlighted_id().cloned();
                if let Some(path) = path {
                    this.choose(&path, true, window, cx);
                }
            }))
            // The arrows go through the files; the field keeps the focus.
            .capture_action(|_: &Tab, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(rems(LIST_HEIGHT + 2.75))
                    .min_h_0()
                    .flex_shrink_1()
                    .overflow_hidden()
                    .child(self.picker.clone()),
            )
            .child(self.footer(cx))
    }
}

#[cfg(test)]
#[path = "tests/go_to_file.rs"]
mod tests;
