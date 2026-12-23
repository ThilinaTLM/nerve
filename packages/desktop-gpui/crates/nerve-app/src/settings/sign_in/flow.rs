//! One sign-in flow, of an account or a model provider (the web's
//! `OAuthFlowSession`): the daemon runs it; this follows it by polling,
//! answers what it asks and cancels it. Answers are sent and not kept.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use serde_json::{Value, json};

use crate::settings::api::{Method, SettingsApi};

pub struct SignIn {
    api: Rc<dyn SettingsApi>,
    /// The call that starts the flow, run again by Try again.
    start: (Method, Value),
    /// `OAuthFlowInfo`, as the daemon sent it.
    flow: Option<Value>,
    busy: bool,
    error: Option<String>,
    failures: u32,
    /// Replacing or dropping it stops the poll.
    poll: Option<Task<()>>,
    generation: u64,
}

pub fn active(flow: &Value) -> bool {
    flow["state"] == "active"
}

impl SignIn {
    pub fn account(api: Rc<dyn SettingsApi>, kind: &str, id: &str, cx: &mut Context<Self>) -> Self {
        let start = (Method::AccountsSignIn, json!({ "kind": kind, "id": id }));
        Self::new(api, start, cx)
    }

    pub fn provider(api: Rc<dyn SettingsApi>, provider: &str, cx: &mut Context<Self>) -> Self {
        let start = (Method::ProviderSignIn, json!({ "provider": provider }));
        Self::new(api, start, cx)
    }

    fn new(api: Rc<dyn SettingsApi>, start: (Method, Value), cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            api,
            start,
            flow: None,
            busy: false,
            error: None,
            failures: 0,
            poll: None,
            generation: 0,
        };
        this.start(cx);
        cx.on_release(|this, cx| this.cancel(cx)).detach();
        this
    }

    pub fn flow(&self) -> Option<&Value> {
        self.flow.as_ref()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn succeeded(&self) -> bool {
        self.flow
            .as_ref()
            .is_some_and(|f| f["state"] == "succeeded")
    }

    /// The interaction id a typed answer goes to, with the answer's type.
    pub fn asks_text(&self) -> Option<(&'static str, String)> {
        let flow = self.flow.as_ref().filter(|f| active(f))?;
        let interaction = &flow["interaction"];
        let (kind, id) = match interaction["type"].as_str()? {
            "text_input" => ("text", &interaction["interactionId"]),
            "browser" => (
                "manual_redirect",
                &interaction["manualEntry"]["interactionId"],
            ),
            _ => return None,
        };
        Some((kind, id.as_str()?.to_string()))
    }

    /// Cancels a flow that still waits for the user.
    pub fn cancel(&mut self, cx: &mut gpui::App) {
        self.generation += 1;
        self.poll = None;
        if let Some(flow) = self.flow.take().filter(active) {
            let reply = self
                .api
                .call(Method::FlowCancel, json!({ "flowId": flow["flowId"] }));
            cx.spawn(async move |_| {
                let _ = reply.await;
            })
            .detach();
        }
    }

    /// Starts the flow, or starts it again after it failed.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.cancel(cx);
        let generation = self.generation;
        self.busy = true;
        self.error = None;
        self.failures = 0;
        let (method, params) = self.start.clone();
        let reply = self.api.call(method, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.busy = false;
                match result {
                    Ok(reply) => this.follow(reply["flow"].clone(), cx),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn follow(&mut self, flow: Value, cx: &mut Context<Self>) {
        self.flow = Some(flow);
        self.schedule(cx);
        cx.notify();
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.flow.as_ref().filter(|f| active(f)) else {
            self.poll = None;
            return;
        };
        let id = flow["flowId"].clone();
        let delay = Duration::from_millis((1000u64 << self.failures.min(3)).min(5000));
        let generation = self.generation;
        self.poll = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let Ok(reply) = this.update(cx, |this, _| {
                this.api.call(Method::FlowGet, json!({ "flowId": id }))
            }) else {
                return;
            };
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(flow) => {
                        this.error = None;
                        this.failures = 0;
                        this.follow(flow, cx);
                    }
                    Err(error) => {
                        this.failures += 1;
                        this.error = Some(format!("Could not refresh login status: {error}"));
                        this.schedule(cx);
                        cx.notify();
                    }
                }
            });
        }));
    }

    /// Sends a choice (`select`) or what was typed.
    pub fn respond(&mut self, response: Value, cx: &mut Context<Self>) {
        let Some(flow) = self.flow.as_ref().filter(|f| active(f) && !self.busy) else {
            return;
        };
        let params = json!({ "flowId": flow["flowId"], "response": response });
        let generation = self.generation;
        self.busy = true;
        self.error = None;
        cx.notify();
        let reply = self.api.call(Method::FlowRespond, params);
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.busy = false;
                match result {
                    Ok(flow) => this.follow(flow, cx),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "tests/flow.rs"]
mod tests;
