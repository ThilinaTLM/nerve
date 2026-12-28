//! Runs an installed extension's credential code (`nerve-pi`'s `CredentialRuntime`): a fresh
//! sandbox per operation, disposed after it. Every service of its `ctx` is a host call;
//! `apply` has no network and only `signIn` has `ui`.
//!
//! Port of `tools/src/extension-host/credential-sandbox.ts`.

use super::error::ExtensionError;
use super::{crypto, wire};
use async_trait::async_trait;
use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use nerve_pi::accounts::extension::{
    CredentialRun, CredentialRuntime, CredentialServices, NEEDS_USER_MESSAGE,
};
use nerve_pi::ports::PortFuture;
use nerve_sandbox::{
    HostCalls, InvocationStatus, PersistentOptions, PersistentSandbox, SandboxLimits, runtime_slots,
};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::Url;

const RUNTIME: &str = include_str!("../../assets/credential-runtime.js");

/// Largest multipart body whose bytes a credential provider may read; digests have no limit.
const MAX_CREDENTIAL_BODY_BYTES: usize = 20 * 1024 * 1024;

/// The path of a loopback redirect URI: only characters a browser sends unchanged.
const LOOPBACK_PATH_RULE: &str = "a URL path such as `/oauth/callback`: segments of letters, digits and `._~-` between single slashes, no `.` or `..` segments, no query or fragment, at most 200 characters";

type Code = Shared<BoxFuture<'static, Result<String, String>>>;

#[derive(Debug, Default)]
pub struct SandboxCredentials;

fn limits(operation: &str) -> SandboxLimits {
    let (seconds, calls, output) = match operation {
        // The user may take minutes to approve a sign-in; the flow has its own timeout.
        "signIn" => (600, 500, 64),
        "refresh" => (60, 100, 64),
        "revoke" => (30, 50, 16),
        // Runs for every request: short, and no network to wait for.
        _ => (5, 50, 32),
    };
    SandboxLimits {
        memory_bytes: 64 * 1024 * 1024,
        time_per_invocation: Some(Duration::from_secs(seconds)),
        host_calls_per_invocation: calls,
        max_result_bytes: output * 1024,
        ..SandboxLimits::default()
    }
}

fn allowed(operation: &str, group: &str) -> bool {
    let groups: &[&str] = match operation {
        "signIn" => &["crypto", "http", "ui"],
        "refresh" | "revoke" => &["crypto", "http"],
        _ => &["crypto", "body"],
    };
    groups.contains(&group)
}

fn text<'a>(value: &'a Value, what: &str) -> Result<&'a str, ExtensionError> {
    value
        .as_str()
        .ok_or_else(|| ExtensionError::bad(format!("{what} must be a string.")))
}

fn loopback_path(options: &Value) -> Result<Option<&str>, ExtensionError> {
    if options.is_null() {
        return Ok(None);
    }
    let options = options
        .as_object()
        .ok_or_else(|| ExtensionError::bad("loopback options must be an object."))?;
    let Some(path) = options.get("path") else {
        return Ok(None);
    };
    let valid = |path: &&str| {
        let segments: Vec<&str> = path.split('/').collect();
        path.len() <= 200
            && path.starts_with('/')
            && path
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._~-/".contains(c))
            && !path.contains("//")
            && !segments.iter().any(|s| *s == "." || *s == "..")
    };
    path.as_str()
        .filter(valid)
        .map(Some)
        .ok_or_else(|| ExtensionError::bad(format!("loopback path must be {LOOPBACK_PATH_RULE}.")))
}

/// The host side of one operation.
struct Session {
    operation: &'static str,
    services: CredentialServices,
    loopbacks: Mutex<HashMap<String, Code>>,
}

impl Session {
    async fn serve(&self, method: &str, args: &[Value]) -> Result<Value, ExtensionError> {
        let group = method.split('.').next().unwrap_or_default();
        if !allowed(self.operation, group) {
            let network = if group == "http" && self.operation == "apply" {
                ": apply has no network"
            } else {
                ""
            };
            return Err(ExtensionError::denied(format!(
                "{method} is not available in {}{network}.",
                self.operation
            )));
        }
        let arg = |index: usize| args.get(index).unwrap_or(&Value::Null);
        let unknown = || ExtensionError::denied(format!("Unknown host method {method}."));
        match method {
            "crypto.hash" => Ok(wire::bytes(&crypto::hash(arg(0), arg(1))?)),
            "crypto.hmac" => Ok(wire::bytes(&crypto::hmac(arg(0), arg(1), arg(2))?)),
            "crypto.randomBytes" => Ok(wire::bytes(&crypto::random_bytes(arg(0))?)),
            "crypto.sign" => Ok(wire::bytes(&crypto::sign(arg(0))?)),
            "http.request" => {
                let http = self.services.http.as_ref();
                let http =
                    http.ok_or_else(|| ExtensionError::denied("There is no network here."))?;
                if !arg(0).is_object() && !arg(0).is_array() {
                    return Err(ExtensionError::bad("request must be an object."));
                }
                Ok(http.request(arg(0)).await?)
            }
            "body.digest" | "body.bytes" => {
                let body = self.services.body.as_ref();
                let body = body.ok_or_else(|| ExtensionError::bad("The request has no body."))?;
                if method == "body.bytes" {
                    if self.services.streamed && body.len() > MAX_CREDENTIAL_BODY_BYTES {
                        return Err(ExtensionError::bad(format!(
                            "The request body is streamed from a file and is larger than {} MiB, so this credential code cannot read its bytes. Use digest() or a smaller upload.",
                            MAX_CREDENTIAL_BODY_BYTES / 1024 / 1024
                        )));
                    }
                    return Ok(wire::bytes(body));
                }
                let algorithm = crypto::hash_algorithm(arg(0)).map_err(|_| {
                    let named = arg(0).as_str().unwrap_or_default();
                    ExtensionError::bad(format!(
                        "Unsupported digest algorithm {named}. Use sha256, sha384, sha512, sha1 or md5."
                    ))
                })?;
                Ok(wire::bytes(&crypto::digest(algorithm, body)))
            }
            _ if group == "ui" => self.ui(method, args).await,
            _ => Err(unknown()),
        }
    }

    async fn ui(&self, method: &str, args: &[Value]) -> Result<Value, ExtensionError> {
        let ui = self.services.ui.as_ref();
        let ui = ui.ok_or_else(|| ExtensionError::bad(NEEDS_USER_MESSAGE))?;
        let arg = |index: usize| args.get(index).unwrap_or(&Value::Null);
        match method {
            "ui.link" => {
                ui.link(text(arg(0), "url")?, arg(1).as_str()).await?;
                Ok(Value::Null)
            }
            "ui.deviceCode" => {
                ui.device_code(arg(0)).await;
                Ok(Value::Null)
            }
            "ui.choose" => {
                let message = text(arg(0), "message")?;
                let options = arg(1).as_array().map_or(&[][..], Vec::as_slice);
                let chosen = ui.choose(message, options).await;
                chosen.map(Value::from).map_err(ExtensionError::plain)
            }
            "ui.askText" => {
                let answer = ui.ask_text(text(arg(0), "message")?, arg(1)).await;
                answer.map(Value::from).map_err(ExtensionError::plain)
            }
            "ui.progress" => {
                ui.progress(text(arg(0), "message")?).await;
                Ok(Value::Null)
            }
            "ui.loopback" => {
                let listener = ui.loopback(loopback_path(arg(0))?).await;
                let listener = listener.map_err(ExtensionError::plain)?;
                let (redirect_uri, state) = (listener.redirect_uri.clone(), listener.state.clone());
                let code = async move { listener.code().await.map_err(|e| e.to_string()) };
                let mut loopbacks = self.loopbacks.lock().expect("loopbacks");
                let id = (loopbacks.len() + 1).to_string();
                loopbacks.insert(id.clone(), code.boxed().shared());
                Ok(json!({ "id": id, "redirectUri": redirect_uri, "state": state }))
            }
            "ui.loopback.wait" => {
                let id = text(arg(0), "id")?;
                let code = self.loopbacks.lock().expect("loopbacks").get(id).cloned();
                let code = code.ok_or_else(|| ExtensionError::bad("Unknown loopback listener."))?;
                let code = code.await.map_err(ExtensionError::plain)?;
                Ok(json!({ "code": code }))
            }
            _ => Err(ExtensionError::denied(format!(
                "Unknown host method {method}."
            ))),
        }
    }
}

#[async_trait]
impl HostCalls for Session {
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        let parsed: Value = serde_json::from_str(&args).map_err(|error| error.to_string())?;
        let result = if parsed["token"] == "credential" {
            let args = parsed["args"].as_array().map_or(&[][..], Vec::as_slice);
            self.serve(&method, args).await
        } else {
            Err(ExtensionError::denied("The call is no longer active."))
        };
        let reply = match result {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": error.to_wire() }),
        };
        Ok(reply.to_string())
    }
}

/// `host`, `path` and `query` of a URL, for code in a sandbox that has no `URL`.
fn request_of(request: &Value) -> Result<Value, String> {
    let url = request["url"].as_str().unwrap_or_default();
    let parsed = Url::parse(url).map_err(|_| "Invalid URL".to_owned())?;
    let host = match (parsed.host_str(), parsed.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (host, _) => host.unwrap_or_default().to_owned(),
    };
    let query: Vec<Value> = parsed
        .query_pairs()
        .map(|(name, value)| json!([name, value]))
        .collect();
    let body = match &request["bodySize"] {
        Value::Null if request.get("bodySize").is_some() => Value::Null,
        Value::Null => json!({}),
        size => json!({ "size": size }),
    };
    Ok(json!({
        "method": request["method"],
        "url": url,
        "host": host,
        "path": parsed.path(),
        "query": query,
        "headers": request["headers"],
        "body": body,
    }))
}

async fn invoke(run: CredentialRun) -> Result<Value, String> {
    let mut payload = Map::new();
    payload.insert("op".into(), run.operation.into());
    payload.insert("token".into(), "credential".into());
    payload.insert("account".into(), run.account);
    payload.insert("secrets".into(), json!(run.secrets));
    payload.insert("state".into(), run.state.unwrap_or(Value::Null));
    if let Some(request) = &run.request {
        payload.insert("request".into(), request_of(request)?);
    }
    let failed = |message: &str| format!("The credential provider failed: {message}");
    let session = Arc::new(Session {
        operation: run.operation,
        services: run.services,
        loopbacks: Mutex::default(),
    });
    let options = PersistentOptions {
        preludes: vec![RUNTIME.to_owned(), run.code.bundle.clone()],
        modules: Default::default(),
        limits: limits(run.operation),
        host: session,
        uncounted_host_methods: ["ui.link", "ui.deviceCode", "ui.progress"]
            .map(str::to_owned)
            .into(),
    };
    let sandbox = PersistentSandbox::open(options, runtime_slots())
        .await
        .map_err(|error| failed(&error.message))?;
    let reply = sandbox
        .invoke(
            "__nerveCredentialInvoke",
            Value::Object(payload).to_string(),
        )
        .await;
    sandbox.dispose();
    let reply = reply.map_err(|error| match error.status {
        InvocationStatus::Cancelled => error.message,
        _ => failed(&error.message),
    })?;
    let mut reply: Value = serde_json::from_str(&reply).map_err(|e| failed(&e.to_string()))?;
    if reply["ok"] != true {
        let fallback = "The credential provider failed.";
        return Err(ExtensionError::from_wire(&reply["error"], fallback).message);
    }
    Ok(reply["value"].take())
}

impl CredentialRuntime for SandboxCredentials {
    fn run(&self, run: CredentialRun) -> PortFuture<'_, Result<Value, String>> {
        let cancel = run.cancel.clone();
        Box::pin(async move {
            // Dropping the invocation disposes the sandbox.
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err("The operation was cancelled.".to_owned()),
                result = invoke(run) => result,
            }
        })
    }
}

#[cfg(test)]
#[path = "tests/credentials.rs"]
mod tests;
