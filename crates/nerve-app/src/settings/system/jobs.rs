//! Settings › Jobs (the web's `BackgroundJobsSettingsPage`): what the daemon
//! does on its own, kept current by `backgroundJobs.changed`.

use std::rc::Rc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui::{
    AnyElement, Context, EventEmitter, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Task, Window, div,
};
use nerve_ui::components::{
    Badge, Callout, EmptyState, IconButton, PageItem, PageList, SettingsSection,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use crate::hub::HubEvent;
use crate::settings::api::{Method, SettingsApi};
use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};

/// "in 4 min", "2 h ago". `happened` is a past moment, which clock skew cannot
/// put in the future.
fn job_time(iso: &str, now: DateTime<Utc>, happened: bool) -> String {
    let Ok(at) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_string();
    };
    let mut delta = (at.with_timezone(&Utc) - now).num_milliseconds();
    if happened {
        delta = delta.min(0);
    }
    let minutes = (delta.abs() as f64 / 60_000.).round() as i64;
    if minutes < 1 {
        return if delta > 0 {
            "in under a minute"
        } else {
            "just now"
        }
        .into();
    }
    let part = |per: i64| (minutes as f64 / per as f64).round() as i64;
    let span = if minutes < 60 {
        format!("{minutes} min")
    } else if minutes < 1440 {
        format!("{} h", part(60))
    } else {
        format!("{} d", part(1440))
    };
    if delta > 0 {
        format!("in {span}")
    } else {
        format!("{span} ago")
    }
}

/// What the last run did and when the next one is.
fn run_line(job: &Value, now: DateTime<Utc>) -> String {
    let run = &job["lastRun"];
    let mut line = if job["status"] == "running" {
        "Running now".to_string()
    } else if run.is_object() {
        let started = run["startedAt"].as_str().unwrap_or_default();
        let mut line = format!("Last run {}", job_time(started, now, true));
        if run["outcome"]["ok"] == true
            && let Some(summary) = run["outcome"]["summary"].as_str()
            && !summary.is_empty()
        {
            line = format!("{line}: {summary}");
        }
        line
    } else {
        "Not run yet".to_string()
    };
    if let Some(next) = job["nextRun"].as_str() {
        line = format!("{line} · Next run {}", job_time(next, now, false));
    }
    line
}

pub struct JobsPage {
    api: Rc<dyn SettingsApi>,
    jobs: Vec<Value>,
    loading: bool,
    error: Option<String>,
    /// Ages the relative times.
    _tick: Task<()>,
    _subscription: Subscription,
}

impl EventEmitter<PageEvent> for JobsPage {}

impl JobsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = ctx.documents.read(cx).hub().clone();
        let api = ctx.documents.read(cx).api();
        let subscription = cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
            HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
            HubEvent::WorkbenchNotice { event_type, data }
                if event_type == "backgroundJobs.changed" =>
            {
                this.upsert(data["job"].clone(), cx)
            }
            _ => {}
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(15))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let mut this = Self {
            api,
            jobs: Vec::new(),
            loading: true,
            error: None,
            _tick: tick,
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let reply = self.api.call(Method::JobsList, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(value) => {
                        this.jobs = value["jobs"].as_array().cloned().unwrap_or_default();
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn upsert(&mut self, job: Value, cx: &mut Context<Self>) {
        if !job.is_object() {
            return;
        }
        match self.jobs.iter_mut().find(|j| j["id"] == job["id"]) {
            Some(slot) => *slot = job,
            None => self.jobs.push(job),
        }
        cx.notify();
    }

    fn run(&mut self, id: String, cx: &mut Context<Self>) {
        self.error = None;
        let reply = self.api.call(Method::JobsRun, json!({ "jobId": id }));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(value) => this.upsert(value["job"].clone(), cx),
                Err(error) => {
                    this.error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl SettingsPage for JobsPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        if let Some(error) = &self.error {
            let callout = Callout::new("jobs-error", Tone::Destructive, error.clone());
            blocks.push(("", callout.into_any_element()));
        }
        let now = Utc::now();
        let muted = cx.theme().colors.text.muted;
        let list = if self.loading {
            EmptyState::new("Loading…", "").card().into_any_element()
        } else if self.jobs.is_empty() {
            EmptyState::new(
                "No background jobs",
                "Nothing runs in the background right now.",
            )
            .card()
            .into_any_element()
        } else {
            let rows = self.jobs.iter().map(|job| {
                let text = |key: &str| job[key].as_str().unwrap_or_default().to_string();
                let id = text("id");
                let label = text("label");
                let status = text("status");
                let mut item =
                    PageItem::new(SharedString::from(format!("job-{id}")), label.clone())
                        .icon(IconName::Timer)
                        .no_chevron();
                match status.as_str() {
                    "running" => item = item.badge(Badge::new("Running").tone(Tone::Info)),
                    "failing" => item = item.badge(Badge::new("Failing").tone(Tone::Warning)),
                    _ => {}
                }
                // Under the title, where the text wraps instead of being cut off.
                let failure = (status == "failing" && job["lastRun"]["outcome"]["ok"] == false)
                    .then(|| job["lastRun"]["outcome"]["error"].as_str())
                    .flatten()
                    .map(|error| {
                        div()
                            .text_color(cx.theme().status(Tone::Warning).fg)
                            .child(format!("Last run failed: {error}"))
                    });
                let below = div()
                    .v_flex()
                    .text_role(TextRole::Caption)
                    .text_color(muted)
                    .child(text("description"))
                    .children(failure)
                    .child(run_line(job, now));
                item.below(below).action(
                    IconButton::new(
                        SharedString::from(format!("job-{id}-run")),
                        IconName::Play,
                        format!("Run {label} now"),
                    )
                    .disabled(status == "running")
                    .on_click(cx.listener(move |this, _, _, cx| this.run(id.clone(), cx))),
                )
            });
            PageList::new("jobs", "Background jobs")
                .rows(rows.collect::<Vec<_>>())
                .into_any_element()
        };
        let section = SettingsSection::new("jobs-section", "Jobs")
            .description("Work the daemon does on its own while it runs, one job at a time.")
            .bare()
            .row(list);
        blocks.push(("jobs", section.into_any_element()));
        blocks
    }

    fn ready(&self, _cx: &gpui::App) -> bool {
        !self.loading
    }
}

#[cfg(test)]
#[path = "tests/jobs.rs"]
mod tests;
