//! `web.fetch`: one GET under the `web_fetch` tool's network policy. An HTTP error status
//! is part of the result, not a failure.

use super::artifacts::{self, assert_name};
use super::{Call, direct, failed, invalid, prepared};
use crate::quick::{PreparedCall, SdkError};
use nerve_tools::exec::web::{WebContext, download};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

const FETCH_AS: [&str; 4] = ["markdown", "text", "json", "file"];

static TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<title[^>]*>([\s\S]*?)</title>").expect("pattern"));
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&(?:amp|lt|gt|quot|#39);").expect("pattern"));

pub(super) fn html_title(html: &str) -> Option<String> {
    let raw = TITLE.captures(html)?.get(1)?.as_str();
    // One pass, so `&amp;lt;` decodes to `&lt;`, not `<`.
    let decoded = ENTITY.replace_all(raw, |found: &regex::Captures<'_>| match &found[0] {
        "&amp;" => "&",
        "&lt;" => "<",
        "&gt;" => ">",
        "&quot;" => "\"",
        _ => "'",
    });
    let mut title = String::new();
    for word in decoded
        .split(nerve_compat::text::is_whitespace)
        .filter(|word| !word.is_empty())
    {
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(word);
    }
    (!title.is_empty()).then_some(title)
}

fn base_content_type(content_type: &str) -> String {
    let base = content_type.split(';').next().unwrap_or_default();
    nerve_compat::text::to_lower_case(nerve_compat::text::trim(base))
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

pub(super) fn fetch(call: Call) -> Result<PreparedCall, SdkError> {
    let Some(url) = call
        .options
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !nerve_compat::text::trim(url).is_empty())
        .map(str::to_string)
    else {
        return Err(invalid("url must be a non-empty string."));
    };
    let wanted = match call.options.get("as") {
        None => None,
        Some(value) => match value.as_str().filter(|v| FETCH_AS.contains(v)) {
            Some(value) => Some(value.to_string()),
            None => {
                return Err(invalid(format!(
                    "as must be one of: {}.",
                    FETCH_AS.join(", ")
                )));
            }
        },
    };
    let name = call
        .options
        .get("name")
        .map(|name| assert_name(Some(name)))
        .transpose()?;
    // Checked as the core `web_fetch` tool, so its URL rules and approvals apply.
    let check = direct("web_fetch", json!({ "url": url }), url.clone());
    let (env, services) = (call.env, call.services);
    Ok(prepared(
        vec![check],
        url.clone(),
        Box::pin(async move {
            let web = &services.web;
            let context = WebContext {
                guard: web.guard.clone(),
                network: web.network.clone(),
                html: web.html.clone(),
                artifact_dir: None,
                allow_private_network: web.allow_private_network,
                cancel: env.cancel.clone(),
            };
            let page = download(&context, &url)
                .await
                .map_err(|error| failed(error.to_string()))?;
            let base = base_content_type(&page.content_type);
            // An error status always comes back as a page: its body is a message.
            let text = is_text(&base) || page.status >= 400;
            if wanted.as_deref() == Some("file") || (wanted.is_none() && !text) {
                let name = match name {
                    Some(name) => name,
                    None => artifacts::fresh_name(&env, "web", extension(&base)).await?,
                };
                return Ok(artifacts::write(&env, &name, &page.body).await?.into());
            }
            if !text {
                let shown = if base.is_empty() { "binary" } else { &base };
                return Err(failed(format!(
                    "{shown} content cannot be read as {}; use as: \"file\" to save it.",
                    wanted.unwrap_or_default()
                )));
            }
            let source = String::from_utf8_lossy(&page.body).into_owned();
            let mut result = json!({
                "url": page.url,
                "status": page.status,
                "contentType": page.content_type,
            });
            let kind = wanted.as_deref().unwrap_or(if base == "application/json" {
                "json"
            } else {
                "markdown"
            });
            if kind == "json" {
                result["content"] = match serde_json::from_str(&source) {
                    Ok(value) => value,
                    Err(_) if wanted.is_some() => {
                        return Err(failed(format!(
                            "{} did not return valid JSON; use as: \"text\".",
                            page.url
                        )));
                    }
                    Err(_) => source.into(),
                };
                return Ok(result);
            }
            let html = base == "text/html";
            if html && let Some(title) = html_title(&source) {
                result["title"] = title.into();
            }
            result["content"] = if kind == "markdown" && html {
                web.html
                    .convert(source, &env.cancel)
                    .await
                    .map_err(|error| failed(error.to_string()))?
                    .into()
            } else {
                source.into()
            };
            Ok(result)
        }),
    ))
}
