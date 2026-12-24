//! The review of one item on its Settings page (the web's
//! `ConfigurationItemReview`): what `configuration.review` says about it, and
//! the decision on exactly that version.

use std::rc::Rc;

use gpui::{App, Context, Entity, EventEmitter, Subscription};
use nerve_client::contracts::{
    ConfigurationReviewDetail as Detail, ConfigurationReviewTarget, TrustState,
};
use serde_json::{Value, json};

use super::api::{Method, SettingsApi};
use crate::hub::{Hub, HubEvent};

pub const STALE_REVIEW_NOTICE: &str =
    "It changed while you were reviewing it. Review it again before you decide.";

pub enum ItemReviewEvent {
    /// Declined or revoked here: the item's state changed.
    Decided,
}

pub struct ItemReview {
    hub: Entity<Hub>,
    api: Rc<dyn SettingsApi>,
    target: ConfigurationReviewTarget,
    detail: Option<Detail>,
    /// Bumped per read and decision; late answers are dropped.
    generation: u64,
    loading: bool,
    busy: bool,
    notice: Option<String>,
    error: Option<String>,
    /// The long source list is expanded.
    all_sources: bool,
    _subscription: Subscription,
}

impl EventEmitter<ItemReviewEvent> for ItemReview {}

impl ItemReview {
    pub fn new(
        hub: Entity<Hub>,
        api: Rc<dyn SettingsApi>,
        target: ConfigurationReviewTarget,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
            // A decision made in the review dialog.
            HubEvent::WorkbenchNotice { event_type, .. }
                if event_type == "configuration.decided" =>
            {
                this.notice = None;
                this.error = None;
                this.load(cx);
            }
            HubEvent::Connected => this.load(cx),
            _ => {}
        });
        let mut this = Self {
            hub,
            api,
            target,
            detail: None,
            generation: 0,
            loading: false,
            busy: false,
            notice: None,
            error: None,
            all_sources: false,
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    pub fn detail(&self) -> Option<&Detail> {
        self.detail.as_ref()
    }

    pub fn state(&self) -> Option<TrustState> {
        self.detail.as_ref().map(|d| d.state)
    }

    pub fn changed_since_decision(&self) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|d| d.changed_since_decision)
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn all_sources(&self) -> bool {
        self.all_sources
    }

    pub fn toggle_sources(&mut self, cx: &mut Context<Self>) {
        self.all_sources = !self.all_sources;
        cx.notify();
    }

    /// The project whose files a source path opens in.
    pub fn source_project(&self, cx: &App) -> Option<String> {
        self.target
            .project_id
            .as_ref()
            .map(|id| id.to_string())
            .or_else(|| self.hub.read(cx).selected_project(cx).map(str::to_string))
    }

    pub fn hub(&self) -> &Entity<Hub> {
        &self.hub
    }

    /// The content changed while the user was deciding.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Reads the item again; what was read stays until the reply.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        let reply = self.api.call(Method::Review, json!(self.target));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.loading = false;
                match result.and_then(parse) {
                    Ok(detail) => this.show(detail),
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show(&mut self, detail: Detail) {
        // A problem belongs to the content it was about.
        if self
            .detail
            .as_ref()
            .is_none_or(|old| *old.digest != *detail.digest)
        {
            self.notice = None;
            self.error = None;
        }
        self.detail = Some(detail);
    }

    /// Opens the review dialog, which is where Trust is confirmed.
    pub fn trust(&self, cx: &mut Context<Self>) {
        let target = self.target.clone();
        self.hub
            .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
    }

    /// Declines a waiting item, or revokes a trusted one, on the digest that
    /// was read.
    pub fn decline(&mut self, cx: &mut Context<Self>) {
        let Some(digest) = self
            .detail
            .as_ref()
            .filter(|_| !self.busy)
            .map(|d| d.digest.to_string())
        else {
            return;
        };
        self.busy = true;
        self.generation += 1;
        self.error = None;
        self.notice = None;
        cx.notify();
        let target = json!(self.target);
        let decide = self.api.call(
            Method::Decide,
            json!({ "target": target, "digest": digest, "trusted": false }),
        );
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match decide.await.and_then(parse) {
                Ok(detail) => Ok((detail, false)),
                // A refusal is usually a stale digest: show the current
                // content instead.
                Err(error) => match api.call(Method::Review, target).await.and_then(parse) {
                    Ok(current) if *current.digest != *digest => Ok((current, true)),
                    _ => Err(error),
                },
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.loading = false;
                match outcome {
                    Ok((detail, stale)) => {
                        this.show(detail);
                        this.notice = stale.then(|| STALE_REVIEW_NOTICE.to_string());
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.emit(ItemReviewEvent::Decided);
                cx.notify();
            });
        })
        .detach();
    }
}

fn parse(value: Value) -> Result<Detail, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}
