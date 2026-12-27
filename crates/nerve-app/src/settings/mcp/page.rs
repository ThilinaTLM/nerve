//! Settings › MCP servers (the web's `McpServersSettingsPage`): the servers of
//! the user's `mcp.json` and, with a project open, of the project's, with the
//! layered Enabled switches. A row opens the server's page. Adding goes
//! through the daemon; this page never writes the file.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement,
    Styled, Subscription, Window, div, rems,
};
use nerve_ui::components::{Callout, EmptyState, PageItem, PageList, SearchField, SettingsSection};
use nerve_ui::prelude::*;

use super::add_dialog::AddServerDialog;
use super::detail::Detail;
use super::row::{Scope, ServerRow, ServerState, item_id};
use super::state::McpServers;
use super::switches::{self, Unused};
use crate::settings::documents::AgentDocuments;
use crate::settings::layered::Layer;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::ui::{AgentNotices, Origin, OriginGroup, agent_notices};
use crate::trust::TrustStateBadge;

/// Lists this long get a search field (`SETTINGS_SEARCH_MIN`).
const SEARCH_MIN: usize = 20;

pub struct McpPage {
    pub(super) documents: Entity<AgentDocuments>,
    pub(super) servers: Entity<McpServers>,
    search: Entity<TextArea>,
    /// The open server's page.
    pub(super) detail: Option<Detail>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for McpPage {}

/// Every term of the query is in the name or the description.
fn matches(query: &str, row: &ServerRow) -> bool {
    let text = format!(
        "{} {}",
        row.name,
        row.description.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|term| text.contains(term))
}

impl McpPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let (hub, api, project) = {
            let documents = documents.read(cx);
            (
                documents.hub().clone(),
                documents.api(),
                documents.project_id().map(str::to_string),
            )
        };
        let servers = cx.new(|cx| McpServers::new(hub, api, project, cx));
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search MCP servers")
        });
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&servers, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            // The files change without an event (an edit, a pull).
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.servers.update(cx, |servers, cx| servers.load(cx));
                }
            }),
        ];
        Self {
            documents,
            servers,
            search,
            detail: None,
            _subscriptions: subscriptions,
        }
    }

    fn follow(&mut self, item: Option<&str>) {
        match item {
            Some(id) if self.detail.as_ref().is_some_and(|d| d.id == id) => {}
            Some(id) => self.detail = Some(Detail::new(id)),
            // Dropping the page's editor saves what was typed.
            None => self.detail = None,
        }
    }

    pub(super) fn toggle(
        &mut self,
        row: &ServerRow,
        layer: Layer,
        next: bool,
        cx: &mut Context<Self>,
    ) {
        let writes = switches::change(row, layer, next, &self.documents, cx);
        switches::after(writes, cx, |this, cx| {
            this.servers.update(cx, |servers, cx| servers.load(cx))
        });
    }

    fn clear_unused(&mut self, entries: &[Unused], cx: &mut Context<Self>) {
        let writes = switches::clear_unused(entries, &self.documents, cx);
        switches::after(writes, cx, |this, cx| {
            this.servers.update(cx, |servers, cx| servers.load(cx))
        });
    }

    pub(super) fn open_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let documents = self.documents.read(cx);
        let hub = documents.hub().clone();
        let Some(project) = documents.project_id().map(str::to_string) else {
            return;
        };
        hub.update(cx, |hub, cx| {
            if hub.selected_project(cx) != Some(project.as_str()) {
                hub.select_project(project, cx);
            }
            hub.open_file(path, None, cx);
        });
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        let on_saved = Rc::new(
            move |scope: Scope, name: &str, _: &mut Window, cx: &mut App| {
                let id = item_id(scope, name);
                page.update(cx, |_, cx| cx.emit(PageEvent::Open(id))).ok();
            },
        );
        AddServerDialog::open(self.servers.clone(), on_saved, window, cx);
    }

    pub(super) fn retry(&self, error: String, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        Callout::new("mcp-list-error", Tone::Destructive, error)
            .action(
                Button::new("mcp-retry", "Retry")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| {
                            page.servers.update(cx, |servers, cx| servers.load(cx));
                            page.documents.update(cx, |documents, cx| {
                                for layer in [Layer::User, Layer::Project] {
                                    documents.load(layer, cx).detach();
                                }
                            });
                        })
                        .ok();
                    }),
            )
            .into_any_element()
    }

    pub(super) fn document_errors(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let errors: Vec<String> = {
            let documents = self.documents.read(cx);
            [Layer::User, Layer::Project]
                .into_iter()
                .filter_map(|layer| documents.error(layer).map(str::to_string))
                .collect()
        };
        errors
            .into_iter()
            .take(1)
            .map(|error| ("", self.retry(error, cx)))
            .collect()
    }

    fn item(&self, row: &ServerRow, cx: &mut Context<Self>) -> PageItem {
        let id = row.item_id();
        let page = cx.weak_entity();
        let target = row.clone();
        let toggles = switches::switches(&format!("mcp-{id}"), row, &self.documents, cx).on_change(
            move |layer, next, _, cx| {
                page.update(cx, |page, cx| page.toggle(&target, layer, next, cx))
                    .ok();
            },
        );
        let open = {
            let (page, id) = (cx.weak_entity(), id.clone());
            move |_: &mut Window, cx: &mut App| {
                let id = id.clone();
                page.update(cx, |_, cx| cx.emit(PageEvent::Open(id))).ok();
            }
        };
        let label = if row.pending() { "Review" } else { "Open" };
        let mut item = PageItem::new(format!("mcp-row-{id}"), row.name.clone())
            .icon(IconName::Plug)
            .muted(row.state == ServerState::Disabled)
            .summary(row.summary())
            .meta(toggles)
            .on_open(format!("{label} {}", row.name), open.clone());
        if row.review == nerve_client::contracts::TrustState::Declined {
            item = item.badge(TrustStateBadge::new(
                gpui::SharedString::from(format!("mcp-declined-{id}")),
                row.review,
            ));
        } else if let Some(problem) = row.problem() {
            item = item.problem(problem);
        }
        if row.review == nerve_client::contracts::TrustState::NeedsReview {
            // The dialog where it can name the entry; the page otherwise.
            let documents = self.documents.read(cx);
            let project = documents.project_id().map(str::to_string);
            let hub = documents.hub().clone();
            match super::detail::review_target(row, project.as_deref()) {
                Some(target) => {
                    item = item.problem_action("Review", move |_, cx| {
                        let target = target.clone();
                        hub.update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
                    });
                }
                None => item = item.problem_action("Review", open),
            }
        }
        item
    }

    fn list_blocks(&mut self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> = Vec::new();
        for notice in agent_notices(&self.documents, AgentNotices::Page, cx) {
            blocks.push(("", notice));
        }
        let servers = self.servers.read(cx);
        let error = servers.error().map(str::to_string);
        let problems = servers
            .file()
            .filter(|f| !f.problems.is_empty())
            .map(|f| (f.path.clone(), f.problems.join(" ")));
        let loaded = servers.loaded();
        let rows = servers.rows().to_vec();
        if let Some(error) = &error {
            blocks.push(("", self.retry(error.clone(), cx)));
        }
        blocks.extend(self.document_errors(cx));
        if let Some((path, problems)) = problems {
            blocks.push((
                "",
                Callout::new("mcp-file", Tone::Warning, format!("{path} has problems"))
                    .icon(IconName::TriangleAlert)
                    .text(format!(
                        "{problems} Fix the file by hand, or add a server and choose Replace \
                         with a valid file."
                    ))
                    .into_any_element(),
            ));
        }
        if !loaded || !switches::ready(&self.documents, cx) {
            if error.is_none() {
                blocks.push((
                    "",
                    h_flex()
                        .justify_center()
                        .child(Spinner::new())
                        .into_any_element(),
                ));
            }
            return blocks;
        }

        let searching = rows.len() >= SEARCH_MIN;
        if searching {
            blocks.push((
                "",
                div()
                    .max_w(rems(20.))
                    .child(SearchField::new(&self.search))
                    .into_any_element(),
            ));
        }
        let query = self.search.read(cx).text().to_string();
        let project = self.documents.read(cx).project_name(cx);
        let locked = self.documents.read(cx).locked();
        for (origin, scope) in [
            (Origin::Project, Scope::Project),
            (Origin::User, Scope::User),
        ] {
            let items: Vec<PageItem> = rows
                .iter()
                .filter(|row| row.scope == scope && (!searching || matches(&query, row)))
                .map(|row| self.item(row, cx))
                .collect();
            if !items.is_empty() {
                blocks.push((
                    "",
                    OriginGroup::new(origin, project.clone())
                        .locked(locked)
                        .rows(items)
                        .into_any_element(),
                ));
            }
        }
        if rows.is_empty() {
            blocks.push((
                "",
                EmptyState::new(
                    "No MCP servers",
                    "MCP servers give the agent more tools, such as GitHub or a database.",
                )
                .icon(IconName::Plug)
                .card()
                .into_any_element(),
            ));
        }
        let unused = switches::unused(&rows, &self.documents, cx);
        if !unused.is_empty() {
            blocks.push(("unused-entries", self.unused_section(unused, cx)));
        }
        blocks
    }

    fn unused_section(&self, unused: Vec<Unused>, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        let all = unused.clone();
        let list = PageList::new("mcp-unused", "Unused MCP server entries").rows(
            unused.into_iter().map(|entry| {
                let page = page.clone();
                let key = format!("mcp-unused-{}-{}", entry.layer as u8, entry.name);
                let summary = format!(
                    "Saved {} as {}; no MCP server with this name is defined here.",
                    if entry.layer == Layer::User {
                        "for you"
                    } else {
                        "in this project"
                    },
                    if entry.enabled { "enabled" } else { "disabled" },
                );
                PageItem::new(key.clone(), entry.name.clone())
                    .icon(IconName::Plug)
                    .summary(summary)
                    .action(
                        IconButton::new(
                            gpui::SharedString::from(format!("{key}-remove")),
                            IconName::Trash2,
                            "Remove entry",
                        )
                        .style(ButtonStyle::GhostDestructive)
                        .tooltip(None)
                        .on_click(move |_, _, cx| {
                            let entry = entry.clone();
                            page.update(cx, |page, cx| page.clear_unused(&[entry], cx))
                                .ok();
                        }),
                    )
            }),
        );
        SettingsSection::new("unused-entries", "Unused entries")
            .info(
                "Saved on/off decisions for server names that are not defined here. They do \
                 nothing today, but would apply to any future server taking that name.",
            )
            .action(
                Button::new("mcp-unused-clear", "Remove all")
                    .size(ControlSize::Compact)
                    .on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| page.clear_unused(&all, cx)).ok();
                    }),
            )
            .bare()
            .row(list)
            .into_any_element()
    }
}

impl SettingsPage for McpPage {
    fn header(&mut self, item: Option<&str>, _: &mut Window, cx: &mut Context<Self>) -> PageHeader {
        self.follow(item);
        if item.is_some() {
            return self.detail_header(cx);
        }
        let page = cx.weak_entity();
        PageHeader {
            actions: vec![
                Button::new("mcp-add", "Add server")
                    .icon(IconName::Plus)
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, window, cx| {
                        page.update(cx, |page, cx| page.open_add(window, cx)).ok();
                    })
                    .into_any_element(),
            ],
            ..PageHeader::default()
        }
    }

    fn title_mark(&self, item: Option<&str>, cx: &App) -> Option<AnyElement> {
        item.map(|_| self.detail_mark(cx))
    }

    fn blocks(
        &mut self,
        item: Option<&str>,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        self.follow(item);
        match item {
            Some(_) => self.detail_blocks(layout, window, cx),
            None => self.list_blocks(cx),
        }
    }

    fn ready(&self, cx: &App) -> bool {
        self.servers.read(cx).loaded()
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
