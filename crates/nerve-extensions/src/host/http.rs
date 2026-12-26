//! `ctx.http`: the only network access of extension code. Only origins of the manifest, the
//! SSRF guard on every hop, the credential only to its own origins. Port of
//! `tools/src/extension-host/http.ts`.

use tokio::time::Instant;
use nerve_compat::json::WholeNumber as _;
use super::error::{ErrorCode, ExtensionError};
use super::ports::{Application, ApplyInput, CredentialState, RequestBody};
use super::{Context, wire};
use nerve_contracts::{AccountAuth, AccountKind, AccountKindAuth, AccountKindProvider};
use nerve_pi::accounts::extension::{fill_template, origin_matches};
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, LOCATION};
use reqwest::{Method, Response, redirect};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

const MAX_REDIRECTS: usize = 5;
const DEFAULT_TIMEOUT_MS: f64 = 60_000.0;
const MAX_TIMEOUT_MS: f64 = 300_000.0;
const MAX_MEMORY_RESPONSE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_ARTIFACT_RESPONSE_BYTES: u64 = 100 * 1024 * 1024;

pub(super) fn settings_page(name: &str) -> String {
    format!("Settings → Extensions → {name}")
}

/// The header names an account kind's auth writes; the extension may not set them.
fn injected_headers(kind: &AccountKind) -> Option<Vec<String>> {
    let named = |auth: &AccountAuth| {
        let value = serde_json::to_value(auth).unwrap_or_default();
        match value["scheme"].as_str() {
            Some("query") => None,
            Some("header") => value["name"].as_str().map(str::to_lowercase),
            _ => Some("authorization".to_owned()),
        }
    };
    match &kind.auth {
        Some(AccountKindAuth::Variant0(auth)) => Some(named(auth).into_iter().collect()),
        Some(AccountKindAuth::Variant1(all)) => Some(all.iter().filter_map(named).collect()),
        // A kind with a provider injects a bearer token by default.
        None => matches!(
            kind.provider,
            Some(AccountKindProvider::Variant0(_) | AccountKindProvider::Variant1(_))
        )
        .then(|| vec!["authorization".to_owned()]),
    }
}

struct Credential {
    name: String,
    id: String,
    kind: String,
    label: String,
    headers: Vec<String>,
    origins: Vec<String>,
}

struct Pattern {
    pattern: String,
    /// The user supplied it, so it may be on a private network.
    from_user: bool,
}

async fn patterns(context: &Context) -> Vec<Pattern> {
    let accounts = context.all_selected().await;
    let settings = context.settings();
    let fields = |account: &Value| account["fields"].as_object().cloned().unwrap_or_default();
    let mut all = Vec::new();
    for pattern in &context.extension.permissions.network {
        if !pattern.contains('{') {
            all.push(Pattern {
                pattern: pattern.clone(),
                from_user: false,
            });
            continue;
        }
        let sources: Vec<Map<String, Value>> = if pattern.contains("{account.") {
            accounts.iter().map(fields).collect()
        } else {
            vec![Map::new()]
        };
        all.extend(
            sources
                .iter()
                .filter_map(|account| fill_template(pattern, account, &settings))
                .map(|pattern| Pattern {
                    pattern,
                    from_user: true,
                }),
        );
    }
    all
}

async fn credential(context: &Context, field: &str) -> Result<Credential, ExtensionError> {
    let name = &context.extension.name;
    let kinds: Vec<(AccountKind, Option<Vec<String>>)> = context
        .kinds_of_field(field)
        .into_iter()
        .filter_map(|id| context.account_kind(&id))
        .collect();
    if !kinds
        .iter()
        .any(|(kind, _)| injected_headers(kind).is_some())
    {
        return Err(ExtensionError::bad(format!(
            "{name}: '{field}' is not an account setting with an auth scheme."
        )));
    }
    let account = context.selected(field).await;
    let selected = account.as_ref().and_then(|a| {
        kinds
            .iter()
            .find(|(kind, _)| a["kind"] == kind.kind.as_str())
    });
    let (kind, _) = selected.unwrap_or(&kinds[0]);
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let state = match &account {
        Some(account) => Some(
            context
                .ports
                .accounts
                .state(&kind.kind, &text(&account["id"]))
                .await,
        ),
        None => None,
    };
    let ready = state == Some(CredentialState::Ready);
    let headers = selected.and_then(|(kind, _)| injected_headers(kind));
    let (Some(account), true, Some(headers), Some((kind_data, use_origins))) =
        (&account, ready, headers, selected)
    else {
        let message = match &account {
            Some(account) => {
                let problem = match state {
                    Some(CredentialState::Failed) => "has a credential that does not work",
                    Some(CredentialState::Unavailable) => "is unavailable",
                    _ => "needs sign-in",
                };
                format!(
                    "The {} \"{}\" {problem}.",
                    kind.label,
                    text(&account["name"])
                )
            }
            None => {
                let labels: Vec<&str> = kinds.iter().map(|(k, _)| k.label.as_str()).collect();
                format!("No {} is selected.", labels.join(" or "))
            }
        };
        let mut error = ExtensionError::bad(message);
        error.fix = Some(format!(
            "Ask the user to choose an account that is ready to use, or to sign in to it, in {}.",
            settings_page(name)
        ));
        return Err(error);
    };
    let fields = account["fields"].as_object().cloned().unwrap_or_default();
    let filled: Vec<String> = kind_data
        .origins
        .iter()
        .flatten()
        .filter_map(|origin| fill_template(origin, &fields, &Map::new()))
        .collect();
    Ok(Credential {
        name: text(&account["name"]),
        id: text(&account["id"]),
        kind: kind_data.kind.clone(),
        label: kind_data.label.clone(),
        headers,
        origins: super::narrow_origins(&filled, use_origins.as_deref()),
    })
}

struct Encoded {
    data: Option<Vec<u8>>,
    streamed: bool,
    content_type: Option<String>,
}

fn quoted(value: &str) -> String {
    value.replace(['\r', '\n'], " ").replace('"', "%22")
}

async fn encode_body(context: &Context, body: &Value) -> Result<Encoded, ExtensionError> {
    let plain = |data: Option<Vec<u8>>, content_type: Option<&str>| {
        Ok(Encoded {
            data,
            streamed: false,
            content_type: content_type.map(str::to_owned),
        })
    };
    if body.is_null() {
        return plain(None, None);
    }
    if let Some(text) = body.as_str() {
        return plain(Some(text.as_bytes().to_vec()), None);
    }
    if let Some(bytes) = wire::as_bytes(body) {
        return plain(Some(bytes), None);
    }
    if let Some(json) = body.get("json") {
        let text = nerve_compat::json::stringify_value(json);
        return plain(Some(text.into_bytes()), Some("application/json"));
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|e| ExtensionError::plain(e.to_string()))?;
    let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let boundary = format!("----nerve{hex}");
    let mut data = Vec::new();
    let text = |value: &Value| match value {
        Value::String(text) => text.clone(),
        other => nerve_compat::json::stringify_value(other),
    };
    let parts = body["form"].as_array().ok_or_else(|| {
        ExtensionError::bad("body must be a string, bytes, { json } or { form }.")
    })?;
    for part in parts {
        let name = quoted(&text(&part["name"]));
        if let Some(value) = part.get("value") {
            data.extend(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{}\r\n",
                    text(value)
                )
                .into_bytes(),
            );
            continue;
        }
        let filename = quoted(&text(&part["filename"]));
        let media = part["mediaType"]
            .as_str()
            .unwrap_or("application/octet-stream")
            .replace(['\r', '\n'], "");
        data.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {media}\r\n\r\n"
            )
            .into_bytes(),
        );
        match wire::as_bytes(&part["data"]) {
            Some(bytes) => data.extend(bytes),
            None => {
                let handle = &part["data"]["handle"];
                data.extend(
                    context
                        .read_handle(handle, MAX_ARTIFACT_RESPONSE_BYTES)
                        .await?,
                );
            }
        }
        data.extend(b"\r\n");
    }
    data.extend(format!("--{boundary}--\r\n").into_bytes());
    Ok(Encoded {
        data: Some(data),
        streamed: true,
        content_type: Some(format!("multipart/form-data; boundary={boundary}")),
    })
}

/// One hop. Without private access the connection goes only to addresses the guard approved.
async fn send(
    context: &Context,
    url: &Url,
    method: Method,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
    allow_private: bool,
    deadline: Instant,
) -> Result<Response, ExtensionError> {
    let web = &context.web;
    let mut address = None;
    let mut builder = nerve_net::builder_with(web.network.clone())
        .map_err(|e| ExtensionError::plain(e.to_string()))?
        .redirect(redirect::Policy::none());
    // Through a proxy the proxy resolves the name; the URL was checked already.
    if !allow_private
        && web.network.proxy_for(url).is_none()
        && let Some(domain) = url.domain()
    {
        let addresses: Vec<SocketAddr> = web
            .guard
            .resolve(domain)
            .await
            .map_err(|e| ExtensionError::plain(e.to_string()))?
            .into_iter()
            .map(|ip| SocketAddr::new(ip, 0))
            .collect();
        address = addresses.first().copied();
        builder = builder.resolve_to_addrs(domain, &addresses);
    }
    let client = builder
        .build()
        .map_err(|e| ExtensionError::plain(e.to_string()))?;
    let mut request = client.request(method, url.clone()).headers(headers);
    if let Some(body) = body {
        request = request.body(body);
    }
    let sent = if allow_private {
        request.send().await
    } else {
        // `node:http` words a time-out before the response its own way.
        tokio::time::timeout_at(deadline, request.send())
            .await
            .map_err(|_| ExtensionError::plain("The operation was aborted"))?
    };
    sent.map_err(|error| {
        if allow_private {
            return ExtensionError::plain("fetch failed");
        }
        ExtensionError::plain(node_failure(&error, url, address))
    })
}

/// How Node words a request that got no response. A guarded request is made with
/// `node:http`; the others with `fetch`, which only says that it failed.
fn node_failure(error: &reqwest::Error, url: &Url, address: Option<SocketAddr>) -> String {
    let port = url.port_or_known_default().unwrap_or_default();
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let target = match address {
        Some(address) => format!("{}:{port}", address.ip()),
        None => format!("{host}:{port}"),
    };
    let mut cause = std::error::Error::source(error);
    let mut last = None;
    while let Some(source) = cause {
        if let Some(io) = source.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind as K;
            match io.kind() {
                K::ConnectionRefused => return format!("connect ECONNREFUSED {target}"),
                K::TimedOut => return format!("connect ETIMEDOUT {target}"),
                K::ConnectionReset => return "read ECONNRESET".to_owned(),
                _ => {}
            }
        }
        // The connection closed before the response.
        if source.to_string().starts_with("connection closed before") {
            return "socket hang up".to_owned();
        }
        last = Some(source.to_string());
        cause = source.source();
    }
    last.unwrap_or_else(|| "fetch failed".to_owned())
}

fn set_header(headers: &mut HeaderMap, name: &str, value: &str) -> Result<(), ExtensionError> {
    let invalid = || ExtensionError::plain(format!("Invalid header: {name}"));
    let name: HeaderName = name.parse().map_err(|_| invalid())?;
    let value = HeaderValue::from_str(value).map_err(|_| invalid())?;
    headers.insert(name, value);
    Ok(())
}

/// The whole body, at most `limit` bytes.
async fn read_bounded(
    mut response: Response,
    limit: u64,
    broke: &str,
    message: impl Fn() -> String,
) -> Result<Vec<u8>, ExtensionError> {
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(ExtensionError::bad(message()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ExtensionError::plain(broke))?
    {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > limit {
            return Err(ExtensionError::bad(message()));
        }
    }
    Ok(bytes)
}

fn extension_for(content_type: &str) -> &'static str {
    let base = content_type.split(';').next().unwrap_or_default();
    match base.trim().to_lowercase().as_str() {
        "application/zip" => ".zip",
        "application/json" => ".json",
        "application/pdf" => ".pdf",
        "application/xml" | "text/xml" => ".xml",
        "text/html" => ".html",
        "text/plain" => ".txt",
        "text/css" => ".css",
        "text/csv" => ".csv",
        "text/markdown" => ".md",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "image/svg+xml" => ".svg",
        _ => ".bin",
    }
}

fn millis() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |t| t.as_millis() as i64)
}

pub(super) async fn request(context: &Context, request: &Value) -> Result<Value, ExtensionError> {
    let timeout = request["timeoutMs"]
        .as_f64()
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1.0, MAX_TIMEOUT_MS);
    let deadline = Duration::from_millis(timeout as u64);
    tokio::select! {
        biased;
        () = context.env.cancel.cancelled() => {
            Err(ExtensionError::plain("This operation was aborted"))
        }
        result = tokio::time::timeout(deadline, perform(context, request, Instant::now() + deadline)) => {
            result.unwrap_or_else(|_| {
                Err(ExtensionError::plain("The operation was aborted due to timeout"))
            })
        }
    }
}

async fn perform(
    context: &Context,
    request: &Value,
    deadline: Instant,
) -> Result<Value, ExtensionError> {
    let raw = request["url"].as_str().unwrap_or_default();
    let mut url =
        Url::parse(raw).map_err(|_| ExtensionError::bad(format!("Invalid URL: {raw}")))?;
    let method_name = request["method"].as_str().unwrap_or("GET").to_uppercase();
    let method = Method::from_bytes(method_name.as_bytes())
        .map_err(|_| ExtensionError::bad(format!("Invalid method: {method_name}")))?;
    let bodiless = method == Method::GET || method == Method::HEAD;
    let name = &context.extension.name;
    let patterns = patterns(context).await;
    let credential = match request["auth"]["account"].as_str() {
        Some(field) => Some(credential(context, field).await?),
        None => None,
    };
    let encoded = encode_body(context, &request["body"]).await?;
    let mut data = encoded.data.map(Arc::new);
    let mut headers = HeaderMap::new();
    for (name, value) in request["headers"].as_object().into_iter().flatten() {
        set_header(&mut headers, name, value.as_str().unwrap_or_default())?;
    }
    if let Some(content_type) = &encoded.content_type
        && !headers.contains_key(CONTENT_TYPE)
    {
        set_header(&mut headers, "content-type", content_type)?;
    }
    set_header(&mut headers, "user-agent", "nerve/1.0")?;
    let mut credential_sent;
    let mut hop = 0;
    let mut direct;
    let response = loop {
        let from_user = patterns
            .iter()
            .find(|entry| origin_matches(&url, &entry.pattern))
            .map(|entry| entry.from_user);
        let Some(from_user) = from_user else {
            return Err(ExtensionError::denied(format!(
                "{name} may not reach {}; its manifest does not list it under permissions.network.",
                url.origin().ascii_serialization()
            )));
        };
        let allow_private = context.web.allow_private_network || from_user;
        direct = !allow_private;
        let safe = context
            .web
            .guard
            .check(url.as_str(), allow_private)
            .await
            .map_err(|e| ExtensionError::plain(e.to_string()))?;
        let sending = credential
            .as_ref()
            .is_some_and(|c| c.origins.iter().any(|o| origin_matches(&safe, o)));
        credential_sent = sending;
        let mut attempt = 0;
        let response = loop {
            let mut hop_headers = headers.clone();
            let started = millis();
            let mut target = safe.clone();
            let mut secrets = Vec::new();
            if let Some(credential) = &credential {
                for header in &credential.headers {
                    hop_headers.remove(header.as_str());
                }
                if sending {
                    let input = ApplyInput {
                        method: method_name.clone(),
                        url: safe.to_string(),
                        headers: hop_headers
                            .iter()
                            .map(|(k, v)| {
                                let value = String::from_utf8_lossy(v.as_bytes()).into_owned();
                                (k.to_string(), value)
                            })
                            .collect::<BTreeMap<_, _>>(),
                        body: data
                            .clone()
                            .filter(|_| !bodiless)
                            .map(|bytes| RequestBody {
                                bytes,
                                streamed: encoded.streamed,
                            }),
                    };
                    let applied = context
                        .ports
                        .accounts
                        .apply(&credential.kind, &credential.id, input)
                        .await?;
                    match applied {
                        Application::Applied { headers, query } => {
                            for (header, value) in headers {
                                set_header(&mut hop_headers, &header, &value)?;
                            }
                            if !query.is_empty() {
                                let kept: Vec<(String, String)> = target
                                    .query_pairs()
                                    .filter(|(k, _)| !query.contains_key(k.as_ref()))
                                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                                    .collect();
                                target
                                    .query_pairs_mut()
                                    .clear()
                                    .extend_pairs(kept)
                                    .extend_pairs(&query);
                                secrets = query.into_values().collect();
                            }
                        }
                        Application::Unreachable => {
                            let mut error = ExtensionError::new(
                                ErrorCode::ServerError,
                                format!(
                                    "The credential of the {} \"{}\" could not be refreshed: its sign-in service is unreachable.",
                                    credential.label, credential.name
                                ),
                            );
                            error.fix = Some("Try again later.".into());
                            return Err(error);
                        }
                        Application::Refused(state) => {
                            let problem = match state {
                                CredentialState::Failed => "has a credential that does not work",
                                CredentialState::Unavailable => "is unavailable",
                                _ => "needs sign-in",
                            };
                            let mut error = ExtensionError::bad(format!(
                                "The {} \"{}\" {problem}.",
                                credential.label, credential.name
                            ));
                            error.fix = Some(format!(
                                "Ask the user to sign in to the account in {}.",
                                settings_page(name)
                            ));
                            return Err(error);
                        }
                    }
                } else if hop == 0 {
                    let origins = match credential.origins.join(", ") {
                        list if list.is_empty() => "no origin".into(),
                        list => list,
                    };
                    return Err(ExtensionError::denied(format!(
                        "The credential of the {} is not sent to {}; it is only sent to {origins}.",
                        credential.label,
                        safe.origin().ascii_serialization()
                    )));
                }
            }
            let body = data.as_ref().filter(|_| !bodiless).map(|d| d.to_vec());
            let response = send(
                context,
                &target,
                method.clone(),
                hop_headers,
                body,
                allow_private,
                deadline,
            )
            .await
            .map_err(|mut error| {
                for secret in &secrets {
                    let encoded = nerve_compat::url::encode_uri_component(secret);
                    error.message = error
                        .message
                        .replace(secret, "***")
                        .replace(&encoded, "***");
                }
                error
            })?;
            if response.status() == 401
                && sending
                && attempt == 0
                && let Some(credential) = &credential
                && context
                    .ports
                    .accounts
                    .refresh_after_rejection(&credential.kind, &credential.id, started)
                    .await
            {
                attempt += 1;
                continue;
            }
            break response;
        };
        let status = response.status().as_u16();
        if ![301, 302, 303, 307, 308].contains(&status) {
            break response;
        }
        let location = response.headers().get(LOCATION);
        let Some(location) = location.and_then(|v| v.to_str().ok()).map(str::to_owned) else {
            break response;
        };
        if hop >= MAX_REDIRECTS {
            return Err(ExtensionError::bad(format!(
                "More than {MAX_REDIRECTS} redirects from {raw}."
            )));
        }
        url = safe
            .join(&location)
            .map_err(|_| ExtensionError::bad(format!("Invalid URL: {location}")))?;
        if status == 303 || (matches!(status, 301 | 302) && method == Method::POST) {
            data = None;
            headers.remove(CONTENT_TYPE);
        }
        hop += 1;
    };
    let status = response.status();
    if let Some(credential) = &credential
        && credential_sent
        && matches!(status.as_u16(), 401 | 403)
    {
        let label = &credential.label;
        let account = &credential.name;
        let mut error = if status == 401 {
            let host = response.url().host_str().unwrap_or_default();
            ExtensionError::new(
                ErrorCode::Unauthorized,
                format!("{host} rejected the credential of the {label} \"{account}\" (HTTP 401)."),
            )
        } else {
            ExtensionError::new(
                ErrorCode::Forbidden,
                format!("The {label} \"{account}\" has no access to this resource (HTTP 403)."),
            )
        };
        error.fix = Some(format!(
            "Ask the user to check the {label} \"{account}\" and its credential in {}.",
            settings_page(name)
        ));
        return Err(error);
    }
    // What Node says when the connection drops inside the body.
    let broke = if direct { "aborted" } else { "terminated" };
    respond(context, request, response, &url, broke).await
}

async fn respond(
    context: &Context,
    request: &Value,
    response: Response,
    url: &Url,
    broke: &str,
) -> Result<Value, ExtensionError> {
    let status = response.status();
    let mut headers = Map::new();
    for name in response.headers().keys() {
        let values: Vec<String> = response
            .headers()
            .get_all(name)
            .iter()
            .map(|v| v.as_bytes().iter().map(|&b| char::from(b)).collect())
            .collect();
        headers.insert(name.as_str().into(), values.join(", ").into());
    }
    let content_type = headers
        .get("content-type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let answer = |body: Option<Value>| {
        let mut reply = json!({
            "status": status.as_u16(),
            "ok": status.is_success(),
            "headers": headers,
            "url": url.as_str(),
        });
        if let Some(body) = body {
            reply["body"] = body;
        }
        reply
    };
    let mut mode = request["response"]
        .as_str()
        .unwrap_or(if content_type.contains("json") {
            "json"
        } else {
            "text"
        });
    let textual = ["json", "text", "xml", "javascript", "x-www-form-urlencoded"]
        .iter()
        .any(|kind| content_type.to_lowercase().contains(kind));
    let artifact = &request["artifact"];
    if mode == "artifact"
        && artifact["inlineText"] == true
        && (!status.is_success() || content_type.is_empty() || textual)
    {
        mode = "text";
    }
    let limit = |ceiling: u64| request["maxBytes"].whole_u64().unwrap_or(ceiling).min(ceiling);
    let mebibytes = |bytes: u64| (bytes as f64 / 1024.0 / 1024.0).round();
    if mode == "artifact" {
        if !status.is_success() {
            return Ok(answer(None));
        }
        let limit = limit(MAX_ARTIFACT_RESPONSE_BYTES);
        let bytes = read_bounded(response, limit, broke, || {
            format!("The download is larger than {} MiB.", mebibytes(limit))
        })
        .await?;
        let name = match artifact["name"].as_str() {
            Some(name) => name.to_owned(),
            None => {
                let base = artifact["baseName"].as_str().unwrap_or("download");
                let extension = artifact["extension"]
                    .as_str()
                    .unwrap_or_else(|| extension_for(&content_type));
                context.fresh_name(base, extension).await?
            }
        };
        let reference = context.write_artifact(&name, &bytes, None).await?;
        return Ok(answer(Some(reference)));
    }
    let limit = limit(MAX_MEMORY_RESPONSE_BYTES);
    let bytes = read_bounded(response, limit, broke, || {
        format!(
            "The response is larger than {} MiB; use response: {{ artifact }} to save it as a file.",
            mebibytes(limit)
        )
    })
    .await?;
    if mode == "bytes" {
        return Ok(answer(Some(wire::bytes(&bytes))));
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if mode == "text" {
        return Ok(answer(Some(text.into())));
    }
    if nerve_compat::text::trim(&text).is_empty() {
        return Ok(answer(None));
    }
    match nerve_compat::json::parse(&text) {
        Ok(parsed) => Ok(answer(Some(parsed))),
        Err(_) => Err(ExtensionError::new(
            ErrorCode::ServerError,
            format!(
                "{} returned a response that is not JSON (HTTP {}).",
                url.host_str().unwrap_or_default(),
                status.as_u16()
            ),
        )),
    }
}

#[cfg(test)]
#[path = "tests/http.rs"]
mod tests;
