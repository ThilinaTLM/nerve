//! One server's page (the web's `McpServerDetailPage`). An entry waiting for
//! review shows the shared decision and what it can do; a trusted one its
//! tools (tested on open while it is on) and its entry, edited in place.
//! Source has the file, the decision and Remove.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement, SharedString,
    Styled, Subscription, Window, div,
};
use nerve_client::contracts::{ConfigurationReviewTarget, TrustState};
use nerve_ui::components::{
    Callout, Confirm, ConfirmDialog, EmptyState, FieldRow, RowText, SettingsSection, Switch,
};
use nerve_ui::prelude::*;
use serde_json::json;

use super::editor::{SavedEntry, ServerEditor};
use super::page::McpPage;
use super::row::{Scope, ServerRow, parse_item_id};
use super::state::TestResult;
use super::switches;
use super::tools::ToolsSection;
use crate::settings::item_review::ItemReview;
use crate::settings::layered::Layer;
use crate::settings::page::{PageEvent, PageHeader, PageLayout};
use crate::settings::ui::{item_review_callout, item_review_sections, layer_enabled_table};
use crate::trust::TrustStateBadge;

/// What the open server's page keeps; another server starts afresh.
pub(super) struct Detail {
    pub(super) id: String,
    review: Option<(Entity<ItemReview>, Subscription)>,
    /// The entry the review was last read for.
    reviewed: Option<serde_json::Map<String, serde_json::Value>>,
    pub(super) editor: Option<Entity<ServerEditor>>,
    test: Option<TestResult>,
    test_error: Option<String>,
    testing: bool,
    /// The server was tested since it was opened or last saved.
    pub(super) tested: bool,
    busy: bool,
    error: Option<String>,
}

impl Detail {
    pub(super) fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            review: None,
            reviewed: None,
            editor: None,
            test: None,
            test_error: None,
            testing: false,
            tested: false,
            busy: false,
            error: None,
        }
    }
}

pub(super) fn review_target(
    row: &ServerRow,
    project: Option<&str>,
) -> Option<ConfigurationReviewTarget> {
    let mut target = json!({
        "kind": "mcp-servers",
        "scope": row.scope.key(),
        "id": row.name,
    });
    if row.scope == Scope::Project {
        target["projectId"] = project?.into();
    }
    serde_json::from_value(target).ok()
}

impl McpPage {
    fn row(&self, cx: &App) -> Option<ServerRow> {
        let (scope, name) = parse_item_id(&self.detail.as_ref()?.id)?;
        self.servers.read(cx).row(scope, name).cloned()
    }

    /// Builds what the open server needs and keeps it in step with its row.
    fn sync_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(cx) else {
            return;
        };
        let project = self.documents.read(cx).project_id().map(str::to_string);
        let (hub, api) = {
            let documents = self.documents.read(cx);
            (documents.hub().clone(), documents.api())
        };
        let pending = row.pending();
        let lock_name = row.scope == Scope::User && self.documents.read(cx).user_locked();

        if self.detail.as_ref().is_some_and(|d| d.review.is_none())
            && let Some(target) = review_target(&row, project.as_deref())
        {
            let review = cx.new(|cx| ItemReview::new(hub, api, target, cx));
            let subscription = cx.observe(&review, |_, _, cx| cx.notify());
            if let Some(detail) = &mut self.detail {
                detail.review = Some((review, subscription));
                detail.reviewed = Some(row.entry.clone());
            }
        }
        let Some(detail) = &mut self.detail else {
            return;
        };
        // A save in place changes what the decision covers.
        if detail.reviewed.as_ref() != Some(&row.entry)
            && let Some((review, _)) = &detail.review
        {
            detail.reviewed = Some(row.entry.clone());
            review.update(cx, |review, cx| review.load(cx));
        }

        if pending {
            detail.editor = None;
        } else if let Some(editor) = &detail.editor {
            editor.update(cx, |editor, cx| editor.sync(&row, window, cx));
        } else {
            let on_saved = self.on_saved(cx);
            let servers = self.servers.clone();
            let editor = cx.new(|cx| ServerEditor::new(servers, row.clone(), on_saved, window, cx));
            if let Some(detail) = &mut self.detail {
                detail.editor = Some(editor);
            }
        }

        if let Some(editor) = self.detail.as_ref().and_then(|d| d.editor.clone()) {
            editor.update(cx, |editor, cx| editor.lock_name(lock_name, cx));
        }

        let test = self.detail.as_mut().is_some_and(|detail| {
            let test = !pending && row.enabled && !row.shadowed && !detail.tested;
            detail.tested |= test;
            test
        });
        if test {
            self.run_test(cx);
        }
    }

    /// After a save on this page: a rename takes the decisions and the page
    /// with it; otherwise the server is tested again.
    fn on_saved(&self, cx: &mut Context<Self>) -> SavedEntry {
        let page = cx.weak_entity();
        let documents = self.documents.clone();
        Rc::new(move |previous, server, cx| {
            if server.name == previous {
                page.update(cx, |page, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.tested = false;
                    }
                    cx.notify();
                })
                .ok();
                return;
            }
            switches::rename(previous, server, &documents, cx).detach();
            let from = super::row::item_id(server.scope, previous);
            let to = server.item_id();
            page.update(cx, |page, cx| {
                // Only while the renamed server's page is still open.
                if page.detail.as_ref().is_some_and(|d| d.id == from) {
                    cx.emit(PageEvent::Open(to));
                }
            })
            .ok();
        })
    }

    pub(super) fn run_test(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.row(cx) else {
            return;
        };
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.testing = true;
        detail.test = None;
        detail.test_error = None;
        let id = detail.id.clone();
        let task = self
            .servers
            .update(cx, |servers, cx| servers.test(row.scope, &row.name, cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(detail) = this.detail.as_mut().filter(|d| d.id == id) else {
                    return;
                };
                detail.testing = false;
                match result {
                    Ok(result) => detail.test = Some(result),
                    Err(error) => detail.test_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.row(cx) else {
            return;
        };
        let Some(detail) = self.detail.as_mut().filter(|d| !d.busy) else {
            return;
        };
        detail.busy = true;
        detail.error = None;
        let task = self.servers.update(cx, |servers, cx| {
            servers.disconnect(row.scope, &row.name, cx)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Some(detail) = &mut this.detail {
                    detail.busy = false;
                    detail.error = result.err();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn confirm_remove(&mut self, row: &ServerRow, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        let (scope, name) = (row.scope, row.name.clone());
        ConfirmDialog::open(
            Confirm {
                title: format!("Remove {name}?").into(),
                description: Some(
                    "The entry, its approval and its stored secrets are deleted. This cannot be \
                     undone."
                        .into(),
                ),
                confirm_label: "Remove".into(),
                destructive: true,
            },
            move |_, cx| {
                page.update(cx, |page, cx| page.remove(scope, &name, cx))
                    .ok();
            },
            window,
            cx,
        );
    }

    pub(super) fn remove(&mut self, scope: Scope, name: &str, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_mut().filter(|d| !d.busy) else {
            return;
        };
        detail.busy = true;
        detail.error = None;
        // Nothing typed may bring the removed entry back.
        if let Some(editor) = &detail.editor {
            editor.update(cx, |editor, _| editor.discard());
        }
        let task = self
            .servers
            .update(cx, |servers, cx| servers.remove(scope, name, cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Some(detail) = &mut this.detail {
                    detail.busy = false;
                    match result {
                        Ok(_) => cx.emit(PageEvent::Back),
                        Err(error) => detail.error = Some(error),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn detail_header(&mut self, cx: &mut Context<Self>) -> PageHeader {
        let Some((id, busy)) = self.detail.as_ref().map(|d| (d.id.clone(), d.busy)) else {
            return PageHeader::default();
        };
        let row = self.row(cx);
        let title = parse_item_id(&id).map_or(id.clone(), |(_, name)| name.to_string());
        let description = row.as_ref().map(|row| {
            row.description.clone().unwrap_or_else(|| {
                match row.scope {
                    Scope::Project => "Stored in this project and shared through the repository.",
                    Scope::User => "Yours, available in every project.",
                }
                .to_string()
            })
        });
        let mut actions = Vec::new();
        if let Some(row) = row
            && !row.pending()
            && !switches::layered(&self.documents, cx)
        {
            let on = switches::layers(&row, &self.documents, cx).user;
            let page = cx.weak_entity();
            actions.push(
                Switch::new("mcp-enable", format!("Enable {}", row.name), on)
                    .hide_label()
                    .disabled(busy)
                    .on_toggle(move |next, _, cx| {
                        page.update(cx, |page, cx| page.toggle(&row, Layer::User, next, cx))
                            .ok();
                    })
                    .into_any_element(),
            );
        }
        PageHeader {
            title: Some(title.into()),
            description: description.map(SharedString::from),
            actions,
        }
    }

    /// The plug before the server's name, muted while it is off.
    pub(super) fn detail_mark(&self, cx: &App) -> AnyElement {
        let on = self.row(cx).is_none_or(|row| row.enabled);
        Icon::new(IconName::Plug)
            .color(if on {
                TextColor::Default
            } else {
                TextColor::Muted
            })
            .into_any_element()
    }

    pub(super) fn detail_blocks(
        &mut self,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        self.sync_detail(window, cx);
        let mut blocks: Vec<(&'static str, AnyElement)> = Vec::new();
        let servers = self.servers.read(cx);
        if let Some(error) = servers.error() {
            blocks.push(("", self.retry(error.to_string(), cx)));
            return blocks;
        }
        if !servers.loaded() {
            blocks.push((
                "",
                h_flex()
                    .justify_center()
                    .child(Spinner::new())
                    .into_any_element(),
            ));
            return blocks;
        }
        let file = servers.file().map(|f| f.path.clone());
        let Some(row) = self.row(cx) else {
            let name = self
                .detail
                .as_ref()
                .and_then(|d| parse_item_id(&d.id))
                .map(|(_, name)| name.to_string())
                .unwrap_or_default();
            let back = cx.weak_entity();
            blocks.push((
                "",
                EmptyState::new(
                    "Server not found",
                    format!(
                        "There is no MCP server \"{name}\" here any more. It may have been \
                         renamed or removed."
                    ),
                )
                .card()
                .action(
                    Button::new("mcp-back", "Back to MCP servers")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            back.update(cx, |_, cx| cx.emit(PageEvent::Back)).ok();
                        }),
                )
                .into_any_element(),
            ));
            return blocks;
        };
        let Some(detail) = &self.detail else {
            return blocks;
        };
        let (busy, error) = (detail.busy, detail.error.clone());
        let review = detail.review.as_ref().map(|(review, _)| review.clone());
        let pending = row.pending();

        let layered = switches::layered(&self.documents, cx);
        if layered && !pending {
            let id = format!("mcp-detail-{}", row.item_id());
            let page = cx.weak_entity();
            let target = row.clone();
            let toggles = switches::switches(&id, &row, &self.documents, cx).on_change(
                move |layer, next, _, cx| {
                    page.update(cx, |page, cx| page.toggle(&target, layer, next, cx))
                        .ok();
                },
            );
            let documents = self.documents.read(cx);
            blocks.push((
                "enabled",
                layer_enabled_table(
                    match row.scope {
                        Scope::Project => "Off keeps the agent from using it here.",
                        Scope::User => "On for every project, or only here.",
                    },
                    documents.project_name(cx),
                    row.scope == Scope::Project,
                    documents.locked(),
                    toggles,
                ),
            ));
        }
        if let Some(error) = error {
            blocks.push((
                "",
                Callout::new("mcp-action-error", Tone::Destructive, error).into_any_element(),
            ));
        }
        blocks.extend(self.document_errors(cx));

        if pending {
            if let Some(review) = &review {
                blocks
                    .extend(item_review_callout(review, "it does not start", cx).map(|c| ("", c)));
                blocks.extend(
                    item_review_sections(review, window, cx)
                        .into_iter()
                        .filter(|(id, _)| *id != "source"),
                );
            }
        } else {
            if row.shadowed {
                blocks.push((
                    "",
                    Callout::new(
                        "mcp-shadowed",
                        Tone::Neutral,
                        "The project's server with the same name replaces this one here.",
                    )
                    .into_any_element(),
                ));
            } else if row.enabled
                && let Some(detail) = &self.detail
            {
                let (test, disconnect) = (cx.weak_entity(), cx.weak_entity());
                let connected = row.state == super::row::ServerState::Connected;
                blocks.push((
                    "tools",
                    ToolsSection {
                        result: detail.test.clone(),
                        busy: detail.testing,
                        error: detail.test_error.clone(),
                        on_test: Rc::new(move |_, cx| {
                            test.update(cx, |page, cx| page.run_test(cx)).ok();
                        }),
                        on_disconnect: connected.then(|| {
                            Rc::new(move |_: &mut Window, cx: &mut App| {
                                disconnect.update(cx, |page, cx| page.disconnect(cx)).ok();
                            }) as Rc<dyn Fn(&mut Window, &mut App)>
                        }),
                    }
                    .into_any_element(),
                ));
            }
            if let Some(editor) = self.detail.as_ref().and_then(|d| d.editor.clone()) {
                editor.update(cx, |editor, cx| editor.set_stack_rows(layout.narrow, cx));
                blocks.push(("server", editor.into_any_element()));
            }
        }
        blocks.push(("source", self.source(&row, file, review, busy, layout, cx)));
        blocks
    }

    fn source(
        &self,
        row: &ServerRow,
        file: Option<String>,
        review: Option<Entity<ItemReview>>,
        busy: bool,
        layout: PageLayout,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().colors.text.muted;
        let project_open = self.documents.read(cx).project_id().is_some();
        // The listing names the file of the tab's own scope only.
        let path = file.filter(|_| (row.scope == Scope::Project) == project_open);
        let mut place = h_flex()
            .gap_2()
            .justify_end()
            .child(div().text_color(muted).child(match row.scope {
                Scope::Project => "This project",
                Scope::User => "Your settings",
            }));
        if row.scope == Scope::Project
            && let Some(path) = path.clone()
        {
            let page = cx.weak_entity();
            place = place.child(
                Button::new("mcp-open-file", "Open file")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| page.open_file(&path, cx)).ok();
                    }),
            );
        }
        let text = |title: &'static str, description: Option<SharedString>| {
            let text = RowText::new(title);
            match description {
                Some(description) => text.description(description),
                None => text,
            }
        };
        let mut section = SettingsSection::new("source", "Source").divided().row(
            FieldRow::new(text("Defined in", path.map(SharedString::from)))
                .control(place)
                .stacked(layout.narrow),
        );
        if row.review == TrustState::Trusted {
            let mut control = h_flex()
                .gap_2()
                .justify_end()
                .child(TrustStateBadge::new("mcp-trust-state", TrustState::Trusted));
            if let Some(review) = review.filter(|r| r.read(cx).detail().is_some()) {
                control = control.child(
                    Button::new("mcp-revoke", "Revoke")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .disabled(busy || review.read(cx).busy())
                        .on_click(move |_, _, cx| {
                            review.update(cx, |review, cx| review.decline(cx))
                        }),
                );
            }
            section = section.row(
                FieldRow::new(text(
                    "Trust",
                    Some("Covers this exact entry. A change made outside Nerve asks again.".into()),
                ))
                .control(control)
                .stacked(layout.narrow),
            );
        }
        let page = cx.weak_entity();
        let removing = row.clone();
        section
            .row(
                FieldRow::new(text(
                    "Remove server",
                    Some("Deletes the entry, its approval and its stored secrets.".into()),
                ))
                .control(
                    Button::new("mcp-remove", "Remove")
                        .style(ButtonStyle::GhostDestructive)
                        .size(ControlSize::Small)
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            page.update(cx, |page, cx| page.confirm_remove(&removing, window, cx))
                                .ok();
                        }),
                )
                .stacked(layout.narrow),
            )
            .into_any_element()
    }
}
