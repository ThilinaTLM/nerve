//! Port of `domains/auth/sign-in-service.ts`: the flows the UI follows while a model
//! provider or an extension account signs in. One flow per subject at a time; a flow is kept
//! for 15 minutes after it ends.
//!
//! Flows are the contract's `OAuthFlowInfo`, as JSON.

use super::loopback::{LoopbackError, LoopbackListener, listen};
use super::relay::{self, RelayTarget};
use crate::ids::{create_id, now_ms};
use crate::ports::{Notices, PortFuture};
use nerve_compat::{date, text};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::{Mutex, oneshot};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const RETENTION: Duration = Duration::from_secs(15 * 60);
const FAILED: &str = "The login attempt ended before credentials were saved.";

static TLS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("self[_ -]signed|self signed certificate|unable_to_verify|unable to verify|cert[_ -]in[_ -]chain|certificate chain|depth_zero_self_signed_cert|unable_to_get_issuer_cert").expect("pattern")
});
static NETWORK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("fetch failed|etimedout|econnreset|econnrefused|enotfound|eai_again|proxy|tunnel|connect timeout|socket hang up").expect("pattern")
});

const TLS_HINT: &str = "This looks like a TLS certificate trust failure during OAuth token exchange. In corporate proxy environments, make sure the corporate root CA is trusted by Node. Nerve Desktop enables Node system CA trust for owned daemons; if your company provides a PEM bundle, set NODE_EXTRA_CA_CERTS before starting Nerve, then start a fresh login. The authorization code may already be tied to the ended PKCE flow, so retrying with a new login is safer than pasting a stale code after this failure.";
const NETWORK_HINT: &str = "This looks like a network or proxy failure during OAuth token exchange. Ensure HTTPS_PROXY/HTTP_PROXY and NO_PROXY are available to the Nerve process, then start a fresh login. When starting a fresh login, use device-code login or paste the final redirect URL if that option is offered.";

/// The message of a failed sign-in, with advice for certificate and network failures.
pub fn failure_detail(message: &str) -> String {
    let normalized = text::to_lower_case(message);
    let hint = if TLS.is_match(&normalized) {
        TLS_HINT
    } else if NETWORK.is_match(&normalized) {
        NETWORK_HINT
    } else {
        return message.to_owned();
    };
    format!("{message}\n\n{hint}")
}

/// The key of the one flow at a time of an extension account.
pub fn account_subject(account_id: &str) -> String {
    format!("account:{account_id}")
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct SignInError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub retryable: bool,
}

fn error(status: u16, code: &'static str, message: impl Into<String>) -> SignInError {
    SignInError {
        status,
        code,
        message: message.into(),
        retryable: false,
    }
}

fn not_found() -> SignInError {
    error(404, "OAUTH_FLOW_NOT_FOUND", "OAuth flow not found.")
}

fn mismatch() -> SignInError {
    error(
        409,
        "OAUTH_PROMPT_MISMATCH",
        "OAuth flow is not waiting for that response.",
    )
}

/// What a client answers a flow with.
#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum FlowResponse {
    Select {
        interaction_id: String,
        selected_id: String,
    },
    Text {
        interaction_id: String,
        value: String,
    },
    ManualRedirect {
        interaction_id: String,
        value: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Expected {
    Select(HashSet<String>),
    Text { allow_empty: bool },
    Authorization,
}

struct Pending {
    interaction_id: String,
    expected: Expected,
    reply: oneshot::Sender<String>,
}

struct Flow {
    info: Map<String, Value>,
    subject: String,
    name: String,
    is_account: bool,
    cancel: CancellationToken,
    /// Fires only when the flow is cancelled or broken, not when it ends by itself,
    /// which may happen while a pasted redirect still waits for its answer.
    aborted: CancellationToken,
    pending: Option<Pending>,
    relay: Option<(String, RelayTarget)>,
    ended_at: Option<Instant>,
}

impl Flow {
    fn active(&self) -> bool {
        self.ended_at.is_none()
    }

    fn id(&self) -> &str {
        self.info["flowId"].as_str().unwrap_or_default()
    }
}

#[derive(Default)]
struct State {
    flows: HashMap<String, Flow>,
    /// Subject to the flow that holds it.
    active: HashMap<String, String>,
    /// Local callback to the flow whose sign-in uses it.
    callbacks: HashMap<String, String>,
}

struct Inner {
    /// Held while a notice is published, so clients see the changes in order.
    state: Mutex<State>,
    notices: Arc<dyn Notices>,
}

#[derive(Clone)]
pub struct SignInService {
    inner: Arc<Inner>,
}

fn timestamp() -> String {
    date::to_iso_string(now_ms() as i64).unwrap_or_default()
}

fn callback_key(target: &RelayTarget) -> String {
    Url::parse(&target.redirect_uri).map_or_else(
        |_| target.redirect_uri.clone(),
        |url| format!("{}{}", url.origin().ascii_serialization(), url.path()),
    )
}

impl State {
    fn prune(&mut self) {
        self.flows
            .retain(|_, flow| flow.ended_at.is_none_or(|at| at.elapsed() <= RETENTION));
    }

    fn release(&mut self, flow_id: &str) {
        self.active.retain(|_, owner| owner != flow_id);
        self.callbacks.retain(|_, owner| owner != flow_id);
        if let Some(flow) = self.flows.get_mut(flow_id) {
            // Listeners and prompts of the flow end with its token.
            flow.cancel.cancel();
            flow.pending = None;
            flow.relay = None;
        }
    }
}

impl SignInService {
    pub fn new(notices: Arc<dyn Notices>) -> SignInService {
        SignInService {
            inner: Arc::new(Inner {
                state: Mutex::default(),
                notices,
            }),
        }
    }

    pub async fn get(&self, flow_id: &str) -> Result<Value, SignInError> {
        let mut state = self.inner.state.lock().await;
        state.prune();
        let flow = state.flows.get(flow_id).ok_or_else(not_found)?;
        Ok(flow.info.clone().into())
    }

    /// Starts a flow. `login` performs the sign-in with the interaction and resolves when
    /// the credentials are saved; `succeeded` runs once after the flow succeeded. A
    /// `subject` with an `account` is an extension account and ends after ten minutes.
    pub async fn start<Login, Succeeded>(
        &self,
        subject: &str,
        name: &str,
        account: Option<(&str, &str)>,
        login: Login,
        succeeded: Succeeded,
    ) -> Result<Value, SignInError>
    where
        Login:
            FnOnce(SignInInteraction) -> PortFuture<'static, Result<(), String>> + Send + 'static,
        Succeeded: FnOnce(Value) -> PortFuture<'static, ()> + Send + 'static,
    {
        let mut state = self.inner.state.lock().await;
        state.prune();
        // A flow that ended but is still publishing its success does not block.
        let running = state.active.get(subject).and_then(|id| state.flows.get(id));
        if running.is_some_and(Flow::active) {
            let label = if account.is_some() {
                format!("Sign-in of \"{name}\"")
            } else {
                format!("OAuth login for {subject}")
            };
            return Err(error(
                409,
                "OAUTH_FLOW_ACTIVE",
                format!("{label} is already active."),
            ));
        }
        let flow_id = create_id("authflow");
        let created = timestamp();
        let mut info = Map::new();
        info.insert("flowId".into(), flow_id.clone().into());
        info.insert("provider".into(), subject.into());
        info.insert("providerName".into(), name.into());
        if let Some((kind, id)) = account {
            info.insert("account".into(), json!({ "kind": kind, "id": id }));
        }
        info.insert("state".into(), "active".into());
        info.insert("interaction".into(), json!({ "type": "starting" }));
        info.insert("createdAt".into(), created.clone().into());
        info.insert("updatedAt".into(), created.into());
        let cancel = CancellationToken::new();
        let flow = Flow {
            info: info.clone(),
            subject: subject.to_owned(),
            name: name.to_owned(),
            is_account: account.is_some(),
            cancel: cancel.clone(),
            pending: None,
            aborted: CancellationToken::new(),
            relay: None,
            ended_at: None,
        };
        state.flows.insert(flow_id.clone(), flow);
        state.active.insert(subject.to_owned(), flow_id.clone());
        self.publish(&state, &flow_id).await;
        drop(state);

        if account.is_some() {
            let service = self.clone();
            let (flow_id, ended) = (flow_id.clone(), cancel.clone());
            tokio::spawn(async move {
                tokio::select! {
                    () = ended.cancelled() => {}
                    () = tokio::time::sleep(ACCOUNT_TIMEOUT) => {
                        service.abort(&flow_id).await;
                        service.fail(&flow_id, "Sign-in timed out.").await;
                    }
                }
            });
        }
        let interaction = SignInInteraction {
            service: self.clone(),
            flow_id: flow_id.clone(),
            cancel,
            failure: Arc::default(),
        };
        let service = self.clone();
        tokio::spawn(async move {
            let failure = interaction.failure.clone();
            let token = interaction.cancel.clone();
            let result = login(interaction).await;
            // An event that could not be handled decides how the flow ended.
            let notified = failure.lock().unwrap().take();
            match notified.map_or(result, Err) {
                Err(message) => service.fail(&flow_id, &message).await,
                Ok(()) if token.is_cancelled() => service.fail(&flow_id, "Login cancelled").await,
                Ok(()) => {
                    if let Some(info) = service.succeed(&flow_id).await {
                        succeeded(info).await;
                        service.inner.state.lock().await.release(&flow_id);
                    }
                }
            }
        });
        Ok(info.into())
    }

    async fn publish(&self, state: &State, flow_id: &str) {
        if let Some(flow) = state.flows.get(flow_id) {
            let data = json!({ "flow": flow.info.clone() });
            self.inner
                .notices
                .publish("auth.oauth_flow_updated", data)
                .await;
        }
    }

    /// Ends an active flow with `outcome` and its members.
    async fn end(
        &self,
        state: &mut State,
        flow_id: &str,
        outcome: &str,
        more: Option<(&str, Value)>,
    ) {
        let Some(flow) = state.flows.get_mut(flow_id) else {
            return;
        };
        for name in ["state", "interaction", "updatedAt"] {
            flow.info.shift_remove(name);
        }
        let created = flow.info.shift_remove("createdAt").unwrap_or_default();
        flow.info.insert("createdAt".into(), created);
        flow.info.insert("updatedAt".into(), timestamp().into());
        flow.info.insert("state".into(), outcome.into());
        if let Some((name, value)) = more {
            flow.info.insert(name.into(), value);
        }
        flow.ended_at = Some(Instant::now());
        self.publish(state, flow_id).await;
    }

    async fn abort(&self, flow_id: &str) {
        if let Some(flow) = self.inner.state.lock().await.flows.get(flow_id) {
            flow.aborted.cancel();
        }
    }

    async fn succeed(&self, flow_id: &str) -> Option<Value> {
        let mut state = self.inner.state.lock().await;
        let flow = state.flows.get(flow_id).filter(|flow| flow.active())?;
        let message = format!("Connected to {}.", flow.name);
        let more = Some(("successMessage", Value::from(message)));
        self.end(&mut state, flow_id, "succeeded", more).await;
        state
            .flows
            .get(flow_id)
            .map(|flow| flow.info.clone().into())
    }

    async fn fail(&self, flow_id: &str, message: &str) {
        let mut state = self.inner.state.lock().await;
        let Some(flow) = state.flows.get(flow_id).filter(|flow| flow.active()) else {
            return;
        };
        let (subject, is_account) = (flow.subject.clone(), flow.is_account);
        let detail = failure_detail(message);
        let mut failure = json!({ "message": FAILED });
        if !detail.is_empty() {
            failure["detail"] = detail.into();
        }
        self.end(&mut state, flow_id, "failed", Some(("failure", failure)))
            .await;
        if !is_account && let Some(flow) = state.flows.get(flow_id) {
            let data = json!({ "provider": subject, "flow": flow.info.clone() });
            self.inner
                .notices
                .publish("auth.oauth_login_failed", data)
                .await;
        }
        state.release(flow_id);
    }

    pub async fn cancel(&self, flow_id: &str) -> Result<Value, SignInError> {
        let mut state = self.inner.state.lock().await;
        state.prune();
        let flow = state.flows.get(flow_id).ok_or_else(not_found)?;
        if flow.active() {
            flow.cancel.cancel();
            flow.aborted.cancel();
            self.end(&mut state, flow_id, "cancelled", None).await;
            state.release(flow_id);
        }
        let flow = state.flows.get(flow_id).ok_or_else(not_found)?;
        Ok(flow.info.clone().into())
    }

    pub async fn respond(
        &self,
        flow_id: &str,
        response: FlowResponse,
    ) -> Result<Value, SignInError> {
        let mut state = self.inner.state.lock().await;
        state.prune();
        let flow = state.flows.get_mut(flow_id).ok_or_else(not_found)?;
        let info: Value = flow.info.clone().into();
        if !flow.active() {
            return Ok(info);
        }
        let (interaction_id, value) = match response {
            FlowResponse::ManualRedirect {
                interaction_id,
                value,
            } => {
                let manual = &info["interaction"]["manualEntry"];
                if manual["interactionId"] != interaction_id.as_str() {
                    return Err(mismatch());
                }
                if manual["acceptedInput"] != "authorization_input" {
                    let Some((id, target)) = flow.relay.clone() else {
                        return Err(mismatch());
                    };
                    if id != interaction_id {
                        return Err(mismatch());
                    }
                    let cancel = flow.aborted.clone();
                    drop(state);
                    deliver(&target, &value, cancel).await?;
                    return self.get(flow_id).await;
                }
                let waits = flow.pending.as_ref().is_some_and(|pending| {
                    pending.expected == Expected::Authorization
                        && pending.interaction_id == interaction_id
                });
                if !waits {
                    return Err(mismatch());
                }
                (interaction_id, value)
            }
            FlowResponse::Select {
                interaction_id,
                selected_id,
            } => {
                let pending = flow.pending.as_ref();
                let pending = pending.filter(|pending| pending.interaction_id == interaction_id);
                let Some(pending) = pending else {
                    return Err(mismatch());
                };
                if !matches!(&pending.expected, Expected::Select(options) if options.contains(&selected_id))
                {
                    return Err(error(
                        400,
                        "OAUTH_OPTION_INVALID",
                        "The selected OAuth option is not available.",
                    ));
                }
                (interaction_id, selected_id)
            }
            FlowResponse::Text {
                interaction_id,
                value,
            } => {
                let pending = flow.pending.as_ref();
                let pending = pending.filter(|pending| pending.interaction_id == interaction_id);
                let Some(Expected::Text { allow_empty }) = pending.map(|pending| &pending.expected)
                else {
                    return Err(mismatch());
                };
                if !allow_empty && text::trim(&value).is_empty() {
                    return Err(error(
                        400,
                        "OAUTH_RESPONSE_REQUIRED",
                        "A response is required.",
                    ));
                }
                (interaction_id, value)
            }
        };
        if let Some(pending) = flow.pending.take()
            && pending.interaction_id == interaction_id
        {
            let _ = pending.reply.send(value);
        }
        Ok(info)
    }
}

async fn deliver(
    target: &RelayTarget,
    pasted: &str,
    cancel: CancellationToken,
) -> Result<(), SignInError> {
    relay::validate_redirect(target, pasted)
        .map_err(|cause| error(400, "OAUTH_REDIRECT_INVALID", cause.to_string()))?;
    let failure = match relay::relay(target, pasted, cancel).await {
        Ok(status) if status < 400 => return Ok(()),
        Ok(status) => format!("The local OAuth callback returned {status}."),
        Err(cause) => cause.to_string(),
    };
    Err(SignInError {
        retryable: true,
        ..error(
            502,
            "OAUTH_CALLBACK_UNREACHABLE",
            format!("Could not deliver the redirect to the local OAuth callback: {failure}"),
        )
    })
}

/// What a sign-in does with its flow: show events, ask the user and listen for a redirect.
#[derive(Clone)]
pub struct SignInInteraction {
    service: SignInService,
    flow_id: String,
    /// Fires when the flow ends or is cancelled.
    pub cancel: CancellationToken,
    failure: Arc<std::sync::Mutex<Option<String>>>,
}

impl SignInInteraction {
    /// A listener on 127.0.0.1 for one redirect; it closes with the flow.
    pub async fn listen_loopback(
        &self,
        path: Option<&str>,
    ) -> Result<LoopbackListener, LoopbackError> {
        listen(path, &self.cancel).await
    }

    /// Shows pi's `AuthEvent`. One that cannot be shown ends the flow as failed.
    pub async fn notify(&self, event: &Value) {
        let mut state = self.service.inner.state.lock().await;
        if let Err(cause) = show(&mut state, &self.flow_id, event) {
            self.failure.lock().unwrap().get_or_insert(cause);
            self.cancel.cancel();
            if let Some(flow) = state.flows.get(&self.flow_id) {
                flow.aborted.cancel();
            }
            return;
        }
        if state.flows.get(&self.flow_id).is_some_and(Flow::active) {
            self.service.publish(&state, &self.flow_id).await;
        }
    }

    /// Asks pi's `AuthPrompt`. The returned future resolves with the client's answer.
    pub async fn prompt(
        &self,
        prompt: &Value,
        cancel: CancellationToken,
    ) -> Result<impl Future<Output = Result<String, String>> + Send + use<>, String> {
        let cancelled = || "Login prompt cancelled".to_owned();
        let mut state = self.service.inner.state.lock().await;
        let flow = state.flows.get_mut(&self.flow_id);
        let Some(flow) = flow.filter(|flow| flow.active()) else {
            return Err("OAuth flow has ended".to_owned());
        };
        if cancel.is_cancelled() || flow.cancel.is_cancelled() {
            return Err(cancelled());
        }
        let interaction_id = create_id("authflow");
        let (interaction, expected) = question(&flow.info, &interaction_id, prompt);
        let (reply, answer) = oneshot::channel();
        flow.pending = Some(Pending {
            interaction_id,
            expected,
            reply,
        });
        set_interaction(flow, interaction);
        self.service.publish(&state, &self.flow_id).await;
        let flow_cancel = self.cancel.clone();
        Ok(async move {
            tokio::select! {
                biased;
                answer = answer => answer.map_err(|_| cancelled()),
                () = cancel.cancelled() => Err(cancelled()),
                () = flow_cancel.cancelled() => Err(cancelled()),
            }
        })
    }
}

fn set_interaction(flow: &mut Flow, interaction: Value) {
    flow.info.insert("interaction".into(), interaction);
    flow.info.insert("updatedAt".into(), timestamp().into());
}

/// `from[name]`, if it is there.
fn copy(into: &mut Value, name: &str, from: &Value) {
    if let Some(value) = from.get(name).filter(|value| !value.is_null()) {
        into[name] = value.clone();
    }
}

fn question(info: &Map<String, Value>, id: &str, prompt: &Value) -> (Value, Expected) {
    let kind = prompt["type"].as_str().unwrap_or_default();
    if kind == "select" {
        let options = prompt["options"].as_array();
        let ids = options
            .into_iter()
            .flatten()
            .filter_map(|option| option["id"].as_str().map(str::to_owned))
            .collect();
        let interaction = json!({ "type": "choice", "interactionId": id,
            "message": prompt["message"], "options": prompt["options"] });
        return (interaction, Expected::Select(ids));
    }
    if kind == "manual_code" {
        let current = info.get("interaction");
        if let Some(browser) = current.filter(|current| current["type"] == "browser") {
            let mut browser = browser.clone();
            let placeholder = prompt["placeholder"].as_str().map(text::trim);
            browser["manualEntry"] = json!({
                "interactionId": id,
                "label": "Authorization code or redirect URL",
                "placeholder": placeholder.filter(|text| !text.is_empty())
                    .unwrap_or("Paste the code or redirect URL"),
                "acceptedInput": "authorization_input",
            });
            return (browser, Expected::Authorization);
        }
    }
    let mut interaction =
        json!({ "type": "text_input", "interactionId": id, "message": prompt["message"] });
    copy(&mut interaction, "placeholder", prompt);
    interaction["inputKind"] = match kind {
        "manual_code" => "authorization",
        "secret" => "secret",
        _ => "text",
    }
    .into();
    let allow_empty = kind == "text";
    interaction["allowEmpty"] = allow_empty.into();
    let expected = if kind == "manual_code" {
        Expected::Authorization
    } else {
        Expected::Text { allow_empty }
    };
    (interaction, expected)
}

fn show(state: &mut State, flow_id: &str, event: &Value) -> Result<(), String> {
    let Some(flow) = state.flows.get_mut(flow_id).filter(|flow| flow.active()) else {
        return Ok(());
    };
    let interaction = match event["type"].as_str() {
        Some("auth_url") => {
            let url = event["url"].as_str().unwrap_or_default();
            let instructions = event["instructions"].as_str().map(text::trim);
            let mut interaction = json!({
                "type": "browser",
                "authorizationUrl": url,
                "instructions": instructions.filter(|text| !text.is_empty())
                    .unwrap_or("Complete sign-in in your browser."),
            });
            if let Some(target) = relay::derive_target(url) {
                let key = callback_key(&target);
                if state
                    .callbacks
                    .get(&key)
                    .is_some_and(|owner| owner != flow_id)
                {
                    return Err(
                        "Another OAuth login is already using this local callback.".to_owned()
                    );
                }
                state.callbacks.insert(key, flow.id().to_owned());
                let id = create_id("authflow");
                interaction["manualEntry"] = json!({
                    "interactionId": id,
                    "label": "Final redirect URL",
                    "placeholder": "Paste the final localhost redirect URL",
                    "acceptedInput": "redirect_url",
                });
                flow.relay = Some((id, target));
            }
            interaction
        }
        Some("device_code") => {
            let mut interaction = json!({ "type": "device_code",
                "verificationUrl": event["verificationUri"], "userCode": event["userCode"] });
            if event["intervalSeconds"]
                .as_f64()
                .is_some_and(|seconds| seconds != 0.0)
            {
                interaction["intervalSeconds"] = event["intervalSeconds"].clone();
            }
            if let Some(seconds) = event["expiresInSeconds"]
                .as_f64()
                .filter(|seconds| *seconds != 0.0)
            {
                let at = now_ms() as i64 + (seconds * 1000.0) as i64;
                interaction["expiresAt"] = date::to_iso_string(at).unwrap_or_default().into();
            }
            interaction
        }
        kind => {
            let mut interaction = json!({ "type": "progress", "message": event["message"] });
            if kind == Some("info") {
                copy(&mut interaction, "links", event);
            }
            interaction
        }
    };
    set_interaction(flow, interaction);
    Ok(())
}

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;
