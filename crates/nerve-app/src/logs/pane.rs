//! The logs tab's view: a filter bar over the records, newest first, loading
//! older ones as the end comes near.

use std::collections::HashSet;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, HighlightStyle,
    InteractiveElement, IntoElement, ListAlignment, ListState, ParentElement, Render, SharedString,
    Styled, StyledText, Subscription, Task, Window, div, list, px, rems,
};
use nerve_client::contracts::ApplicationLogRecord;
use nerve_client::contracts::operations::ApplicationLogPrune;
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions, Select};
use nerve_ui::prelude::*;

use super::entry;
use super::model::LogsModel;
use crate::hub::{Hub, HubEvent};
use crate::notifications::Level;

/// Typing in the filter waits this long before it asks the server.
const FILTER_DELAY: Duration = Duration::from_millis(250);
/// Rows left below the window when the next page is asked for.
const NEAR_END: usize = 8;
const ALL: &str = "all";

pub struct LogsPane {
    hub: Entity<Hub>,
    model: LogsModel,
    contains: Entity<TextArea>,
    /// Records whose details are open, by id.
    expanded: HashSet<String>,
    list: ListState,
    filter_timer: Option<Task<()>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl LogsPane {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let contains = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Find in logs")
                .accessible_name("Find in logs")
                .tab_stop()
        });
        let subscriptions = vec![
            cx.subscribe(&contains, |this, input, event: &TextAreaEvent, cx| {
                if matches!(event, TextAreaEvent::Changed) {
                    let text = input.read(cx).text().to_string();
                    if text != this.model.contains {
                        this.model.contains = text;
                        this.model.invalidate();
                        this.schedule_refresh(cx);
                    }
                }
            }),
            cx.subscribe(&hub, |this, _, event: &HubEvent, cx| {
                if matches!(event, HubEvent::Connected) {
                    this.refresh(cx);
                }
            }),
        ];
        let list = ListState::new(0, ListAlignment::Top, px(400.));
        let this = cx.weak_entity();
        // The list calls this inside its own borrow: act after it returns.
        list.set_scroll_handler(move |event, _, cx| {
            if event.visible_range.end + NEAR_END < event.count {
                return;
            }
            let this = this.clone();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    // A failed page waits for Retry.
                    if this.model.history_error.is_none() {
                        this.load_earlier(cx);
                    }
                });
            });
        });
        let mut this = Self {
            hub,
            model: LogsModel::default(),
            contains,
            expanded: HashSet::new(),
            list,
            filter_timer: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// One row per record, and the line about the end of the list; rows before
    /// `from` are unchanged.
    fn sync_list(&mut self, from: usize, cx: &mut Context<Self>) {
        let count = self.model.rows.len() + 1;
        let old = self.list.item_count();
        if from == 0 || old == 0 {
            self.list.reset(count);
        } else {
            let from = from.min(old).min(count);
            self.list.splice(from..old, count - from);
        }
        cx.notify();
    }

    fn schedule_refresh(&mut self, cx: &mut Context<Self>) {
        self.filter_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FILTER_DELAY).await;
            let _ = this.update(cx, |this, cx| this.refresh(cx));
        }));
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.filter_timer = None;
        let (generation, query) = self.model.start_refresh();
        let target = self.hub.read(cx).daemon.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { nerve_client::application_logs(&target, &query).await },
                )
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = this.update(cx, |this, cx| {
                let loaded = result.is_ok();
                this.model.finish_refresh(generation, result);
                let ids: HashSet<&str> = this.model.rows.iter().map(|r| r.id.as_str()).collect();
                this.expanded.retain(|id| ids.contains(id.as_str()));
                if loaded {
                    this.sync_list(0, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
        if self.list.item_count() == 0 {
            self.sync_list(0, cx);
        }
        cx.notify();
    }

    fn load_earlier(&mut self, cx: &mut Context<Self>) {
        let Some((generation, query)) = self.model.start_earlier() else {
            return;
        };
        let target = self.hub.read(cx).daemon.clone();
        let from = self.model.rows.len();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { nerve_client::application_logs(&target, &query).await },
                )
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = this.update(cx, |this, cx| {
                this.model.finish_earlier(generation, result);
                this.sync_list(from, cx);
            });
        })
        .detach();
        self.sync_list(from, cx);
    }

    fn prune(&mut self, cx: &mut Context<Self>) {
        let request = self.model.filters();
        let client = self.hub.read(cx).client();
        self.model.pruning = true;
        self.model.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = client.request::<ApplicationLogPrune>(&request).await;
            let _ = this.update(cx, |this, cx| {
                this.model.pruning = false;
                match result {
                    Ok(reply) => {
                        this.expanded.clear();
                        let noun = if reply.pruned == 1 {
                            "log entry"
                        } else {
                            "log entries"
                        };
                        let text = format!("Pruned {} {noun}.", reply.pruned);
                        this.hub
                            .update(cx, |hub, cx| hub.notify(Level::Info, "Logs", text, cx));
                        this.refresh(cx);
                    }
                    Err(e) => this.model.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_prune(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = cx.entity();
        let title = if self.model.filtered() {
            ("Prune matching logs?", "Prune matching logs")
        } else {
            ("Prune all logs?", "Prune all logs")
        };
        let description = self.model.prune_description();
        let dialog = cx.new(|cx| PruneDialog {
            pane,
            title,
            description,
            focus: cx.focus_handle(),
        });
        ModalLayer::open(dialog, ModalOptions::default(), window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn choose(
        &self,
        id: &'static str,
        name: &'static str,
        all: &'static str,
        values: Vec<String>,
        chosen: Option<String>,
        set: fn(&mut LogsModel, Option<String>),
        cx: &mut Context<Self>,
    ) -> Select {
        let this = cx.entity();
        let options: Vec<(SharedString, SharedString)> = std::iter::once((ALL.into(), all.into()))
            .chain(values.into_iter().map(|v| (v.clone().into(), v.into())))
            .collect();
        let chosen = chosen.unwrap_or_else(|| ALL.into());
        Select::new(id, name, options, chosen).on_change(move |value, _, cx| {
            let value = (value.as_ref() != ALL).then(|| value.to_string());
            this.update(cx, |this, cx| {
                set(&mut this.model, value);
                this.model.invalidate();
                this.refresh(cx);
            })
        })
    }

    fn filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let model = &self.model;
        let level = self.choose(
            "logs-level",
            "Level",
            "All levels",
            ["debug", "info", "warn", "error"].map(String::from).into(),
            model.level.as_ref().map(ToString::to_string),
            |m, v| m.level = v.and_then(|v| serde_json::from_value(v.into()).ok()),
            cx,
        );
        let source = self.choose(
            "logs-source",
            "Source",
            "All sources",
            ["orchestrator", "desktop", "web", "cli"]
                .map(String::from)
                .into(),
            model.source.as_ref().map(ToString::to_string),
            |m, v| m.source = v.and_then(|v| serde_json::from_value(v.into()).ok()),
            cx,
        );
        let component = self.choose(
            "logs-component",
            "Component",
            "All components",
            model.components(),
            Some(model.component.clone()).filter(|c| !c.is_empty()),
            |m, v| m.component = v.unwrap_or_default(),
            cx,
        );
        let busy = model.loading || model.pruning;
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .px_2()
            .py_1()
            .child(level)
            .child(source)
            .child(component)
            .child(
                div()
                    .flex_1()
                    .min_w(rems(10.))
                    .child(TextInput::new(&self.contains)),
            )
            .when(model.filtered(), |el| {
                el.child(
                    Button::new("logs-clear", "Clear filters").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.model.level = None;
                            this.model.source = None;
                            this.model.component.clear();
                            this.model.contains.clear();
                            this.contains.update(cx, |input, cx| input.set_text("", cx));
                            this.model.invalidate();
                            this.refresh(cx);
                        },
                    )),
                )
            })
            .child(
                IconButton::new("logs-refresh", IconName::RefreshCw, "Refresh")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .child(
                IconButton::new("logs-copy", IconName::Copy, "Copy loaded logs")
                    .disabled(model.rows.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(entry::serialize(
                            &this.model.rows,
                        )))
                    })),
            )
            .child(
                IconButton::new(
                    "logs-prune",
                    IconName::Trash2,
                    if model.filtered() {
                        "Prune matching logs"
                    } else {
                        "Prune all logs"
                    },
                )
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_prune(window, cx))),
            )
            .into_any_element()
    }

    /// The last row: loading, more, or nothing left.
    fn tail(&self, cx: &mut Context<Self>) -> AnyElement {
        let model = &self.model;
        let this = cx.entity();
        let button = |label: &'static str| {
            Button::new("logs-earlier", label)
                .on_click(move |_, _, cx| this.update(cx, |this, cx| this.load_earlier(cx)))
                .into_any_element()
        };
        let line = |text: &'static str| Label::new(text).color(TextColor::Muted).into_any_element();
        let content = if model.rows.is_empty() && model.loading {
            line("Loading logs…")
        } else if model.rows.is_empty() {
            line("No application logs match these filters.")
        } else if model.loading_earlier {
            line("Loading older logs…")
        } else if model.history_error.is_some() {
            button("Could not load older logs. Retry")
        } else if model.has_more_before {
            button("Load older logs")
        } else {
            line("Beginning of retained logs")
        };
        h_flex()
            .w_full()
            .justify_center()
            .py_3()
            .px_4()
            .child(content)
            .into_any_element()
    }

    fn row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(log) = self.model.rows.get(ix) else {
            return self.tail(cx);
        };
        let detail = entry::has_detail(log);
        let open = detail && self.expanded.contains(&log.id);
        let (summary, highlights) = summary(log, cx);
        let id = log.id.clone();
        let toggle = detail.then(|| {
            IconButton::new(
                SharedString::from(format!("log-toggle-{id}")),
                if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                if open {
                    "Collapse log details"
                } else {
                    "Expand log details"
                },
            )
            .size(ControlSize::Compact)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.expanded.remove(&id) {
                    this.expanded.insert(id.clone());
                }
                this.list.splice(ix..ix + 1, 1);
                cx.notify();
            }))
        });
        let details = open.then(|| details(log, cx));
        div()
            .w_full()
            .px_2()
            .py_0p5()
            .text_role(TextRole::Code)
            .child(
                h_flex()
                    .gap_1()
                    .min_w_0()
                    .child(div().flex_none().w(rems(1.25)).children(toggle))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(StyledText::new(summary).with_highlights(highlights)),
                    ),
            )
            .children(details)
            .into_any_element()
    }
}

/// The row's text and the colours of its parts.
fn summary(
    log: &ApplicationLogRecord,
    cx: &App,
) -> (SharedString, Vec<(std::ops::Range<usize>, HighlightStyle)>) {
    let colors = &cx.theme().colors;
    let muted = colors.text.muted;
    let level = log.level.to_string();
    let level_color = match level.as_str() {
        "warn" => colors.warning.fg,
        "error" => colors.destructive.fg,
        "info" => colors.text.default,
        _ => muted,
    };
    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut push = |part: &str, color: Option<gpui::Hsla>| {
        let start = text.len();
        // One line: a message with line breaks reads as one.
        text.push_str(&part.replace('\n', " "));
        if let Some(color) = color {
            highlights.push((
                start..text.len(),
                HighlightStyle {
                    color: Some(color),
                    ..Default::default()
                },
            ));
        }
    };
    push(&time_label(&log.ts), Some(muted));
    push("  ", None);
    push(&level.to_uppercase(), Some(level_color));
    push("  ", None);
    push(&format!("{}/{}", log.source, log.component), Some(muted));
    push("  ", None);
    push(&log.message, None);
    for attribute in entry::summary_attributes(log) {
        push("  ", None);
        push(&format!("{}=", attribute.label), Some(muted));
        push(&attribute.value, None);
    }
    if let Some(ms) = log.duration_ms {
        push(&format!("  {ms}ms"), Some(muted));
    }
    (text.into(), highlights)
}

fn time_label(ts: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(ts).map_or_else(
        |_| ts.to_string(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        },
    )
}

fn details(log: &ApplicationLogRecord, cx: &App) -> AnyElement {
    let muted = cx.theme().colors.text.muted;
    let danger = cx.theme().colors.destructive.fg;
    let line = |item: entry::Entry, error: bool| {
        h_flex()
            .items_start()
            .gap_3()
            .child(
                div()
                    .flex_none()
                    .w(rems(8.))
                    .text_color(if error { danger } else { muted })
                    .child(item.label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(error, |el| el.text_color(danger))
                    .child(item.value),
            )
    };
    v_flex()
        .pl_6()
        .pb_1()
        .gap_0p5()
        .children(
            entry::references(log)
                .into_iter()
                .chain(entry::context_entries(log))
                .map(|item| line(item, false)),
        )
        .children(
            entry::error_entries(log)
                .into_iter()
                .map(|item| line(item, true)),
        )
        .into_any_element()
}

impl Focusable for LogsPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for LogsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let pane = cx.entity();
        v_flex()
            .size_full()
            .min_h_0()
            .track_focus(&self.focus)
            .child(self.filter_bar(cx))
            .children(self.model.error.clone().map(|error| {
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .child(Label::new(error).color(Tone::Destructive))
            }))
            .child(
                list(self.list.clone(), move |ix, _, cx| {
                    pane.update(cx, |this, cx| this.row(ix, cx))
                })
                .flex_1()
                .min_h_0(),
            )
    }
}

struct PruneDialog {
    pane: Entity<LogsPane>,
    /// The dialog's title and its button.
    title: (&'static str, &'static str),
    description: &'static str,
    focus: FocusHandle,
}

impl Focusable for PruneDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PruneDialog {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let pane = self.pane.clone();
        DialogShell::new("logs-prune-dialog", &self.focus, self.title.0)
            .description(self.description)
            .size(DialogSize::Small)
            .footer(
                Button::new("logs-prune-cancel", "Cancel")
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("logs-prune-confirm", self.title.1)
                    .style(ButtonStyle::Filled)
                    .on_click(move |_, window, cx| {
                        pane.update(cx, |pane, cx| pane.prune(cx));
                        ModalLayer::close(window, cx);
                    }),
            )
    }
}
