//! The built-in `oauth2` provider: authorization code with PKCE over a loopback redirect,
//! device code, refresh, optional identity from a userinfo endpoint and optional revocation
//! (RFC 7009). Everything specific to a service is the kind's manifest data.
//!
//! Port of `domains/accounts/oauth2-provider.ts`.

use super::blob::CredentialBlob;
use super::provider::{
    Applied, ApplyRequest, CredentialProvider, Outcome, ProviderAccount, ProviderError, Ready,
};
use crate::ids::now_ms;
use crate::ports::PortFuture;
use crate::signin::SignInInteraction;
use aws_lc_rs::digest::{SHA256, digest};
use nerve_compat::{base64, date, json as compat_json, text, utf16};
use nerve_net::UrlGuard;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;
use url::{Url, form_urlencoded};

const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_DEVICE_INTERVAL: f64 = 5.0;
const MAX_DEVICE_WAIT: f64 = 15.0 * 60_000.0;
const IDENTITY_VALUE_MAX: usize = 200;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Characters of a response body that are kept.
const BODY_MAX: usize = 1_000_000;

static TEMPLATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([A-Za-z][A-Za-z0-9]*)\}").expect("pattern"));

/// Waits between device-code polls, in milliseconds.
pub type Wait = Arc<dyn Fn(u64) -> PortFuture<'static, ()> + Send + Sync>;

pub struct OAuth2Provider {
    guard: UrlGuard,
    /// Tests reach a fake service on a private address.
    allow_private: bool,
    wait: Wait,
    discovered: Mutex<HashMap<String, Arc<OnceCell<Value>>>>,
}

#[derive(Default)]
struct Endpoints {
    authorization: Option<String>,
    token: Option<String>,
    device_authorization: Option<String>,
    revocation: Option<String>,
}

struct Response {
    status: u16,
    json: Option<Value>,
    text: String,
}

fn other(message: impl Into<String>) -> ProviderError {
    ProviderError::Other(message.into())
}

fn config(account: &ProviderAccount) -> Result<&Value, ProviderError> {
    let provider = &account.kind["provider"];
    if !provider.is_object() {
        return Err(other("The account kind has no oauth2 provider."));
    }
    Ok(provider)
}

fn label<'a>(account: &'a ProviderAccount, field: &'a str) -> Option<&'a str> {
    account.kind["fields"][field]["label"].as_str()
}

/// `{field}` templates filled from the account's fields.
fn fill(template: &str, account: &ProviderAccount) -> Result<String, ProviderError> {
    let mut filled = String::new();
    let mut end = 0;
    for found in TEMPLATE.captures_iter(template) {
        let (all, key) = (found.get_match(), &found[1]);
        let value = account.fields.get(key).and_then(Value::as_str);
        let value = value.filter(|value| !value.is_empty()).ok_or_else(|| {
            let label = label(account, key).unwrap_or(key);
            other(format!("Fill in \"{label}\" of the account first."))
        })?;
        filled.push_str(&template[end..all.start()]);
        filled.push_str(value);
        end = all.end();
    }
    filled.push_str(&template[end..]);
    Ok(filled)
}

fn client_id(account: &ProviderAccount) -> Result<String, ProviderError> {
    let field = config(account)?["clientIdField"]
        .as_str()
        .unwrap_or("clientId");
    let declared = &account.kind["fields"][field];
    let value = account
        .fields
        .get(field)
        .filter(|value| !value.is_null())
        .or_else(|| (declared["type"] == "string").then(|| &declared["default"]));
    let value = value
        .and_then(Value::as_str)
        .map(text::trim)
        .filter(|value| !value.is_empty());
    value.map(str::to_owned).ok_or_else(|| {
        let label = label(account, field).unwrap_or("client id");
        other(format!("Enter the {label} of this account first."))
    })
}

fn client_secret(account: &ProviderAccount, secrets: &BTreeMap<String, String>) -> Option<String> {
    let name = account.kind["provider"]["clientSecret"].as_str()?;
    secrets
        .get(name)
        .filter(|secret| !secret.is_empty())
        .cloned()
}

struct Tokens<'a> {
    access: &'a str,
    refresh: Option<&'a str>,
}

/// What this provider keeps in `CredentialBlob.state`.
fn tokens(credential: &CredentialBlob) -> Option<Tokens<'_>> {
    let state = credential.state.as_ref()?;
    Some(Tokens {
        access: state["accessToken"].as_str()?,
        refresh: state["refreshToken"].as_str(),
    })
}

fn scopes(account: &ProviderAccount) -> Vec<String> {
    account.kind["provider"]["scopes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|scope| scope.as_str().map(str::to_owned))
        .collect()
}

fn form<'a>(values: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut form = form_urlencoded::Serializer::new(String::new());
    for (name, value) in values {
        form.append_pair(name, value);
    }
    form.finish()
}

/// A value at a dotted path of a JSON document.
fn pick<'a>(document: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(document, |value, key| value.as_object()?.get(key))
}

/// What an error response of the token endpoint means.
fn error_outcome(body: &Value) -> Option<Outcome> {
    let error = body["error"].as_str()?;
    let detail = body["error_description"]
        .as_str()
        .filter(|detail| !detail.is_empty());
    let detail = detail
        .map(|detail| format!(" ({detail})"))
        .unwrap_or_default();
    Some(match error {
        "invalid_grant" => Outcome::NeedsSignIn(Some(
            "The sign-in expired or was revoked. Sign in again.".into(),
        )),
        "invalid_client" | "unauthorized_client" => Outcome::Failed(Some(format!(
            "The service rejected this account's client id or secret{detail}. Check them in the account's settings."
        ))),
        _ => Outcome::Failed(Some(format!(
            "The service refused the request: {error}{detail}."
        ))),
    })
}

/// JavaScript's `Number` of a response member; 0 when it is not one.
fn number(value: &Value) -> f64 {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(number) => text::trim(number).parse().ok(),
        _ => None,
    };
    number.filter(|number| number.is_finite()).unwrap_or(0.0)
}

/// The tokens of a successful response. Without `scope` it grants what was asked for
/// (RFC 6749 §5.1); without `refresh_token` the previous one stays.
fn grant(
    body: &Value,
    account: &ProviderAccount,
    previous_refresh: Option<&str>,
    previous_scopes: Option<&[String]>,
) -> Result<Outcome, ProviderError> {
    let access = body["access_token"]
        .as_str()
        .filter(|access| !access.is_empty())
        .ok_or_else(|| other("The token response had no access token."))?;
    let refresh = body["refresh_token"]
        .as_str()
        .filter(|refresh| !refresh.is_empty())
        .or(previous_refresh);
    let mut state = json!({ "accessToken": access });
    if let Some(refresh) = refresh.filter(|refresh| !refresh.is_empty()) {
        state["refreshToken"] = refresh.into();
    }
    let granted = body["scope"]
        .as_str()
        .filter(|scope| !text::trim(scope).is_empty())
        .map(|scope| {
            scope
                .split(|c: char| c == ',' || text::is_whitespace(c))
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .or_else(|| previous_scopes.map(<[String]>::to_vec))
        .unwrap_or_else(|| scopes(account));
    let expires_in = number(&body["expires_in"]);
    let expires_at = (expires_in > 0.0)
        .then(|| date::to_iso_string(now_ms() as i64 + (expires_in * 1000.0) as i64))
        .flatten();
    Ok(Outcome::Ready(Ready {
        state: Some(state),
        granted_scopes: Some(granted),
        expires_at,
        ..Ready::default()
    }))
}

/// `host` of a URL, with a port that is not the scheme's.
fn host(url: &Url) -> String {
    let name = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_owned(),
    }
}

fn host_of(url: &str) -> String {
    Url::parse(url).map(|url| host(&url)).unwrap_or_default()
}

impl OAuth2Provider {
    pub fn new(guard: UrlGuard, allow_private: bool) -> OAuth2Provider {
        let wait: Wait = Arc::new(|ms| Box::pin(tokio::time::sleep(Duration::from_millis(ms))));
        OAuth2Provider::with_wait(guard, allow_private, wait)
    }

    pub fn with_wait(guard: UrlGuard, allow_private: bool, wait: Wait) -> OAuth2Provider {
        OAuth2Provider {
            guard,
            allow_private,
            wait,
            discovered: Mutex::default(),
        }
    }

    /// One request to a sign-in origin: guarded and bounded, redirects not followed. A
    /// network failure is transient.
    async fn send(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<String>,
        cancel: &CancellationToken,
    ) -> Result<Response, ProviderError> {
        let target = self
            .guard
            .check(url, self.allow_private)
            .await
            .map_err(|error| other(error.to_string()))?;
        let unreachable = || {
            ProviderError::Transient(format!(
                "The sign-in service at {} could not be reached.",
                host(&target)
            ))
        };
        let client = nerve_net::client::builder()
            .map_err(|error| other(error.to_string()))?
            .redirect(reqwest::redirect::Policy::none())
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| other(error.to_string()))?;
        let mut request = match body {
            Some(body) => client.post(target.clone()).body(body),
            None => client.get(target.clone()),
        };
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let exchange = async {
            let mut response = request.send().await.map_err(|_| unreachable())?;
            let status = response.status().as_u16();
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| unreachable())? {
                bytes.extend_from_slice(&chunk);
                if bytes.len() > BODY_MAX * 4 {
                    break;
                }
            }
            // As `response.text()`, which drops a byte order mark.
            let text = text::decode_utf8(&bytes);
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            let text = utf16::truncate(text, BODY_MAX).to_owned();
            Ok(Response {
                status,
                json: compat_json::parse(&text).ok(),
                text,
            })
        };
        tokio::select! {
            () = cancel.cancelled() => Err(other("The request was cancelled.")),
            response = exchange => response,
        }
    }

    async fn endpoints(
        &self,
        account: &ProviderAccount,
        cancel: &CancellationToken,
    ) -> Result<Endpoints, ProviderError> {
        let config = config(account)?;
        let explicit = |name: &str| {
            let value = config[name].as_str().filter(|value| !value.is_empty());
            value.map(|value| fill(value, account)).transpose()
        };
        let mut endpoints = Endpoints {
            authorization: explicit("authorizationUrl")?,
            token: explicit("tokenUrl")?,
            device_authorization: explicit("deviceAuthorizationUrl")?,
            revocation: explicit("revocationUrl")?,
        };
        let Some(discovery) = config["discovery"].as_str().filter(|url| !url.is_empty()) else {
            return Ok(endpoints);
        };
        let issuer = fill(discovery, account)?.trim_end_matches('/').to_owned();
        let cell = self
            .discovered
            .lock()
            .unwrap()
            .entry(issuer.clone())
            .or_default()
            .clone();
        // A failure is not cached, and a waiting caller takes over from a cancelled one.
        let found = cell
            .get_or_try_init(|| async {
                let url = format!("{issuer}/.well-known/openid-configuration");
                let accept = [("accept", "application/json")];
                let response = self.send(&url, &accept, None, cancel).await?;
                if response.status >= 500 {
                    return Err(ProviderError::Transient(format!(
                        "The sign-in service at {} failed.",
                        host_of(&issuer)
                    )));
                }
                response
                    .json
                    .filter(|json| response.status == 200 && json.is_object())
                    .ok_or_else(|| {
                        other(format!(
                            "{issuer} did not return OpenID Connect discovery metadata."
                        ))
                    })
            })
            .await?;
        let listed = |name: &str| found[name].as_str().map(str::to_owned);
        endpoints.authorization = endpoints
            .authorization
            .or_else(|| listed("authorization_endpoint"));
        endpoints.token = endpoints.token.or_else(|| listed("token_endpoint"));
        endpoints.device_authorization = endpoints
            .device_authorization
            .or_else(|| listed("device_authorization_endpoint"));
        endpoints.revocation = endpoints
            .revocation
            .or_else(|| listed("revocation_endpoint"));
        Ok(endpoints)
    }

    /// Posts to the token endpoint. Network failures, 5xx and 429 are transient; the rest
    /// is the service's verdict.
    async fn token_request(
        &self,
        account: &ProviderAccount,
        endpoint: &str,
        values: &[(&str, &str)],
        secrets: &BTreeMap<String, String>,
        cancel: &CancellationToken,
    ) -> Result<Value, ProviderError> {
        let client_id = client_id(account)?;
        let secret = client_secret(account, secrets);
        let mut values = values.to_vec();
        values.push(("client_id", &client_id));
        if let Some(secret) = &secret {
            values.push(("client_secret", secret));
        }
        let headers = [
            ("content-type", "application/x-www-form-urlencoded"),
            ("accept", "application/json"),
        ];
        let body = Some(form(values));
        let response = self.send(endpoint, &headers, body, cancel).await?;
        let status = response.status;
        if status >= 500 || status == 429 {
            return Err(ProviderError::Transient(format!(
                "The sign-in service at {} failed (HTTP {status}).",
                host_of(endpoint)
            )));
        }
        response.json.filter(Value::is_object).ok_or_else(|| {
            other(format!(
                "The token endpoint at {} did not answer with JSON (HTTP {status}): {}",
                host_of(endpoint),
                utf16::truncate(&response.text, 120)
            ))
        })
    }

    /// Optional: a failing userinfo endpoint does not fail the sign-in.
    async fn identity(
        &self,
        account: &ProviderAccount,
        access: &str,
        cancel: &CancellationToken,
    ) -> Option<BTreeMap<String, String>> {
        let userinfo = &account.kind["provider"]["userinfo"];
        let url = fill(userinfo["url"].as_str()?, account).ok()?;
        let authorization = format!("Bearer {access}");
        let headers = [
            ("authorization", authorization.as_str()),
            ("accept", "application/json"),
        ];
        let response = self.send(&url, &headers, None, cancel).await.ok()?;
        if response.status != 200 {
            return None;
        }
        let document = response.json?;
        let mut identity = BTreeMap::new();
        for (name, path) in userinfo["identity"].as_object()? {
            let value = match pick(&document, path.as_str().unwrap_or_default()) {
                Some(Value::String(value)) => value.clone(),
                Some(value @ Value::Number(_)) => compat_json::stringify(value).unwrap_or_default(),
                _ => continue,
            };
            // Short plain strings only: the identity is shown to the backend.
            if utf16::len(&value) <= IDENTITY_VALUE_MAX && !value.contains(['\r', '\n']) {
                identity.insert(name.clone(), value);
            }
        }
        (!identity.is_empty()).then_some(identity)
    }

    async fn authorization_code(
        &self,
        account: &ProviderAccount,
        secrets: &BTreeMap<String, String>,
        interaction: &SignInInteraction,
        endpoints: &Endpoints,
    ) -> Result<Outcome, ProviderError> {
        let (Some(authorization), Some(token)) = (&endpoints.authorization, &endpoints.token)
        else {
            return Err(other("The authorization endpoint is not known."));
        };
        let config = config(account)?;
        let mut random = [0u8; 32];
        aws_lc_rs::rand::fill(&mut random).map_err(|error| other(error.to_string()))?;
        let verifier = base64::encode_url(&random);
        let challenge = base64::encode_url(digest(&SHA256, verifier.as_bytes()).as_ref());
        let listener = interaction
            .listen_loopback(config["redirectPath"].as_str())
            .await
            .map_err(|error| other(error.to_string()))?;
        let redirect_uri = listener.redirect_uri.clone();
        // The kind's parameters come first, so the standard ones replace them.
        let mut params = config["authorizationParams"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        params.insert("response_type".into(), "code".into());
        params.insert("client_id".into(), client_id(account)?.into());
        params.insert("redirect_uri".into(), redirect_uri.clone().into());
        let scopes = scopes(account);
        if !scopes.is_empty() {
            params.insert("scope".into(), scopes.join(" ").into());
        }
        params.insert("state".into(), listener.state.clone().into());
        params.insert("code_challenge".into(), challenge.into());
        params.insert("code_challenge_method".into(), "S256".into());
        let url = with_params(authorization, &params)?;
        let label = account.kind["label"].as_str().unwrap_or_default();
        interaction
            .notify(&json!({ "type": "auth_url", "url": url,
                "instructions": format!("Sign in to {label} in your browser.") }))
            .await;
        let code = listener
            .code()
            .await
            .map_err(|error| other(error.to_string()))?;
        let values = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
        ];
        let body = self
            .token_request(account, token, &values, secrets, &interaction.cancel)
            .await?;
        match error_outcome(&body) {
            Some(outcome) => Ok(outcome),
            None => grant(&body, account, None, None),
        }
    }

    async fn device_code(
        &self,
        account: &ProviderAccount,
        secrets: &BTreeMap<String, String>,
        interaction: &SignInInteraction,
        endpoints: &Endpoints,
    ) -> Result<Outcome, ProviderError> {
        let (Some(device_endpoint), Some(token)) =
            (&endpoints.device_authorization, &endpoints.token)
        else {
            return Err(other("The device authorization endpoint is not known."));
        };
        let cancel = &interaction.cancel;
        let client_id = client_id(account)?;
        let scopes = scopes(account).join(" ");
        let mut values = vec![("client_id", client_id.as_str())];
        if !scopes.is_empty() {
            values.push(("scope", &scopes));
        }
        let headers = [
            ("content-type", "application/x-www-form-urlencoded"),
            ("accept", "application/json"),
        ];
        let body = Some(form(values));
        let started = self.send(device_endpoint, &headers, body, cancel).await?;
        if started.status >= 500 {
            return Err(ProviderError::Transient(format!(
                "The sign-in service at {} failed.",
                host_of(device_endpoint)
            )));
        }
        let device = started.json.unwrap_or_default();
        let verification = Some(&device["verification_uri"])
            .filter(|uri| !uri.is_null())
            .unwrap_or(&device["verification_url"])
            .as_str();
        let (Some(device_code), Some(user_code), Some(verification)) = (
            device["device_code"].as_str(),
            device["user_code"].as_str(),
            verification,
        ) else {
            let detail = device["error_description"].as_str();
            let detail = detail.map_or_else(|| ".".to_owned(), |detail| format!(": {detail}"));
            return Ok(Outcome::Failed(Some(format!(
                "The service refused the device sign-in{detail}"
            ))));
        };
        let expires_in = number(&device["expires_in"]);
        let asked = number(&device["interval"]);
        let mut interval = if asked > 0.0 {
            asked
        } else {
            DEFAULT_DEVICE_INTERVAL
        };
        let mut event = json!({ "type": "device_code", "userCode": user_code,
            "verificationUri": verification, "intervalSeconds": interval });
        if expires_in > 0.0 {
            event["expiresInSeconds"] = expires_in.into();
        }
        interaction.notify(&event).await;
        let lifetime = if expires_in > 0.0 {
            expires_in * 1000.0
        } else {
            MAX_DEVICE_WAIT
        };
        let deadline = now_ms() + lifetime as u64;
        let expired = || {
            Ok(Outcome::NeedsSignIn(Some(
                "The sign-in code expired.".into(),
            )))
        };
        while now_ms() < deadline {
            tokio::select! {
                () = cancel.cancelled() => return Err(other("Sign-in cancelled")),
                () = (self.wait)((interval * 1000.0) as u64) => {}
            }
            let values = [("grant_type", DEVICE_GRANT), ("device_code", device_code)];
            let body = self
                .token_request(account, token, &values, secrets, cancel)
                .await?;
            match body["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => interval += 5.0,
                Some("expired_token") => return expired(),
                Some("access_denied") => {
                    return Ok(Outcome::NeedsSignIn(Some(
                        "The sign-in was declined.".into(),
                    )));
                }
                _ => {
                    return match error_outcome(&body) {
                        Some(outcome) => Ok(outcome),
                        None => grant(&body, account, None, None),
                    };
                }
            }
        }
        expired()
    }

    async fn interactive_sign_in(
        &self,
        account: &ProviderAccount,
        secrets: &BTreeMap<String, String>,
        interaction: SignInInteraction,
    ) -> Result<Outcome, ProviderError> {
        let config = config(account)?;
        let endpoints = self.endpoints(account, &interaction.cancel).await?;
        let flows: Vec<&str> = config["flows"].as_array().map_or_else(
            || vec!["authorization_code"],
            |flows| flows.iter().filter_map(Value::as_str).collect(),
        );
        let mut flow = flows.first().copied().unwrap_or_default().to_owned();
        if flows.len() > 1 {
            let options: Vec<Value> = flows
                .iter()
                .map(|id| {
                    let (label, description) = if *id == "device_code" {
                        ("Device code", "Enter a code on another device or browser.")
                    } else {
                        ("Browser", "Sign in in a browser on this computer.")
                    };
                    json!({ "id": id, "label": label, "description": description })
                })
                .collect();
            let question = json!({ "type": "select",
                "message": "How do you want to sign in?", "options": options });
            let cancel = interaction.cancel.clone();
            let answer = interaction.prompt(&question, cancel).await.map_err(other)?;
            flow = answer.await.map_err(other)?;
        }
        let outcome = if flow == "device_code" {
            self.device_code(account, secrets, &interaction, &endpoints)
                .await?
        } else {
            self.authorization_code(account, secrets, &interaction, &endpoints)
                .await?
        };
        let Outcome::Ready(mut ready) = outcome else {
            return Ok(outcome);
        };
        let access = ready
            .state
            .as_ref()
            .and_then(|state| state["accessToken"].as_str());
        ready.identity = self
            .identity(account, access.unwrap_or_default(), &interaction.cancel)
            .await;
        // Identity is optional, but a sign-in cancelled meanwhile stores nothing.
        if interaction.cancel.is_cancelled() {
            return Err(other("Sign-in cancelled"));
        }
        Ok(Outcome::Ready(ready))
    }
}

/// `url.searchParams.set` for every member.
fn with_params(url: &str, params: &Map<String, Value>) -> Result<String, ProviderError> {
    let mut url = Url::parse(url).map_err(|error| other(format!("Invalid URL: {error}")))?;
    let mut pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    for (name, value) in params {
        let value = value.as_str().unwrap_or_default().to_owned();
        match pairs.iter().position(|pair| pair.0 == *name) {
            Some(first) => {
                pairs[first].1 = value;
                let mut index = 0;
                pairs.retain(|pair| {
                    index += 1;
                    index <= first + 1 || pair.0 != *name
                });
            }
            None => pairs.push((name.clone(), value)),
        }
    }
    url.query_pairs_mut().clear().extend_pairs(pairs);
    Ok(url.into())
}

impl CredentialProvider for OAuth2Provider {
    fn sign_in<'a>(
        &'a self,
        account: &'a ProviderAccount,
        secrets: &'a BTreeMap<String, String>,
        interaction: Option<SignInInteraction>,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async move {
            match interaction {
                Some(interaction) => {
                    self.interactive_sign_in(account, secrets, interaction)
                        .await
                }
                None => Ok(Outcome::NeedsSignIn(Some("Sign in to continue.".into()))),
            }
        })
    }

    fn interactive(&self) -> bool {
        true
    }

    fn refresh<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        cancel: CancellationToken,
    ) -> PortFuture<'a, Result<Outcome, ProviderError>> {
        Box::pin(async move {
            let refresh = tokens(credential).and_then(|tokens| tokens.refresh);
            let Some(refresh) = refresh.filter(|refresh| !refresh.is_empty()) else {
                return Ok(Outcome::NeedsSignIn(Some("Sign in again.".into())));
            };
            let endpoints = self.endpoints(account, &cancel).await?;
            let token = endpoints
                .token
                .ok_or_else(|| other("The token endpoint is not known."))?;
            let values = [("grant_type", "refresh_token"), ("refresh_token", refresh)];
            let body = self
                .token_request(account, &token, &values, &credential.secrets, &cancel)
                .await?;
            match error_outcome(&body) {
                Some(outcome) => Ok(outcome),
                None => grant(
                    &body,
                    account,
                    Some(refresh),
                    credential.granted_scopes.as_deref(),
                ),
            }
        })
    }

    fn can_refresh(&self, credential: &CredentialBlob, _: &ProviderAccount) -> bool {
        tokens(credential)
            .and_then(|tokens| tokens.refresh)
            .is_some_and(|refresh| !refresh.is_empty())
    }

    fn required_scopes(&self, account: &ProviderAccount) -> Vec<String> {
        scopes(account)
    }

    fn apply<'a>(
        &'a self,
        _: &'a ProviderAccount,
        credential: &'a CredentialBlob,
        _: &'a ApplyRequest,
    ) -> PortFuture<'a, Result<Applied, ProviderError>> {
        let applied = tokens(credential).map(|tokens| Applied {
            headers: BTreeMap::from([(
                "authorization".to_owned(),
                format!("Bearer {}", tokens.access),
            )]),
            query: BTreeMap::new(),
        });
        Box::pin(async {
            applied.ok_or_else(|| ProviderError::Unusable("Sign in is required.".into()))
        })
    }

    fn revoke<'a>(
        &'a self,
        account: &'a ProviderAccount,
        credential: &'a CredentialBlob,
    ) -> PortFuture<'a, ()> {
        Box::pin(async move {
            let Some(tokens) = tokens(credential) else {
                return;
            };
            let cancel = CancellationToken::new();
            let Ok(Endpoints {
                revocation: Some(revocation),
                ..
            }) = self.endpoints(account, &cancel).await
            else {
                return;
            };
            let Ok(client_id) = client_id(account) else {
                return;
            };
            let secret = client_secret(account, &credential.secrets);
            let (token, hint) = match tokens.refresh {
                Some(refresh) => (refresh, "refresh_token"),
                None => (tokens.access, "access_token"),
            };
            let mut values = vec![
                ("token", token),
                ("token_type_hint", hint),
                ("client_id", client_id.as_str()),
            ];
            if let Some(secret) = &secret {
                values.push(("client_secret", secret));
            }
            let headers = [("content-type", "application/x-www-form-urlencoded")];
            let body = Some(form(values));
            let _ = self.send(&revocation, &headers, body, &cancel).await;
        })
    }
}

#[cfg(test)]
#[path = "tests/oauth2.rs"]
mod tests;
