//! The credential provider of an extension that ships its own code (`provider: "extension"`).
//! Each operation runs in a fresh sandbox of `nerve-extensions` (`CredentialRuntime`); the services it
//! gets (HTTP to the sign-in origins, the sign-in dialog, the request body) are here. The
//! vault is its only caller.
//!
//! Port of `domains/accounts/extension-credential-provider.ts`; `fill_template` and
//! `origin_matches` of `tools/src/extension-host/network.ts`.

use super::blob::CredentialBlob;
use super::provider::{
    Applied, ApplyRequest, CredentialCode, CredentialProvider, Outcome, ProviderAccount,
    ProviderError, Ready,
};
use crate::ports::PortFuture;
use crate::signin::SignInInteraction;
use crate::signin::loopback::LoopbackListener;
use nerve_compat::{date, json as compat_json, text, url as compat_url, utf16};
use nerve_net::UrlGuard;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use url::Url;

/// What `ctx.ui` says when an operation runs without the user.
pub const NEEDS_USER_MESSAGE: &str = "This needs the user: sign in from the Accounts page.";

const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_IDENTITY_ENTRIES: usize = 16;
const MAX_IDENTITY_VALUE: usize = 200;
const MAX_SCOPES: usize = 100;
const MAX_APPLIED_HEADERS: usize = 32;
const MAX_APPLIED_QUERY: usize = 16;
const MAX_APPLIED_VALUE: usize = 8 * 1024;

/// Headers `apply` may not set: the ones that frame the request or name its destination.
const FORBIDDEN_HEADERS: [&str; 13] = [
    "host",
    "content-length",
    "content-encoding",
    "transfer-encoding",
    "connection",
    "upgrade",
    "te",
    "trailer",
    "keep-alive",
    "expect",
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
];

static HEADER_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[!#$%&'*+.^_`|~0-9A-Za-z-]+$").expect("pattern"));
static IDENTITY_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z][A-Za-z0-9_]{0,63}$").expect("pattern"));
static TEMPLATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{(?:(account|settings)\.)?([A-Za-z][A-Za-z0-9]*)\}").expect("pattern")
});

/// One operation of an extension's credential code.
pub struct CredentialRun {
    pub code: Arc<CredentialCode>,
    /// `signIn`, `refresh`, `apply` or `revoke`.
    pub operation: &'static str,
    /// `{ id, kind, fields }`.
    pub account: Value,
    pub secrets: BTreeMap<String, String>,
    pub state: Option<Value>,
    /// `apply` only: `{ method, url, headers, bodySize }`.
    pub request: Option<Value>,
    pub services: CredentialServices,
    /// Cancels the operation.
    pub cancel: CancellationToken,
}

/// What an operation may use; which of them its code reaches is the sandbox's rule.
#[derive(Default)]
pub struct CredentialServices {
    pub http: Option<SignInHttp>,
    pub ui: Option<SignInUi>,
    /// The body of the request being signed (`apply`).
    pub body: Option<Arc<Vec<u8>>>,
    /// The body is a multipart form: see [`ApplyRequest::streamed`].
    pub streamed: bool,
}

/// Runs extensions' credential code. `Ok` is what the operation returned, `Err` the message
/// of what it threw.
pub trait CredentialRuntime: Send + Sync {
    fn run(&self, run: CredentialRun) -> PortFuture<'_, Result<Value, String>>;
}

/// A failed service call, thrown in the sandbox as an `ExtensionError`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ServiceError {
    pub code: &'static str,
    pub message: String,
}

fn bad(message: impl Into<String>) -> ServiceError {
    ServiceError {
        code: "BAD_REQUEST",
        message: message.into(),
    }
}

/// Fills `{field}`, `{account.field}` and `{settings.field}` from the account's fields or
/// `settings`; `None` when a value is not a non-empty string.
pub fn fill_template(
    pattern: &str,
    account: &Map<String, Value>,
    settings: &Map<String, Value>,
) -> Option<String> {
    let mut filled = String::new();
    let mut end = 0;
    for found in TEMPLATE.captures_iter(pattern) {
        let all = found.get_match();
        let values = match found.get(1).map(|scope| scope.as_str()) {
            Some("settings") => settings,
            _ => account,
        };
        let value = values.get(&found[2]).and_then(Value::as_str);
        let value = value.filter(|value| !value.is_empty())?;
        filled.push_str(&pattern[end..all.start()]);
        filled.push_str(value);
        end = all.end();
    }
    filled.push_str(&pattern[end..]);
    Some(filled)
}

/// Whether `url` is within a filled origin pattern. `*` alone is any http(s) origin; inside
/// a host it is one label.
pub fn origin_matches(url: &Url, pattern: &str) -> bool {
    let web = matches!(url.scheme(), "http" | "https");
    if pattern == "*" {
        return web;
    }
    if !pattern.contains('*') {
        return Url::parse(pattern).is_ok_and(|pattern| pattern.origin() == url.origin());
    }
    let Some((scheme, rest)) = pattern.split_once("://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();
    if !matches!(scheme, "http" | "https") || host.is_empty() || scheme != url.scheme() {
        return false;
    }
    let parts: Vec<String> = host.split('*').map(regex::escape).collect();
    let expression = format!("(?i)^{}$", parts.join("[^.]+"));
    let mut actual = url.host_str().unwrap_or_default().to_owned();
    if let Some(port) = url.port() {
        actual = format!("{actual}:{port}");
    }
    Regex::new(&expression).is_ok_and(|expression| expression.is_match(&actual))
}

/// `ctx.http`: only to the kind's sign-in origins, through the SSRF guard, no redirects
/// followed, bounded in time and size.
pub struct SignInHttp {
    guard: UrlGuard,
    allow_private: bool,
    label: String,
    origins: Vec<String>,
    cancel: CancellationToken,
}

/// JavaScript's `String` of a form value.
fn form_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(list) => {
            let items = list.iter().map(|item| match item {
                Value::Null => String::new(),
                item => form_text(item),
            });
            items.collect::<Vec<_>>().join(",")
        }
        Value::Object(_) => "[object Object]".into(),
        other => compat_json::stringify_value(other),
    }
}

impl SignInHttp {
    /// `request` is `{ url, method?, headers?, body? }`; the answer is
    /// `{ status, ok, headers, body }` with a JSON body parsed.
    pub async fn request(&self, request: &Value) -> Result<Value, ServiceError> {
        let raw = form_text(&request["url"]);
        let url = Url::parse(&raw).map_err(|_| bad(format!("Invalid URL: {raw}")))?;
        if !self
            .origins
            .iter()
            .any(|origin| origin_matches(&url, origin))
        {
            let origins = match self.origins.join(", ") {
                list if list.is_empty() => "empty".into(),
                list => list,
            };
            return Err(ServiceError {
                code: "DENIED",
                message: format!(
                    "The credential code of {} may not reach {}; its signInOrigins are {origins}.",
                    self.label,
                    url.origin().ascii_serialization()
                ),
            });
        }
        let url = self
            .guard
            .check(url.as_str(), self.allow_private)
            .await
            .map_err(|error| ServiceError {
                code: "DENIED",
                message: error.to_string(),
            })?;
        let mut headers = BTreeMap::new();
        for (name, value) in request["headers"].as_object().into_iter().flatten() {
            let lower = text::to_lower_case(name);
            let value = value
                .as_str()
                .filter(|value| !value.contains(['\r', '\n', '\0']));
            match value {
                Some(value)
                    if HEADER_NAME.is_match(name)
                        && !FORBIDDEN_HEADERS.contains(&lower.as_str()) =>
                {
                    headers.insert(lower, value.to_owned());
                }
                _ => return Err(bad(format!("Header not allowed: {name}."))),
            }
        }
        let given = &request["body"];
        let (body, content_type) = if let Some(body) = given.as_str() {
            (Some(body.to_owned()), "text/plain;charset=UTF-8")
        } else if let Some(body) = given.get("json") {
            (Some(compat_json::stringify_value(body)), "application/json")
        } else if let Some(form) = given.get("form").and_then(Value::as_object) {
            let pairs: Vec<(&str, String)> = form
                .iter()
                .map(|(name, value)| (name.as_str(), form_text(value)))
                .collect();
            let pairs = pairs.iter().map(|(name, value)| (*name, value.as_str()));
            (
                Some(compat_url::serialize_search_params(pairs)),
                "application/x-www-form-urlencoded",
            )
        } else {
            (None, "")
        };
        if body.is_some() {
            headers
                .entry("content-type".into())
                .or_insert_with(|| content_type.into());
        }
        let method = request["method"].as_str().unwrap_or("GET");
        let method = text::to_upper_case(method);
        let method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| bad(format!("Invalid method: {method}.")))?;
        tokio::select! {
            () = self.cancel.cancelled() => Err(unreachable(&url)),
            answer = exchange(url.clone(), method, headers, body) => answer,
        }
    }
}

fn unreachable(url: &Url) -> ServiceError {
    let mut host = url.host_str().unwrap_or_default().to_owned();
    if let Some(port) = url.port() {
        host = format!("{host}:{port}");
    }
    ServiceError {
        code: "SERVER_ERROR",
        message: format!("{host} could not be reached."),
    }
}

async fn exchange(
    url: Url,
    method: reqwest::Method,
    headers: BTreeMap<String, String>,
    body: Option<String>,
) -> Result<Value, ServiceError> {
    let client = nerve_net::client::builder()
        .map_err(|_| unreachable(&url))?
        .redirect(reqwest::redirect::Policy::none())
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|_| unreachable(&url))?;
    let with_body = method != reqwest::Method::GET && method != reqwest::Method::HEAD;
    let mut request = client.request(method, url.clone());
    for (name, value) in headers {
        request = request.header(name, value);
    }
    if let Some(body) = body.filter(|_| with_body) {
        request = request.body(body);
    }
    let mut response = request.send().await.map_err(|_| unreachable(&url))?;
    let status = response.status();
    let mut received = Map::new();
    for name in response.headers().keys() {
        let values: Vec<_> = response
            .headers()
            .get_all(name)
            .iter()
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
            .collect();
        received.insert(name.as_str().into(), values.join(", ").into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| unreachable(&url))? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(bad("The response is larger than 1 MiB."));
        }
    }
    let answer = String::from_utf8_lossy(&bytes).into_owned();
    let json_type = received
        .get("content-type")
        .and_then(Value::as_str)
        .is_some_and(|value| text::to_lower_case(value).contains("json"));
    let parsed = json_type
        .then(|| compat_json::parse(&answer).ok())
        .flatten();
    Ok(json!({
        "status": status.as_u16(),
        "ok": status.is_success(),
        "headers": received,
        "body": parsed.unwrap_or(Value::String(answer)),
    }))
}

/// `ctx.ui`: the sign-in dialog.
pub struct SignInUi {
    interaction: SignInInteraction,
}

fn cut(value: &Value, units: usize) -> String {
    utf16::truncate(&form_text(value), units).to_owned()
}

impl SignInUi {
    pub async fn link(&self, url: &str, instructions: Option<&str>) -> Result<(), ServiceError> {
        let lower = text::to_lower_case(url);
        let web = lower.starts_with("http://") || lower.starts_with("https://");
        if utf16::len(url) > 8192 || !web {
            return Err(bad("showLink needs an http(s) URL."));
        }
        let mut event = json!({ "type": "auth_url", "url": url });
        if let Some(instructions) = instructions.filter(|text| !text.is_empty()) {
            event["instructions"] = utf16::truncate(instructions, 500).into();
        }
        self.interaction.notify(&event).await;
        Ok(())
    }

    /// `{ userCode, verificationUri, intervalSeconds?, expiresInSeconds? }`.
    pub async fn device_code(&self, input: &Value) {
        let mut event = json!({
            "type": "device_code",
            "userCode": cut(&input["userCode"], 64),
            "verificationUri": cut(&input["verificationUri"], 2048),
        });
        for name in ["intervalSeconds", "expiresInSeconds"] {
            if input[name].as_f64().is_some_and(|number| number != 0.0) {
                event[name] = input[name].clone();
            }
        }
        self.interaction.notify(&event).await;
    }

    async fn ask(&self, prompt: Value) -> Result<String, String> {
        let cancel = self.interaction.cancel.clone();
        self.interaction.prompt(&prompt, cancel).await?.await
    }

    /// `options` are `{ id, label, description? }`; the answer is an id.
    pub async fn choose(&self, message: &str, options: &[Value]) -> Result<String, String> {
        let options: Vec<Value> = options
            .iter()
            .map(|option| {
                let mut entry = json!({
                    "id": form_text(&option["id"]),
                    "label": cut(&option["label"], 200),
                });
                if option["description"]
                    .as_str()
                    .is_some_and(|d| !d.is_empty())
                {
                    entry["description"] = cut(&option["description"], 500).into();
                }
                entry
            })
            .collect();
        let message = utf16::truncate(message, 500);
        self.ask(json!({ "type": "select", "message": message, "options": options }))
            .await
    }

    /// `options` is `{ secret?, placeholder? }`.
    pub async fn ask_text(&self, message: &str, options: &Value) -> Result<String, String> {
        let kind = match options["secret"].as_bool() {
            Some(true) => "secret",
            _ => "text",
        };
        let mut prompt = json!({ "type": kind, "message": utf16::truncate(message, 500) });
        let placeholder = &options["placeholder"];
        if placeholder.as_str().is_some_and(|text| !text.is_empty()) {
            prompt["placeholder"] = cut(placeholder, 200).into();
        }
        self.ask(prompt).await
    }

    pub async fn progress(&self, message: &str) {
        let message = utf16::truncate(message, 500);
        let event = json!({ "type": "progress", "message": message });
        self.interaction.notify(&event).await;
    }

    /// A listener for one redirect; `path` has been checked by the sandbox's rules.
    pub async fn loopback(&self, path: Option<&str>) -> Result<LoopbackListener, String> {
        let listener = self.interaction.listen_loopback(path).await;
        listener.map_err(|error| error.to_string())
    }
}

/// ISO time of `expiresAt`, given as a string or epoch milliseconds.
fn expiry_of(value: &Value) -> Result<Option<String>, String> {
    let time = match value {
        Value::Null => return Ok(None),
        Value::Number(number) => number.as_f64().map(|number| number as i64),
        Value::String(text) => date::parse(text).map(|parsed| parsed.epoch_ms(0)),
        _ => None,
    };
    time.and_then(date::to_iso_string)
        .map(Some)
        .ok_or_else(|| "expiresAt must be an ISO time or epoch milliseconds.".into())
}

/// Identity facts the backend may see: short plain strings only; anything else is dropped.
pub fn valid_identity(value: &Value) -> Option<BTreeMap<String, String>> {
    let mut identity = BTreeMap::new();
    for (key, entry) in value.as_object()? {
        if identity.len() >= MAX_IDENTITY_ENTRIES {
            break;
        }
        let plain = |entry: &&str| {
            !entry.is_empty()
                && utf16::len(entry) <= MAX_IDENTITY_VALUE
                && !entry.chars().any(|c| c < ' ' || c == '\u{7f}')
        };
        if let Some(entry) = entry.as_str().filter(plain)
            && IDENTITY_KEY.is_match(key)
        {
            identity.insert(key.clone(), entry.to_owned());
        }
    }
    (!identity.is_empty()).then_some(identity)
}

/// What `apply` returned, reduced to headers and query parameters that are safe to add.
pub fn valid_applied(value: &Value) -> Result<Applied, String> {
    let mut applied = Applied::default();
    if let Some(headers) = value["headers"].as_object() {
        for (name, entry) in headers {
            let lower = text::to_lower_case(name);
            let entry = entry.as_str().filter(|entry| {
                utf16::len(entry) <= MAX_APPLIED_VALUE && !entry.contains(['\r', '\n', '\0'])
            });
            let allowed = HEADER_NAME.is_match(name)
                && !FORBIDDEN_HEADERS.contains(&lower.as_str())
                && !lower.starts_with("proxy-");
            match entry {
                Some(entry) if allowed => applied.headers.insert(lower, entry.to_owned()),
                _ => {
                    return Err(format!(
                        "apply returned a header that is not allowed: {name}."
                    ));
                }
            };
        }
        if applied.headers.len() > MAX_APPLIED_HEADERS {
            return Err("apply returned too many headers.".into());
        }
    }
    if let Some(query) = value["query"].as_object() {
        for (name, entry) in query {
            let named = !name.is_empty() && utf16::len(name) <= 256;
            let entry = entry
                .as_str()
                .filter(|entry| utf16::len(entry) <= MAX_APPLIED_VALUE);
            match entry {
                Some(entry) if named => applied.query.insert(name.clone(), entry.to_owned()),
                _ => {
                    return Err(format!(
                        "apply returned a query parameter that is not allowed: {name}."
                    ));
                }
            };
        }
        if applied.query.len() > MAX_APPLIED_QUERY {
            return Err("apply returned too many query parameters.".into());
        }
    }
    Ok(applied)
}

/// `{ state, expiresAt?, identity?, grantedScopes? }` of `signIn` and `refresh`.
fn outcome(value: &Value, code: &CredentialCode) -> Result<Outcome, String> {
    let state = value
        .as_object()
        .and_then(|value| value.get("state"))
        .ok_or_else(|| "The credential code must return { state }.".to_owned())?;
    let scopes = value["grantedScopes"].as_array().map(|scopes| {
        scopes
            .iter()
            .filter_map(|scope| scope.as_str().map(str::to_owned))
            .take(MAX_SCOPES)
            .collect()
    });
    Ok(Outcome::Ready(Ready {
        state: Some(state.clone()),
        expires_at: expiry_of(&value["expiresAt"])?,
        identity: valid_identity(&value["identity"]),
        granted_scopes: scopes,
        code_hash: Some(code.sha256.clone()),
    }))
}

pub struct ExtensionProvider {
    runtime: Arc<dyn CredentialRuntime>,
    guard: UrlGuard,
    /// Tests reach a fake service on a private address.
    allow_private: bool,
}

fn code_of(account: &ProviderAccount) -> Result<Arc<CredentialCode>, ProviderError> {
    account.credentials.clone().ok_or_else(|| {
        let label = account.kind["label"].as_str().unwrap_or_default();
        ProviderError::Other(format!("The credential code of {label} is not available."))
    })
}

fn has(code: &CredentialCode, operation: &str) -> bool {
    code.operations.iter().any(|name| name == operation)
}

impl ExtensionProvider {
    pub fn new(
        runtime: Arc<dyn CredentialRuntime>,
        guard: UrlGuard,
        allow_private: bool,
    ) -> ExtensionProvider {
        ExtensionProvider {
            runtime,
            guard,
            allow_private,
        }
    }

    fn http(&self, account: &ProviderAccount, cancel: &CancellationToken) -> SignInHttp {
        let none = Map::new();
        let origins = account.kind["signInOrigins"].as_array().into_iter();
        let origins = origins
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|origin| fill_template(origin, &account.fields, &none))
            .filter(|origin| !origin.is_empty())
            .collect();
        SignInHttp {
            guard: self.guard.clone(),
            allow_private: self.allow_private,
            label: account.kind["label"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            origins,
            cancel: cancel.clone(),
        }
    }

    fn input(
        &self,
        code: Arc<CredentialCode>,
        operation: &'static str,
        account: &ProviderAccount,
        secrets: &BTreeMap<String, String>,
    ) -> CredentialRun {
        CredentialRun {
            code,
            operation,
            account: json!({
                "id": account.id,
                "kind": account.kind["kind"],
                "fields": account.fields,
            }),
            secrets: secrets.clone(),
            state: None,
            request: None,
            services: CredentialServices::default(),
            cancel: CancellationToken::new(),
        }
    }
}

impl CredentialProvider for ExtensionProvider {
    fn sign_in<'a>(
        &'a self,
        account: &'a ProviderAccount,
        secrets: &'a BTreeMap<String, String>,
        interaction: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async move {
            let code = code_of(account)?;
            let mut run = self.input(code.clone(), "signIn", account, secrets);
            if let Some(interaction) = &interaction {
                run.cancel = interaction.cancel.clone();
            }
            run.services.http = Some(self.http(account, &run.cancel));
            let with_user = interaction.is_some();
            run.services.ui = interaction.map(|interaction| SignInUi { interaction });
            match self.runtime.run(run).await {
                Ok(value) => outcome(&value, &code).map_err(ProviderError::Other),
                // Saving the form runs signIn without the user; a provider that needs one
                // waits for Sign in.
                Err(message) if !with_user && message == NEEDS_USER_MESSAGE => Ok(
                    Outcome::NeedsSignIn(Some("Sign in from the Accounts page.".into())),
                ),
                Err(message) => Err(ProviderError::Other(message)),
            }
        })
    }

    fn can_refresh(&self, credential: &CredentialBlob, account: &ProviderAccount) -> bool {
        credential
            .state
            .as_ref()
            .is_some_and(|state| !state.is_null())
            && account
                .credentials
                .as_ref()
                .is_some_and(|code| has(code, "refresh"))
    }

    fn code_hash(&self, account: &ProviderAccount) -> Option<String> {
        let code = account.credentials.as_ref();
        Some(code.map_or_else(|| "unavailable".into(), |code| code.sha256.clone()))
    }

    fn refresh<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        cancel: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async move {
            let code = code_of(account)?;
            if !has(&code, "refresh") {
                return Ok(Outcome::NeedsSignIn(Some("Sign in again.".into())));
            }
            let mut run = self.input(code.clone(), "refresh", account, &credential.secrets);
            run.state = credential.state.clone();
            run.services.http = Some(self.http(account, &cancel));
            run.cancel = cancel;
            // Could not tell (network, 5xx, a bug): the credential stays.
            let value = self.runtime.run(run).await.map_err(|_| {
                ProviderError::Transient("The credential could not be refreshed.".into())
            })?;
            if value["needsSignIn"] == true {
                let message = value["message"].as_str().unwrap_or("Sign in again.");
                let message = utf16::truncate(message, 300).to_owned();
                return Ok(Outcome::NeedsSignIn(Some(message)));
            }
            outcome(&value, &code).map_err(|_| {
                ProviderError::Transient(
                    "The credential code returned an invalid credential.".into(),
                )
            })
        })
    }

    fn apply<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        request: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        Box::pin(async move {
            let code = code_of(account)?;
            let mut run = self.input(code, "apply", account, &credential.secrets);
            run.state = credential.state.clone();
            run.request = Some(json!({
                "method": request.method,
                "url": request.url.as_str(),
                "headers": request.headers,
                "bodySize": request.body.as_ref().map(|body| body.len()),
            }));
            run.services.body = request.body.clone();
            run.services.streamed = request.streamed;
            let value = self.runtime.run(run).await.map_err(ProviderError::Other)?;
            valid_applied(&value).map_err(ProviderError::Other)
        })
    }

    fn revoke<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
    ) -> PortFuture<'a, ()> {
        Box::pin(async move {
            let Some(code) = account.credentials.clone() else {
                return;
            };
            if !has(&code, "revoke") {
                return;
            }
            let mut run = self.input(code, "revoke", account, &credential.secrets);
            run.state = credential.state.clone();
            run.services.http = Some(self.http(account, &run.cancel));
            if let Err(message) = self.runtime.run(run).await {
                tracing::warn!("Revoking the credential failed: {message}");
            }
        })
    }
}

#[cfg(test)]
#[path = "tests/extension.rs"]
mod tests;
