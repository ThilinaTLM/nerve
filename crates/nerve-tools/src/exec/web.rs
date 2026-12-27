//! `web_fetch`: one checked GET, converted or saved to the call's folder.

use std::error::Error as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nerve_compat::{json as js_json, number, text};
use nerve_contracts::ToolExecutionResult;
use nerve_net::{GuardError, NetworkSettings, Url, UrlGuard};
use reqwest::{Response, header, redirect};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::files::failed;
use crate::ToolError;
use crate::compat_js::{HTML_MAX_BYTES, HtmlHost};
use crate::projection::web_fetch_fits_inline;

const MAX_RESPONSE_BYTES: usize = HTML_MAX_BYTES;
const MAX_REDIRECTS: usize = 5;
const DEADLINE: Duration = Duration::from_secs(60);
const HTML_TIMEOUT_MS: u64 = 10_000;

/// What `web_fetch` needs. Cloning shares the conversion limits.
#[derive(Clone)]
pub struct WebContext {
    pub guard: UrlGuard,
    pub network: NetworkSettings,
    pub html: HtmlHost,
    /// The call's `files` folder; else `$TMPDIR/nerve-web-fetch`.
    pub artifact_dir: Option<PathBuf>,
    pub allow_private_network: bool,
    pub cancel: CancellationToken,
}

/// A downloaded page, whatever its status.
#[derive(Debug, Clone)]
pub struct Download {
    /// The address after redirects.
    pub url: String,
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

fn coded(code: &str, message: impl Into<String>) -> ToolError {
    ToolError::coded(code, message, json!({}), false)
}

fn guard_error(error: GuardError) -> ToolError {
    let code = error.code();
    let message = error.to_string();
    match (code, error) {
        (Some(code), GuardError::PrivateNetwork { details }) => {
            ToolError::coded(code, message, details, false)
        }
        (Some(code), _) => coded(code, message),
        (None, _) => ToolError::message(message),
    }
}

/// A connection that drops inside the body, as `node:http` and `fetch` word it.
fn body_error(allow_private: bool) -> ToolError {
    ToolError::message(if allow_private {
        "terminated"
    } else {
        "aborted"
    })
}

/// Node's wording of a failed request. With the private network allowed the reference uses
/// `fetch`, which only says that it failed.
fn request_error(
    error: &reqwest::Error,
    url: &Url,
    address: Option<SocketAddr>,
    allow_private: bool,
) -> ToolError {
    if allow_private {
        return ToolError::message("fetch failed");
    }
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let port = url.port_or_known_default().unwrap_or_default();
    let target = match address {
        Some(address) => format!("{}:{port}", address.ip()),
        None => format!("{host}:{port}"),
    };
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind as K;
            match io.kind() {
                K::ConnectionRefused => {
                    return ToolError::message(format!("connect ECONNREFUSED {target}"));
                }
                K::TimedOut => {
                    return ToolError::message(format!("connect ETIMEDOUT {target}"));
                }
                K::ConnectionReset => return ToolError::message("read ECONNRESET"),
                _ => {}
            }
        }
        source = cause.source();
    }
    // The connection closed before the response.
    let mut source = error.source();
    while let Some(cause) = source {
        if cause.to_string().starts_with("connection closed before") {
            return ToolError::message("socket hang up");
        }
        source = cause.source();
    }
    let mut message = error.to_string();
    if let Some(cause) = error.source() {
        message = format!("{message}: {cause}");
    }
    ToolError::message(message)
}

/// How long a name that a proxy will resolve may take to resolve here.
const PROXIED_LOOKUP: Duration = Duration::from_secs(2);

/// One hop. The connection goes only to addresses the guard just approved.
async fn get(
    context: &WebContext,
    url: &Url,
    deadline: tokio::time::Instant,
) -> Result<Response, ToolError> {
    let allow_private = context.allow_private_network;
    let proxied = context.network.proxy_for(url).is_some();
    let mut builder = nerve_net::builder_with(context.network.clone())
        .map_err(|error| ToolError::message(error.to_string()))?
        .redirect(redirect::Policy::none())
        .http1_only()
        .pool_max_idle_per_host(0);
    let mut address = None;
    if !allow_private {
        // The reference saves a compressed body as it arrives.
        builder = builder.no_gzip().no_brotli().no_deflate();
        if !proxied && let Some(domain) = url.domain() {
            let addresses: Vec<SocketAddr> = context
                .guard
                .resolve(domain)
                .await
                .map_err(guard_error)?
                .into_iter()
                .map(|ip| SocketAddr::new(ip, 0))
                .collect();
            address = addresses.first().copied();
            builder = builder.resolve_to_addrs(domain, &addresses);
        }
    }
    let client = builder
        .build()
        .map_err(|error| ToolError::message(error.to_string()))?;
    let request = client
        .get(url.clone())
        .header(header::USER_AGENT, "nerve/1.0")
        .header(header::ACCEPT, "text/html,application/json,text/plain,*/*")
        .send();
    let sent = if allow_private {
        request.await
    } else {
        // `node:http` words a time-out before the response its own way.
        tokio::time::timeout_at(deadline, request)
            .await
            .map_err(|_| ToolError::message("The operation was aborted"))?
    };
    sent.map_err(|error| request_error(&error, url, address, allow_private))
}

/// Node reads header bytes as Latin-1.
fn header_text(response: &Response, name: header::HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .map(|value| value.as_bytes().iter().map(|&b| char::from(b)).collect())
}

fn too_large() -> ToolError {
    coded(
        "WEB_FETCH_RESPONSE_TOO_LARGE",
        format!(
            "Response exceeds the {} download limit.",
            number::format_byte_size(MAX_RESPONSE_BYTES as u64)
        ),
    )
}

async fn follow(
    context: &WebContext,
    raw: &str,
    deadline: tokio::time::Instant,
) -> Result<Download, ToolError> {
    let check = async |raw: &str| {
        let checked = context.guard.check(raw, context.allow_private_network);
        let proxied = Url::parse(raw)
            .ok()
            .filter(|url| context.network.proxy_for(url).is_some());
        let Some(url) = proxied else {
            return checked.await.map_err(guard_error);
        };
        // Where only the proxy reaches the internet, names may not resolve here: the
        // proxy resolves them. What does resolve here is still checked.
        match tokio::time::timeout(PROXIED_LOOKUP, checked).await {
            Err(_) | Ok(Err(GuardError::Resolve { .. })) => Ok(url),
            Ok(checked) => checked.map_err(guard_error),
        }
    };
    let mut url = check(raw).await?;
    let mut redirects = 0;
    let mut response = loop {
        let response = get(context, &url, deadline).await?;
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            break response;
        }
        if redirects >= MAX_REDIRECTS {
            return Err(coded(
                "WEB_FETCH_TOO_MANY_REDIRECTS",
                format!("Fetch exceeded the {MAX_REDIRECTS} redirect limit."),
            ));
        }
        let Some(location) = header_text(&response, header::LOCATION).filter(|l| !l.is_empty())
        else {
            break response;
        };
        let next = url
            .join(&location)
            .map_err(|_| ToolError::message("Invalid URL"))?;
        url = check(next.as_str()).await?;
        redirects += 1;
    };
    let status = response.status().as_u16();
    let content_type = header_text(&response, header::CONTENT_TYPE)
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let declared = header_text(&response, header::CONTENT_LENGTH)
        .map_or(0.0, |value| number::parse_number(&value));
    if declared.is_finite() && declared > MAX_RESPONSE_BYTES as f64 {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| body_error(context.allow_private_network))?
    {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Download {
        url: url.to_string(),
        status,
        content_type,
        body,
    })
}

/// One policy-checked GET: address guard, at most five redirects, at most 8 MiB, 60 s.
/// Also used by `quick_script`'s `web.fetch`.
pub async fn download(context: &WebContext, raw: &str) -> Result<Download, ToolError> {
    let deadline = tokio::time::Instant::now() + DEADLINE;
    tokio::select! {
        biased;
        () = context.cancel.cancelled() => Err(ToolError::cancelled()),
        outcome = follow(context, raw, deadline) => outcome,
        () = tokio::time::sleep_until(deadline) => Err(ToolError::message(
            "The operation was aborted due to timeout",
        )),
    }
}

fn base_content_type(content_type: &str) -> String {
    let base = content_type.split(';').next().unwrap_or_default();
    text::to_lower_case(text::trim(base))
}

fn extension(base: &str) -> &'static str {
    match base {
        "text/html" => ".html",
        "text/plain" => ".txt",
        "text/xml" => ".xml",
        "text/css" => ".css",
        "text/csv" => ".csv",
        "application/json" => ".json",
        "application/xml" => ".xml",
        "application/pdf" => ".pdf",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "image/svg+xml" => ".svg",
        _ => ".bin",
    }
}

fn is_text(base: &str) -> bool {
    base.starts_with("text/")
        || matches!(
            base,
            "application/json" | "application/xml" | "application/javascript"
        )
}

fn format_kind(base: &str) -> &'static str {
    if base == "application/json" {
        "json"
    } else if base.starts_with("text/") || base.contains("xml") || base.contains("javascript") {
        "text"
    } else if matches!(
        base,
        "image/jpeg" | "image/png" | "image/gif" | "image/webp"
    ) {
        "image"
    } else {
        "binary"
    }
}

enum Saved<'a> {
    Bytes(&'a [u8]),
    Text(&'a str),
}

/// The `outputLimits` of a saved response: the whole of it is outside the result.
fn saved_limits(
    path: &str,
    content: &Saved<'_>,
    media_type: &str,
    kind: &str,
    role: &str,
    label: &str,
) -> Value {
    let (bytes, chars, lines) = match content {
        Saved::Bytes(bytes) => (bytes.len(), None, None),
        Saved::Text(value) => (
            value.len(),
            Some(nerve_compat::utf16::len(value)),
            (!value.is_empty()).then(|| value.split('\n').count()),
        ),
    };
    let textual = matches!(kind, "markdown" | "text" | "json");
    let mut execution = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            execution.insert(key.to_owned(), value);
        }
    };
    put("truncated", Some(true.into()));
    put("direction", Some("head".into()));
    put("originalBytes", Some(bytes.into()));
    put("displayedBytes", Some(0.into()));
    put("omittedBytes", Some(bytes.into()));
    put("originalChars", chars.map(Value::from));
    put("displayedChars", Some(0.into()));
    put("omittedChars", chars.map(Value::from));
    put("originalLines", lines.map(Value::from));
    put("displayedLines", Some(0.into()));
    put("omittedLines", lines.map(Value::from));
    let mut format = json!({ "kind": kind, "mediaType": media_type });
    if textual {
        format["encoding"] = "utf-8".into();
    }
    let mut artifact = json!({
        "id": "fetched_content",
        "role": role,
        "path": path,
        "format": format,
        "label": label,
        "bytes": bytes,
    });
    if let Some(lines) = lines {
        artifact["lines"] = lines.into();
    }
    artifact["recommendedTools"] = if kind == "image" {
        json!(["read"])
    } else if textual {
        json!(["read", "grep"])
    } else {
        json!([])
    };
    json!({ "execution": execution, "artifacts": [artifact] })
}

async fn save(
    directory: &Path,
    url: &str,
    ext: &str,
    content: Vec<u8>,
    cancel: &CancellationToken,
) -> Result<String, ToolError> {
    if cancel.is_cancelled() {
        return Err(ToolError::cancelled());
    }
    let digest = Sha256::digest(url.as_bytes());
    let name: String = digest[..6].iter().map(|b| format!("{b:02x}")).collect();
    let path = directory.join(format!("{name}{ext}"));
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| failed(&error, "mkdir", Some(directory)))?;
    tokio::fs::write(&path, content)
        .await
        .map_err(|error| failed(&error, "open", Some(&path)))?;
    Ok(path.to_string_lossy().into_owned())
}

fn result(content: String, details: Map<String, Value>) -> Result<ToolExecutionResult, ToolError> {
    serde_json::from_value(json!({
        "content": content,
        "contentBlocks": [{ "type": "text", "text": content }],
        "details": details,
    }))
    .map_err(|error| ToolError::message(error.to_string()))
}

pub async fn web_fetch(
    context: &WebContext,
    args: &Value,
) -> Result<ToolExecutionResult, ToolError> {
    let Some(requested) = args["url"]
        .as_str()
        .filter(|url| !text::trim(url).is_empty())
    else {
        return Err(ToolError::message("url must be a non-empty string."));
    };
    let raw = args["raw"] == true;
    let Download {
        url,
        status,
        content_type,
        body,
    } = download(context, requested).await?;
    let size = body.len();
    let base = base_content_type(&content_type);
    let ext = extension(&base);
    let directory = context
        .artifact_dir
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("nerve-web-fetch"));
    let limits = json!({
        "maxResponseBytes": MAX_RESPONSE_BYTES,
        "htmlConversionTimeoutMs": HTML_TIMEOUT_MS,
    });
    let mut details = Map::new();
    details.insert("url".into(), url.clone().into());
    details.insert("status".into(), status.into());
    details.insert("contentType".into(), content_type.clone().into());
    details.insert("size".into(), size.into());
    details.insert("converted".into(), false.into());

    if raw || !is_text(&base) {
        let path = save(&directory, &url, ext, body.clone(), &context.cancel).await?;
        let kind = format_kind(&base);
        let saved = saved_limits(
            &path,
            &Saved::Bytes(&body),
            &content_type,
            kind,
            "primary_result",
            "Fetched content",
        );
        details.insert("savedTo".into(), path.clone().into());
        details.insert("limits".into(), limits);
        details.insert("outputLimits".into(), saved);
        let size = number::format_byte_size(size as u64);
        let content = if raw {
            format!("Raw content saved to: {path}\nSize: {size}\nContent-Type: {content_type}")
        } else {
            format!(
                "Binary content saved to: {path}\nSize: {size}\nContent-Type: {content_type}\nUse the read tool to inspect it."
            )
        };
        return result(content, details);
    }

    let mut value = text::decode_utf8(&body).into_owned();
    let mut pretty_json = false;
    let mut converted = false;
    // Invalid JSON stays as it is.
    if base == "application/json"
        && let Ok(parsed) = js_json::parse(&value)
        && let Ok(formatted) = js_json::stringify_pretty(&parsed)
        && formatted != value
    {
        value = formatted;
        pretty_json = true;
        converted = true;
    }
    if base == "text/html" {
        value = context
            .html
            .convert(value, &context.cancel)
            .await
            .map_err(|error| {
                ToolError::coded(error.code, error.message, json!({}), error.retryable)
            })?;
        converted = true;
    }
    details.insert("converted".into(), converted.into());

    details.insert("limits".into(), limits.clone());
    if web_fetch_fits_inline(&Value::Object(details.clone()), &value) {
        return result(value, details);
    }

    let save_ext = if converted { ".md" } else { ext };
    let path = save(
        &directory,
        &url,
        save_ext,
        value.clone().into_bytes(),
        &context.cancel,
    )
    .await?;
    let markdown = converted && !pretty_json;
    let mut saved = saved_limits(
        &path,
        &Saved::Text(&value),
        if markdown {
            "text/markdown"
        } else {
            &content_type
        },
        if markdown {
            "markdown"
        } else {
            format_kind(&base)
        },
        "primary_result",
        "Fetched content",
    );
    // `savedTo` comes before `limits`.
    details.shift_remove("limits");
    details.insert("savedTo".into(), path.clone().into());
    details.insert("limits".into(), limits);
    let mut raw_path = None;
    if pretty_json {
        let exact = save(&directory, &url, ".raw.json", body.clone(), &context.cancel).await?;
        let extra = saved_limits(
            &exact,
            &Saved::Bytes(&body),
            &content_type,
            "json",
            "supporting_data",
            "Exact raw JSON response",
        );
        if let Some(list) = saved["artifacts"].as_array_mut() {
            list.extend(extra["artifacts"].as_array().into_iter().flatten().cloned());
        }
        raw_path = Some(exact);
    }
    details.insert("outputLimits".into(), saved);
    if let Some(exact) = raw_path {
        details.insert("rawSavedTo".into(), exact.into());
    }
    let content = format!(
        "Response saved to: {path}\nSize: {}{}\nThe content is large — use grep or read to inspect it.",
        number::format_byte_size(value.len() as u64),
        if converted {
            " (converted to markdown)"
        } else {
            ""
        }
    );
    result(content, details)
}

#[cfg(test)]
#[path = "tests/web.rs"]
mod tests;
