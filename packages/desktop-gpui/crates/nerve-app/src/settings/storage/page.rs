//! Settings › Storage: what the daemon keeps, and cleaning it up (the web's
//! `StorageSettingsPage` and its controller).

use std::rc::Rc;
use std::time::Duration;

use chrono::DateTime;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window,
    div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    MaintenanceOperation, StorageCategoryUsage, StorageCleanupTarget, StorageUsageResponse,
};
use nerve_ui::components::{
    Callout, EmptyState, PageItem, PageList, SettingsSection, TipBadge, Tooltip,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::dialog::CleanupDialog;
use super::format::{COLOURED, breakdown, cleanup_target, format_bytes, percent_label};
use super::maintenance::{self, Maintenance};
use crate::conversation_list::{exact_time, relative_time};
use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::documents::AgentDocuments;
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::ui::progress_bar;

/// A shown scan older than this is rescanned when the page opens.
const STALE_SECONDS: i64 = 60;
const POLL: Duration = Duration::from_millis(2500);

pub struct StoragePage {
    documents: Entity<AgentDocuments>,
    pub(super) usage: Option<StorageUsageResponse>,
    loading: bool,
    /// A rescan is running while older sizes stay on screen.
    refreshing: bool,
    load_error: Option<String>,
    /// Starting or stopping a cleanup failed.
    error: Option<String>,
    pub(super) maintenance: Maintenance,
    show_small: bool,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    poll: Option<Task<()>>,
    _clock: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for StoragePage {}

fn operation_of(value: &Value) -> Option<MaintenanceOperation> {
    serde_json::from_value(value.get("operation")?.clone()).ok()
}

impl StoragePage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let subscriptions = vec![
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => {
                    this.load(false, cx);
                    this.read_maintenance(cx).detach();
                }
                HubEvent::WorkbenchNotice { event_type, data }
                    if event_type == "maintenance.updated" =>
                {
                    if let Some(operation) = operation_of(data) {
                        let ended = this.maintenance.apply(Some(operation));
                        this.changed(ended, cx);
                    }
                }
                _ => {}
            }),
        ];
        // "Updated 2m ago" ages without any event.
        let clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let mut this = Self {
            documents,
            usage: None,
            loading: true,
            refreshing: false,
            load_error: None,
            error: None,
            maintenance: Maintenance::default(),
            show_small: false,
            generation: 0,
            poll: None,
            _clock: clock,
            _subscriptions: subscriptions,
        };
        this.load(false, cx);
        this.read_maintenance(cx).detach();
        this
    }

    fn api(&self, cx: &App) -> Rc<dyn SettingsApi> {
        self.documents.read(cx).api()
    }

    /// The daemon's last scan, or with `force` a new one.
    pub(super) fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        if force {
            self.refreshing = true;
        }
        self.load_error = None;
        let params = if force {
            json!({ "force": true })
        } else {
            json!({})
        };
        let reply = self.api(cx).call(Method::StorageUsage, params);
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.loading = false;
                this.refreshing = false;
                match reply.and_then(|v| {
                    serde_json::from_value::<StorageUsageResponse>(v).map_err(|e| e.to_string())
                }) {
                    Ok(usage) => {
                        let stale = !force && is_stale(&usage.generated_at);
                        this.usage = Some(usage);
                        if stale {
                            this.load(true, cx);
                        }
                    }
                    Err(error) => this.load_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn read_maintenance(&self, cx: &mut Context<Self>) -> Task<()> {
        let reply = self.api(cx).call(Method::MaintenanceGet, json!({}));
        cx.spawn(async move |this, cx| {
            // A failed read keeps what is known; the next one retries.
            let Ok(value) = reply.await else { return };
            let _ = this.update(cx, |this, cx| {
                let ended = this.maintenance.apply(operation_of(&value));
                this.changed(ended, cx);
            });
        })
    }

    /// After the maintenance state moved: rescan once a cleanup ends, and
    /// poll while one runs (events are the main channel).
    fn changed(&mut self, ended: bool, cx: &mut Context<Self>) {
        if ended {
            self.load(true, cx);
        }
        if !self.maintenance.active() {
            self.poll = None;
        } else if self.poll.is_none() {
            self.poll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    let Ok(read) = this.update(cx, |this, cx| this.read_maintenance(cx)) else {
                        break;
                    };
                    read.await;
                }
            }));
        }
        cx.notify();
    }

    pub(super) fn start(&mut self, request: Value, cx: &mut Context<Self>) {
        self.error = None;
        let reply = self.api(cx).call(Method::StorageCleanup, request);
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| {
                match reply
                    .and_then(|v| operation_of(&v).ok_or_else(|| "Unexpected reply.".to_string()))
                {
                    Ok(operation) => {
                        let ended = this.maintenance.started(operation);
                        this.changed(ended, cx);
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not start cleanup: {error}"));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.maintenance.operation().map(|o| o.id.to_string()) else {
            return;
        };
        self.error = None;
        let reply = self
            .api(cx)
            .call(Method::MaintenanceCancel, json!({ "operationId": id }));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            let _ = this.update(cx, |this, cx| match reply {
                Ok(value) => {
                    let ended = this.maintenance.apply(operation_of(&value));
                    this.changed(ended, cx);
                }
                Err(error) => {
                    this.error = Some(format!("Could not stop cleanup: {error}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn clean_up(
        &mut self,
        preset: Option<StorageCleanupTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(usage) = &self.usage else { return };
        let page = cx.weak_entity();
        CleanupDialog::open(
            preset,
            usage.cleanup_targets.clone(),
            Rc::new(move |request, cx| {
                let _ = page.update(cx, |this, cx| this.start(request, cx));
            }),
            window,
            cx,
        );
    }

    fn status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let operation = self.maintenance.shown()?;
        let summary = maintenance::summary(operation);
        let active = maintenance::is_active(operation);
        let c = cx.theme().colors.clone();
        let progress = maintenance::progress(operation);
        let below =
            v_flex()
                .w_full()
                .gap_1()
                .children(summary.text)
                .children(progress.map(|fraction| {
                    progress_bar("cleanup-progress", "Cleanup progress", fraction, cx)
                }))
                .children(
                    summary
                        .problems
                        .into_iter()
                        .map(|p| div().text_color(c.text.muted).child(p)),
                );
        let mut callout = Callout::new("cleanup-status", summary.tone, summary.title)
            .icon(match summary.tone {
                Tone::Success => IconName::CircleCheck,
                Tone::Info => IconName::RefreshCw,
                _ => IconName::CircleAlert,
            })
            .below(below);
        let page = cx.weak_entity();
        if !active {
            callout = callout.action(
                Button::new("cleanup-dismiss", "Dismiss")
                    .style(ButtonStyle::Ghost)
                    .size(ControlSize::Small)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| {
                            this.maintenance.dismiss();
                            cx.notify();
                        });
                    }),
            );
        } else if operation.cancellable {
            let stopping = operation.cancellation_requested;
            callout = callout.action(
                Button::new("cleanup-stop", if stopping { "Stopping" } else { "Stop" })
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .disabled(stopping)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |this, cx| this.stop(cx));
                    }),
            );
        }
        Some(callout.into_any_element())
    }

    fn total(&self, usage: &StorageUsageResponse, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let ago = match relative_time(&usage.generated_at) {
            ago if ago == "now" => "just now".to_string(),
            ago => format!("{ago} ago"),
        };
        let exact = exact_time(&usage.generated_at);
        let (state, tip, color) = if self.refreshing {
            ("Updating".to_string(), None, c.text.muted)
        } else if let Some(error) = &self.load_error {
            (
                format!("Couldn't update, showing {ago}"),
                Some(error.clone()),
                cx.theme().status(Tone::Warning).fg,
            )
        } else {
            (format!("Updated {ago}"), Some(exact), c.text.muted)
        };
        let page = cx.weak_entity();
        let head = h_flex()
            .gap_2()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_role(TextRole::Heading)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format_bytes(usage.total_bytes)),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap_1()
                            .text_role(TextRole::Caption)
                            .text_color(c.text.muted)
                            .child("in")
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_mono()
                                    .child(usage.home_dir.clone()),
                            )
                            .child("·")
                            .child(
                                div()
                                    .id("storage-updated")
                                    .flex_none()
                                    .text_color(color)
                                    .when_some(tip, |el, tip| el.tooltip(Tooltip::text(tip)))
                                    .child(state),
                            ),
                    ),
            )
            .child(
                IconButton::new(
                    "storage-rescan",
                    IconName::RefreshCw,
                    if self.load_error.is_some() {
                        "Try again"
                    } else {
                        "Measure again"
                    },
                )
                .disabled(self.refreshing || self.maintenance.active())
                .on_click(move |_, _, cx| {
                    let _ = page.update(cx, |this, cx| this.load(true, cx));
                }),
            );
        v_flex()
            .w_full()
            .gap_2()
            .child(head)
            .child(self.bar(usage, cx))
            .into_any_element()
    }

    /// The coloured categories, then everything else as one neutral segment.
    fn bar(&self, usage: &StorageUsageResponse, cx: &mut Context<Self>) -> AnyElement {
        let total = usage.total_bytes;
        let (major, minor) = breakdown(&usage.categories, total);
        let all: Vec<_> = major.into_iter().chain(minor).collect();
        let mut segments: Vec<(String, u64, gpui::Hsla)> = all
            .iter()
            .take(COLOURED)
            .enumerate()
            .map(|(ix, category)| (category.label.to_string(), category.bytes, tone(ix, cx)))
            .collect();
        let rest: u64 = all.iter().skip(COLOURED).map(|c| c.bytes).sum();
        if rest > 0 {
            segments.push(("Everything else".into(), rest, tone(COLOURED, cx)));
        }
        let parts: Vec<String> = segments
            .iter()
            .map(|(label, bytes, _)| format!("{label} {}", percent_label(*bytes, total)))
            .collect();
        let name = format!("{} used: {}", format_bytes(total), parts.join(", "));
        h_flex()
            .id("storage-bar")
            .role(gpui::Role::Image)
            .aria_label(SharedString::from(name))
            .w_full()
            .h(rems(0.5))
            .gap(gpui::px(1.))
            .rounded_full()
            .overflow_hidden()
            .bg(cx.theme().colors.border.variant)
            .children(
                segments
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (label, bytes, color))| {
                        let tip = format!(
                            "{label} · {} · {}",
                            format_bytes(bytes),
                            percent_label(bytes, total)
                        );
                        let mut segment = div().h_full().min_w(rems(0.125)).bg(color);
                        segment.style().flex_grow = Some(bytes as f32 / total.max(1) as f32);
                        segment.style().flex_basis = Some(gpui::px(0.).into());
                        segment
                            .id(("storage-segment", ix))
                            .tooltip(Tooltip::text(tip))
                    }),
            )
            .into_any_element()
    }

    fn category(
        &self,
        ix: usize,
        category: &StorageCategoryUsage,
        usage: &StorageUsageResponse,
        cx: &mut Context<Self>,
    ) -> PageItem {
        let c = cx.theme().colors.clone();
        let count = category.file_count;
        let files = format!("{count} {}", if count == 1 { "file" } else { "files" });
        let conversations = if category.key.to_string() == "payloads" {
            let total = usage.conversations.total;
            let noun = if total == 1 {
                "conversation"
            } else {
                "conversations"
            };
            format!(" · {total} {noun}")
        } else {
            String::new()
        };
        let id = format!("storage-{}", category.key);
        let target = category
            .cleanable
            .then(|| cleanup_target(category.key))
            .flatten();
        let size = v_flex()
            .items_end()
            .child(format_bytes(category.bytes))
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(percent_label(category.bytes, usage.total_bytes)),
            );
        let mut item = PageItem::new(SharedString::from(id.clone()), category.label.to_string())
            .summary(format!(
                "{files}{conversations} · {}",
                category.description.as_str()
            ))
            .leading(
                div()
                    .flex_none()
                    .size(rems(0.5))
                    .rounded_full()
                    .bg(tone(ix, cx)),
            )
            .meta(size)
            .no_chevron();
        if category.protected {
            item = item.badge(TipBadge::new(
                SharedString::from(format!("{id}-kept")),
                "Kept",
                "Cleanup never removes this",
            ));
        }
        let page = cx.weak_entity();
        match target {
            Some(target) => item.action(
                IconButton::new(
                    SharedString::from(format!("{id}-free")),
                    IconName::Eraser,
                    format!("Free up {}", category.label.as_str()),
                )
                .disabled(self.maintenance.active())
                .on_click(move |_, window, cx| {
                    let _ = page.update(cx, |this, cx| this.clean_up(Some(target), window, cx));
                }),
            ),
            // Keeps sizes aligned with the rows that have an action.
            None => item.action(div().flex_none().size(ControlSize::Medium.height())),
        }
    }

    fn sections(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let Some(usage) = &self.usage else {
            let block = if self.loading {
                EmptyState::new("Measuring storage…", "").into_any_element()
            } else {
                let page = cx.weak_entity();
                Callout::new(
                    "storage-failed",
                    Tone::Destructive,
                    "Couldn't measure storage",
                )
                .text(self.load_error.clone().unwrap_or_default())
                .action(
                    Button::new("storage-retry", "Try again")
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            let _ = page.update(cx, |this, cx| {
                                this.loading = true;
                                this.load(true, cx);
                            });
                        }),
                )
                .into_any_element()
            };
            return vec![("", block)];
        };
        let mut blocks = vec![("", self.total(usage, cx))];
        let (major, minor) = breakdown(&usage.categories, usage.total_bytes);
        let hidden = minor.len();
        let shown = major.iter().chain(minor.iter().filter(|_| self.show_small));
        let rows: Vec<PageItem> = shown
            .enumerate()
            .map(|(ix, category)| self.category(ix, category, usage, cx))
            .collect();
        let page = cx.weak_entity();
        let categories = v_flex()
            .w_full()
            .items_start()
            .gap_1p5()
            .child(
                SettingsSection::new("storage-categories", "What uses space")
                    .bare()
                    .row(PageList::new("storage-category-list", "Storage categories").rows(rows)),
            )
            .when(hidden > 0, |el| {
                let label = if self.show_small {
                    "Hide smaller items".to_string()
                } else {
                    format!("Show {hidden} smaller items")
                };
                el.child(
                    Button::new("storage-smaller", label)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            let _ = page.update(cx, |this, cx| {
                                this.show_small = !this.show_small;
                                cx.notify();
                            });
                        }),
                )
            });
        blocks.push(("", categories.into_any_element()));
        if !usage.conversations.largest.is_empty() {
            blocks.push(("", self.largest(usage, cx)));
        }
        blocks
    }

    fn largest(&self, usage: &StorageUsageResponse, cx: &mut Context<Self>) -> AnyElement {
        let conversation_bytes = usage
            .categories
            .iter()
            .find(|c| c.key.to_string() == "payloads")
            .map_or(0, |c| c.bytes);
        let hub = self.documents.read(cx).hub().clone();
        let rows = usage.conversations.largest.iter().map(|conversation| {
            let title = conversation
                .title
                .as_deref()
                .unwrap_or("Untitled conversation")
                .to_string();
            let id = conversation.conversation_id.to_string();
            let hub = hub.clone();
            PageItem::new(SharedString::from(format!("storage-{id}")), title.clone())
                .icon(IconName::MessageSquare)
                .summary(format!(
                    "{} of conversation files",
                    percent_label(conversation.bytes, conversation_bytes)
                ))
                .meta(format_bytes(conversation.bytes))
                .on_open(format!("Open {title}"), move |_, cx| {
                    hub.update(cx, |hub, cx| hub.open_conversation(id.clone(), cx));
                })
        });
        SettingsSection::new("storage-largest", "Largest conversations")
            .bare()
            .row(PageList::new("storage-largest-list", "Largest conversations").rows(rows))
            .into_any_element()
    }
}

/// The colour of the category at this place, largest first.
fn tone(ix: usize, cx: &App) -> gpui::Hsla {
    let theme = cx.theme();
    match ix {
        0 => theme.colors.solid.accent,
        1 => theme.status(Tone::Info).fg,
        2 => theme.status(Tone::Success).fg,
        3 => theme.status(Tone::Warning).fg,
        _ => theme.colors.text.muted,
    }
}

fn is_stale(generated_at: &str) -> bool {
    DateTime::parse_from_rfc3339(generated_at)
        .is_ok_and(|at| chrono::Utc::now().signed_duration_since(at).num_seconds() > STALE_SECONDS)
}

impl SettingsPage for StoragePage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let page = cx.weak_entity();
        PageHeader {
            actions: vec![
                Button::new("storage-clean-up", "Clean up")
                    .icon(IconName::Eraser)
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .disabled(self.usage.is_none() || self.maintenance.active())
                    .on_click(move |_, window, cx| {
                        let _ = page.update(cx, |this, cx| this.clean_up(None, window, cx));
                    })
                    .into_any_element(),
            ],
            ..PageHeader::default()
        }
    }

    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        if let Some(status) = self.status(cx) {
            blocks.push(("", status));
        }
        if let Some(error) = &self.error {
            blocks.push((
                "",
                Callout::new("storage-error", Tone::Destructive, error.clone()).into_any_element(),
            ));
        }
        blocks.extend(self.sections(cx));
        blocks
    }

    fn ready(&self, _cx: &App) -> bool {
        !self.loading
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
