//! The Search panel: search in the text of the project's files, or for files and
//! folders by name. [`SearchModel`] holds the query and what it found; this view
//! edits the one and lists the other in a [`TreeView`]: a branch per file with
//! its lines, or a row per name.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Focusable as _, HighlightStyle, Role,
    ScrollStrategy, SharedString, StyledText, Subscription, Window, div,
};
use nerve_ui::components::tree::{DropEffect, NodeSpec, TreeEvent, TreeRow, TreeView};
use nerve_ui::components::{
    PANEL_BODY_BOTTOM_PADDING, SegmentOption, SegmentedControl, panel_scroll_body,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::Down;
use nerve_ui::{FileIcon, Spinner};

use crate::files::paths::{base_name, parent_path};
use crate::hub::Hub;
use crate::search::results::{Found, Hit, NameHit};
use crate::search::{Query, Scope, SearchModel, Status};
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;

/// A row: a file, one of its matching lines by position, or a matching name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum RowKey {
    File(Arc<str>),
    Hit(Arc<str>, usize),
    Name(Arc<str>),
}

const TEXT_PLACEHOLDER: &str = "Search in files";
const NAMES_PLACEHOLDER: &str = "Name, path or *.zip";

/// The part of the query that a control edits.
type Part<T> = fn(&mut Query) -> &mut T;

pub enum SearchPanelEvent {
    /// A folder was chosen: show this project-relative path in the Files panel.
    RevealFolder(Arc<str>),
}

impl EventEmitter<SearchPanelEvent> for SearchPanel {}

pub struct SearchPanel {
    hub: Entity<Hub>,
    model: Entity<SearchModel>,
    query: Entity<TextArea>,
    include: Entity<TextArea>,
    exclude: Entity<TextArea>,
    /// The include and exclude fields are shown.
    filters: bool,
    tree: Entity<TreeView<RowKey>>,
    /// What the tree lists.
    listed: Option<Found>,
    _subscriptions: Vec<Subscription>,
}

impl SearchPanel {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).search.clone();
        let tree = cx.new(|cx| {
            let model = model.clone();
            TreeView::new(
                "search-results",
                move |row, _, _, cx| render_row(row, &model, cx),
                cx,
            )
            .can_drop_external(|_, _| DropEffect::None)
            // A line's place under its file is clear from the indent.
            .disclosure_for(TreeRow::is_branch)
            .bottom_padding(PANEL_BODY_BOTTOM_PADDING)
        });
        let mut field = |name: &'static str, placeholder: &'static str| {
            cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .tab_stop()
                    .accessible_name(name)
                    .placeholder(placeholder)
            })
        };
        let query = field("Search in files", TEXT_PLACEHOLDER);
        let include = field("Files to include", "Include: src/**, *.ts");
        let exclude = field("Files to exclude", "Exclude: **/*.test.ts");
        let mut subscriptions = vec![
            cx.observe(&model, |this, _, cx| {
                this.list_results(cx);
                cx.notify();
            }),
            cx.subscribe(&tree, Self::on_tree_event),
        ];
        let set: [(_, Part<String>); 3] = [
            (&query, |q| &mut q.text),
            (&include, |q| &mut q.include),
            (&exclude, |q| &mut q.exclude),
        ];
        for (field, slot) in set {
            subscriptions.push(
                cx.subscribe(field, move |this, field, event, cx| match event {
                    TextAreaEvent::Changed => {
                        let text = field.read(cx).text().to_string();
                        this.model
                            .update(cx, |model, cx| model.edit(|q| *slot(q) = text, cx));
                    }
                    TextAreaEvent::Submit => this.model.update(cx, |model, cx| model.submit(cx)),
                    _ => {}
                }),
            );
        }
        Self {
            hub,
            model,
            query,
            include,
            exclude,
            filters: false,
            tree,
            listed: None,
            _subscriptions: subscriptions,
        }
    }

    /// Focuses the query, and searches files for `text` when there is one.
    pub fn search_for(
        &mut self,
        text: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(text) = text {
            self.set_scope(Scope::Text, cx);
            self.query.update(cx, |query, cx| query.set_text(text, cx));
        }
        self.query.update(cx, |query, cx| query.select_all_text(cx));
        self.focus_query(window, cx);
    }

    fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let placeholder = match scope {
            Scope::Text => TEXT_PLACEHOLDER,
            Scope::Names => NAMES_PLACEHOLDER,
        };
        self.query
            .update(cx, |query, cx| query.set_placeholder(placeholder, cx));
        self.model
            .update(cx, |model, cx| model.edit(|query| query.scope = scope, cx));
    }

    fn focus_query(&self, window: &mut Window, cx: &mut App) {
        let handle = self.query.focus_handle(cx);
        window.focus(&handle, cx);
    }

    /// Puts new results in the tree, all files open but the ones the user
    /// closed.
    fn list_results(&mut self, cx: &mut Context<Self>) {
        let results = self.model.read(cx).results().cloned();
        let same = match (&results, &self.listed) {
            (Some(new), Some(old)) => new.is_same(old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.listed = results.clone();
        self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |tree| {
                let closed: HashSet<RowKey> = tree
                    .children(None)
                    .iter()
                    .filter(|key| !tree.is_expanded(key))
                    .cloned()
                    .collect();
                let (files, names) = match &results {
                    Some(Found::Text(results)) => (&results.files[..], &[][..]),
                    Some(Found::Names(results)) => (&[][..], &results.entries[..]),
                    None => (&[][..], &[][..]),
                };
                tree.batch(|tree| {
                    let specs = files
                        .iter()
                        .map(|file| NodeSpec::branch(RowKey::File(file.path.clone()), &*file.path));
                    let names = names
                        .iter()
                        .map(|name| NodeSpec::leaf(RowKey::Name(name.path.clone()), &*name.path));
                    tree.set_children(None, specs.chain(names).collect());
                    for file in files {
                        let lines = file.hits.iter().enumerate().map(|(ix, hit)| {
                            NodeSpec::leaf(
                                RowKey::Hit(file.path.clone(), ix),
                                format!("{}, line {}", hit.text, hit.line),
                            )
                        });
                        tree.set_children(Some(&RowKey::File(file.path.clone())), lines.collect());
                    }
                });
                tree.clear_selection();
                tree.set_expanded(
                    files
                        .iter()
                        .map(|file| RowKey::File(file.path.clone()))
                        .filter(|key| !closed.contains(key)),
                );
            });
            tree.scroll_handle().scroll_to_item(0, ScrollStrategy::Top);
        });
    }

    fn on_tree_event(
        &mut self,
        _: Entity<TreeView<RowKey>>,
        event: &TreeEvent<RowKey>,
        cx: &mut Context<Self>,
    ) {
        // A click (or Enter) previews the file; a double click or Mod+Enter
        // keeps it.
        let (key, keep) = match event {
            TreeEvent::Activate(key) => (key, false),
            TreeEvent::Secondary(key) => (key, true),
            _ => return,
        };
        let (path, line) = match (key, &self.listed) {
            (RowKey::Hit(path, ix), Some(Found::Text(results))) => {
                let hit = results.file(path).and_then(|file| file.hits.get(*ix));
                let Some(hit) = hit else { return };
                (path, Some(hit.line))
            }
            (RowKey::Name(path), Some(Found::Names(results))) => {
                if results.entry(path).is_some_and(|entry| entry.directory) {
                    cx.emit(SearchPanelEvent::RevealFolder(path.clone()));
                    return;
                }
                (path, None)
            }
            _ => return,
        };
        self.hub.update(cx, |hub, cx| {
            if keep {
                hub.open_file(path, line, cx);
            } else {
                hub.open_file_preview(path, line, cx);
            }
        });
    }

    /// Down in the query goes to the results.
    fn on_down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if !self.query.focus_handle(cx).is_focused(window) || self.tree.read(cx).model().is_empty()
        {
            return;
        }
        cx.stop_propagation();
        self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |tree| {
                let first = tree
                    .rows()
                    .iter()
                    .find(|row| !row.is_branch())
                    .or(tree.row(0));
                let first = first.and_then(|row| row.key.clone());
                if let (None, Some(first)) = (tree.cursor(), first) {
                    tree.select(&first);
                }
            });
            tree.focus(window, cx);
        });
    }

    fn reset_options(&mut self, cx: &mut Context<Self>) {
        self.filters = false;
        for field in [&self.include, &self.exclude] {
            field.update(cx, |field, cx| field.clear(cx));
        }
        self.model.update(cx, |model, cx| {
            model.edit(
                |query| {
                    *query = Query {
                        text: std::mem::take(&mut query.text),
                        scope: query.scope,
                        ..Default::default()
                    }
                },
                cx,
            )
        });
        cx.notify();
    }

    // ---------- the parts ----------

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let query = model.query();
        let filtered = !query.include.trim().is_empty() || !query.exclude.trim().is_empty();
        let (has_project, blank) = (model.has_project(), query.text.is_empty());
        let selected = query.scope;
        let filters = IconButton::new(
            "search-filters",
            IconName::SlidersHorizontal,
            "Files to include or exclude",
        )
        .size(ControlSize::Medium)
        .selected(self.filters || filtered)
        .disabled(!has_project)
        .tooltip(None)
        .on_click(cx.listener(|this, _, window, cx| {
            this.filters = !this.filters;
            if this.filters {
                let handle = this.include.focus_handle(cx);
                window.focus(&handle, cx);
            }
            cx.notify();
        }));
        let clear = IconButton::new("search-clear", IconName::X, "Clear search")
            .size(ControlSize::Medium)
            .disabled(!has_project || blank)
            .tooltip(None)
            .on_click(cx.listener(|this, _, window, cx| {
                this.query.update(cx, |query, cx| query.clear(cx));
                this.focus_query(window, cx);
            }));
        let this = cx.entity().downgrade();
        let switch = SegmentedControl::new("search-scope", "Search for")
            .chips()
            .size(ControlSize::Small)
            .options([
                SegmentOption::new("text", "Text"),
                SegmentOption::new("names", "Files"),
            ])
            .selected(Some(match selected {
                Scope::Text => "text",
                Scope::Names => "names",
            }))
            .on_select(move |id, _, cx| {
                let scope = match id.as_ref() {
                    "names" => Scope::Names,
                    _ => Scope::Text,
                };
                this.update(cx, |this, cx| this.set_scope(scope, cx)).ok();
            });
        // Short labels: the header must fit the narrowest dock.
        PanelHeader::new("Search")
            .actions(has_project.then(|| switch.into_any_element()))
            .actions([filters.into_any_element(), clear.into_any_element()])
    }

    fn fields(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let invalid = match model.status() {
            Status::InvalidPattern(message) => Some(SharedString::from(message.clone())),
            _ => None,
        };
        let options: [(_, _, Part<bool>); 4] = [
            (IconName::CaseSensitive, "Match case", |q| {
                &mut q.case_sensitive
            }),
            (IconName::WholeWord, "Match whole word", |q| {
                &mut q.whole_word
            }),
            (IconName::Regex, "Use regular expression", |q| &mut q.regex),
            (IconName::EyeOff, "Include ignored files", |q| {
                &mut q.include_ignored
            }),
        ];
        let mut query = model.query().clone();
        let options = options.map(|(icon, name, option)| {
            FindToggle::new(name, name, icon)
                .pressed(*option(&mut query))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| {
                        model.edit(
                            |query| {
                                let on = option(query);
                                *on = !*on;
                            },
                            cx,
                        )
                    });
                }))
        });
        v_flex()
            .flex_none()
            .px_2()
            .pb_1()
            .gap_1p5()
            .child(
                SearchField::new(&self.query)
                    .invalid(invalid.is_some())
                    .suffix(h_flex().gap_px().children(options)),
            )
            .children(invalid.map(|message| {
                div()
                    .id("search-invalid")
                    .role(Role::Alert)
                    .aria_label(message.clone())
                    .child(
                        Label::new(message)
                            .role(TextRole::Caption)
                            .color(TextColor::Status(Tone::Destructive)),
                    )
            }))
            .when(self.filters, |el| {
                el.child(TextInput::new(&self.include))
                    .child(TextInput::new(&self.exclude))
            })
    }

    /// What was found, and whether more is coming or was left out.
    fn summary(&self, results: &Found, searching: bool) -> impl IntoElement + use<> {
        let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let mut text = match results {
            Found::Text(results) => format!(
                "{} in {}",
                plural(results.hits, "result"),
                plural(results.files.len(), "file")
            ),
            Found::Names(results) => plural(results.entries.len(), "result"),
        };
        if results.truncated() {
            text.push_str(" · Results limited");
        }
        if searching {
            text.push_str(" · Searching…");
        }
        let text = SharedString::from(text);
        h_flex()
            .id("search-status")
            .role(Role::Status)
            .aria_label(text.clone())
            .flex_none()
            .px_3()
            .pb_1()
            .gap_1p5()
            .child(
                Label::new(text)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
                    .truncate(),
            )
            .when(searching, |el| {
                el.child(Spinner::new().size(IconSize::XSmall))
            })
    }

    fn reset_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("search-reset", "Reset options")
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| this.reset_options(cx)))
    }

    /// What to say when nothing matched, and what may help.
    fn no_results(&self, results: &Found, cx: &mut Context<Self>) -> EmptyState {
        let query = self.model.read(cx).query();
        let options = query.options();
        let mut message = match results {
            Found::Text(results) => match results.searched_files {
                1 => "Nothing matched in 1 searched file.".to_string(),
                n => format!("Nothing matched in {n} searched files."),
            },
            Found::Names(_) => "No file or folder has a matching name.".to_string(),
        };
        // Archives, app packages and other build output are usually ignored.
        let ignored = matches!(results, Found::Names(_)) && !query.include_ignored;
        if ignored {
            message.push_str(" Ignored files were left out.");
        }
        if let Some(options) = &options {
            message.push_str(&format!(" {options}."));
        }
        let state = EmptyState::new("No results", message).icon(IconName::Search);
        if ignored {
            let include = Button::new("search-include-ignored", "Include ignored files")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |model, cx| {
                        model.edit(|query| query.include_ignored = true, cx)
                    });
                }));
            state.action(include)
        } else if options.is_some() {
            state.action(self.reset_button(cx))
        } else {
            state
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let status = model.status().clone();
        let options = model.query().options();
        let scope = model.query().scope;
        if let Status::Failed(message) = status {
            return EmptyState::new("Search failed", message)
                .icon(IconName::TriangleAlert)
                .into_any_element();
        }
        let searching = status == Status::Searching;
        let Some(results) = model.results().cloned() else {
            return match status {
                Status::Searching => div()
                    .flex_1()
                    .h_flex()
                    .justify_center()
                    .child(Spinner::new())
                    .into_any_element(),
                Status::InvalidPattern(_) => div().into_any_element(),
                _ => match options {
                    Some(options) => EmptyState::new("Options are still on", options)
                        .icon(IconName::Search)
                        .action(self.reset_button(cx))
                        .into_any_element(),
                    None => {
                        let (title, hint) = match scope {
                            Scope::Text => (
                                "Search in files",
                                "Type to search the text of the files in this project.",
                            ),
                            Scope::Names => (
                                "Find files and folders",
                                "Type a name to find any file, also images and archives, or a folder.",
                            ),
                        };
                        EmptyState::new(title, hint)
                            .icon(IconName::Search)
                            .into_any_element()
                    }
                },
            };
        };
        let body = if results.is_empty() {
            self.no_results(&results, cx).into_any_element()
        } else {
            let handle = self.tree.read(cx).scroll_handle().clone();
            panel_scroll_body("search-scrollbar", &handle, self.tree.clone()).into_any_element()
        };
        v_flex()
            .flex_1()
            .min_h_0()
            // The empty state says it when nothing was found.
            .when(
                !results.is_empty() || results.truncated() || searching,
                |el| el.child(self.summary(&results, searching)),
            )
            .child(body)
            .into_any_element()
    }
}

fn render_row(row: &TreeRow<RowKey>, model: &Entity<SearchModel>, cx: &mut App) -> AnyElement {
    let results = model.read(cx).results().cloned();
    let row = match (&row.key, &results) {
        (Some(RowKey::File(path)), Some(Found::Text(results))) => {
            let hits = results.file(path).map_or(0, |file| file.hits.len());
            Some(file_row(path, hits))
        }
        (Some(RowKey::Hit(path, ix)), Some(Found::Text(results))) => results
            .file(path)
            .and_then(|file| file.hits.get(*ix))
            .map(|hit| hit_row(hit, cx)),
        (Some(RowKey::Name(path)), Some(Found::Names(results))) => {
            results.entry(path).map(|entry| name_row(entry, cx))
        }
        _ => None,
    };
    row.unwrap_or_else(|| div().into_any_element())
}

/// How a match looks in the text of a row.
fn mark(cx: &App) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(cx.theme().status(Tone::Warning).background),
        color: Some(cx.theme().colors.text.default),
        ..Default::default()
    }
}

/// Small muted text at the end of a row.
fn trailing(number: impl ToString) -> impl IntoElement {
    div().flex_none().child(
        Label::new(number.to_string())
            .role(TextRole::Caption)
            .color(TextColor::Muted),
    )
}

fn file_row(path: &str, count: usize) -> AnyElement {
    let name = base_name(path);
    h_flex()
        .w_full()
        .gap_1p5()
        .child(FileIcon::new(name, false, false).size(IconSize::Medium))
        .child(
            div()
                .min_w_0()
                .child(Label::new(name.to_string()).truncate()),
        )
        .child(
            div().flex_1().min_w_0().child(
                Label::new(parent_path(path).to_string())
                    .color(TextColor::Muted)
                    .truncate(),
            ),
        )
        .child(trailing(count))
        .into_any_element()
}

fn hit_row(hit: &Hit, cx: &App) -> AnyElement {
    let mark = mark(cx);
    h_flex()
        .w_full()
        .gap_2()
        .child(
            div().flex_1().min_w_0().truncate().font_mono().child(
                StyledText::new(hit.text.clone())
                    .with_highlights(hit.ranges.iter().map(|range| (range.clone(), mark))),
            ),
        )
        .child(trailing(hit.line))
        .into_any_element()
}

/// A matching name and the folder it is in.
fn name_row(entry: &NameHit, cx: &App) -> AnyElement {
    let name = base_name(&entry.path).to_string();
    let folder = parent_path(&entry.path).to_string();
    let mark = mark(cx);
    let marked = |text: String, ranges: &[std::ops::Range<usize>]| {
        let length = text.len();
        // The separator after the folder can match too, but is not shown.
        let ranges: Vec<_> = ranges
            .iter()
            .map(|range| (range.start.min(length)..range.end.min(length), mark))
            .filter(|(range, _)| !range.is_empty())
            .collect();
        StyledText::new(text).with_highlights(ranges)
    };
    h_flex()
        .w_full()
        .gap_1p5()
        .child(FileIcon::new(&name, entry.directory, false).size(IconSize::Medium))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(marked(name, &entry.in_name)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().colors.text.muted)
                .child(marked(folder, &entry.in_folder)),
        )
        .into_any_element()
}

impl Panel for SearchPanel {
    const ID: &'static str = "search";
    const ICON: IconName = IconName::Search;
    const DEFAULT_SIDE: DockSide = DockSide::Left;

    fn title(&self, _cx: &App) -> SharedString {
        "Search".into()
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.set_visible(visible, cx));
    }
}

impl Render for SearchPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let panel = v_flex()
            .id("search-panel")
            .key_context("SearchPanel")
            .size_full()
            .capture_action(cx.listener(Self::on_down))
            .child(self.header(cx));
        if !self.model.read(cx).has_project() {
            return panel.child(
                EmptyState::new(
                    "No project selected",
                    "Select a project to search its files.",
                )
                .icon(IconName::Search),
            );
        }
        panel.child(self.fields(cx)).child(self.body(cx))
    }
}
