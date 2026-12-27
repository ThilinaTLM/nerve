//! The reference's `http.test.ts`: where a credential goes and what comes back.

use super::*;
use crate::host::{AccountSelection, Extension, ExtensionAccounts, HostPorts};
use crate::quick::{Registry, RunEnv, RunHost};
use crate::runtime::WebServices;
use async_trait::async_trait;
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_tools::compat_js::{CompatBundle, HtmlHost};
use serde_json::json;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

/// `(authorization header or `-`, request target, body)`.
type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

/// Answers each request with the next head (status line and headers), else `200`.
async fn serve(heads: Vec<String>) -> (String, Seen) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let log = seen.clone();
    let mut heads: VecDeque<String> = heads.into();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut data = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                data.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&data).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    if read == 0 {
                        break;
                    }
                    continue;
                };
                let header = |wanted: &str| {
                    head.lines().find_map(|line| {
                        let (name, value) = line.split_once(": ")?;
                        name.eq_ignore_ascii_case(wanted).then(|| value.to_owned())
                    })
                };
                let length = header("content-length").and_then(|v| v.parse().ok());
                if body.len() < length.unwrap_or(0) && read > 0 {
                    continue;
                }
                let target = head.split(' ').nth(1).unwrap_or_default().to_owned();
                let authorization = header("authorization").unwrap_or_else(|| "-".into());
                log.lock()
                    .unwrap()
                    .push((authorization, target, body.to_owned()));
                break;
            }
            let head = heads.pop_front().unwrap_or_else(|| "200 OK".into());
            let answer =
                format!("HTTP/1.1 {head}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    (base, seen)
}

struct Accounts {
    state: CredentialState,
    /// The bearer token; a refresh replaces it with `fresh`.
    token: Mutex<String>,
    query: BTreeMap<String, String>,
    refused: bool,
    asked: Mutex<Vec<String>>,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            state: CredentialState::Ready,
            token: Mutex::new("SECRET".into()),
            query: BTreeMap::new(),
            refused: false,
            asked: Mutex::default(),
        }
    }
}

#[async_trait]
impl ExtensionAccounts for Accounts {
    async fn get(&self, kind: &str, id: &str, _: AccountSelection<'_>) -> Option<Value> {
        Some(json!({ "id": id, "name": "A", "kind": kind, "fields": {} }))
    }
    async fn state(&self, _: &str, _: &str) -> CredentialState {
        self.state
    }
    async fn problem(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    async fn apply(
        &self,
        _: &str,
        _: &str,
        request: ApplyInput,
    ) -> Result<Application, ExtensionError> {
        self.asked.lock().unwrap().push(request.url);
        if self.refused {
            return Ok(Application::Refused(CredentialState::Failed));
        }
        let bearer = format!("Bearer {}", self.token.lock().unwrap());
        Ok(Application::Applied {
            headers: BTreeMap::from([("authorization".to_owned(), bearer)]),
            query: self.query.clone(),
        })
    }
    async fn refresh_after_rejection(&self, _: &str, _: &str, _: i64) -> bool {
        *self.token.lock().unwrap() = "fresh".into();
        true
    }
    fn platform_kinds(&self, _: &str) -> Vec<AccountKind> {
        Vec::new()
    }
}

/// An extension that may reach `network` and has one account for `origin`.
fn context(network: &[&str], origin: &str, accounts: Arc<Accounts>) -> Context {
    let data = json!({
        "id": "test",
        "name": "Test",
        "description": "Test",
        "settings": { "fields": {
            "account": { "type": "account", "label": "Account", "kind": "demo" },
        } },
        "accounts": { "demo": {
            "label": "Demo account",
            "fields": {},
            "auth": { "scheme": "bearer" },
            "origins": [origin],
        } },
        "permissions": { "network": network },
    });
    let extension =
        Extension::from_data(&data.to_string(), "user", "".into(), BTreeMap::new()).unwrap();
    let registry = Registry::new(|_| None, Vec::new(), BTreeMap::new()).unwrap();
    let env = RunEnv::new(
        RunHost {
            cwd: "/tmp".into(),
            conversation_dir: None,
            availability: BTreeMap::new(),
            ports: Default::default(),
        },
        Arc::new(registry),
        CancellationToken::new(),
    );
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    let chosen = json!({ "account": "a" }).as_object().cloned().unwrap();
    Context {
        extension: Arc::new(extension),
        ports: HostPorts {
            settings: Arc::new(move |_| chosen.clone()),
            accounts,
            models: None,
            store: None,
        },
        env,
        web: WebServices {
            guard: UrlGuard::default(),
            network: NetworkSettings::default(),
            html: HtmlHost::new(CompatBundle::load(&assets).unwrap()),
            allow_private_network: true,
        },
        progress: Arc::new(|_, _| true),
        authorized_reads: Arc::default(),
    }
}

fn call(url: String) -> Value {
    json!({ "url": url, "auth": { "account": "account" }, "response": "text" })
}

fn authorizations(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().map(|s| s.0.clone()).collect()
}

#[tokio::test]
async fn a_redirect_to_another_allowed_origin_gets_no_credential() {
    let (other, seen_other) = serve(Vec::new()).await;
    let other = other.replace("127.0.0.1", "localhost");
    let (home, seen_home) = serve(vec![format!("302 Found\r\nlocation: {other}/landing")]).await;
    let accounts = Arc::new(Accounts::default());
    let context = context(&[&home, &other], &home, accounts.clone());
    let response = request(&context, &call(format!("{home}/start")))
        .await
        .unwrap();
    assert_eq!(response["status"], 200);
    assert_eq!(authorizations(&seen_home), ["Bearer SECRET"]);
    assert_eq!(authorizations(&seen_other), ["-"]);
    assert_eq!(accounts.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_query_credential_never_shows_in_the_result() {
    let (base, seen) = serve(Vec::new()).await;
    let accounts = Arc::new(Accounts {
        query: BTreeMap::from([("api_key".to_owned(), "S3 CRET&".to_owned())]),
        ..Accounts::default()
    });
    let context = context(&[&base], &base, accounts);
    let response = request(&context, &call(format!("{base}/json?q=1")))
        .await
        .unwrap();
    let sent = seen.lock().unwrap()[0].1.clone();
    assert!(
        sent.contains("q=1") && sent.contains("api_key=S3+CRET%26"),
        "{sent}"
    );
    let shown = response.to_string();
    assert!(
        !shown.contains("api_key") && !shown.contains("CRET"),
        "{shown}"
    );
}

#[tokio::test]
async fn an_account_without_a_usable_credential_sends_nothing() {
    let (base, seen) = serve(Vec::new()).await;
    let signed_out = Arc::new(Accounts {
        state: CredentialState::NeedsSignIn,
        ..Accounts::default()
    });
    let failing = Arc::new(Accounts {
        refused: true,
        ..Accounts::default()
    });
    for (accounts, expected) in [
        (signed_out, "needs sign-in"),
        (failing, "has a credential that does not work"),
    ] {
        let context = context(&[&base], &base, accounts);
        let error = request(&context, &call(format!("{base}/json")))
            .await
            .unwrap_err();
        assert!(error.message.contains(expected), "{}", error.message);
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_rejected_credential_is_refreshed_and_the_body_sent_again() {
    let (base, seen) = serve(vec!["401 Unauthorized".into()]).await;
    let context = context(&[&base], &base, Arc::default());
    let mut post = call(format!("{base}/x"));
    post["method"] = "POST".into();
    post["body"] = json!({ "json": { "a": 1 } });
    let response = request(&context, &post).await.unwrap();
    assert_eq!(response["status"], 200);
    assert_eq!(authorizations(&seen), ["Bearer SECRET", "Bearer fresh"]);
    let bodies: Vec<String> = seen.lock().unwrap().iter().map(|s| s.2.clone()).collect();
    assert_eq!(bodies, [r#"{"a":1}"#, r#"{"a":1}"#]);
}

#[tokio::test]
async fn an_origin_the_manifest_does_not_list_is_refused() {
    let (base, seen) = serve(Vec::new()).await;
    let context = context(&["https://example.com"], &base, Arc::default());
    let error = request(&context, &call(format!("{base}/x")))
        .await
        .unwrap_err();
    assert!(
        error.message.contains("permissions.network"),
        "{}",
        error.message
    );
    assert!(seen.lock().unwrap().is_empty());
}

/// A server that reads a request, writes `answer` and hangs up.
async fn hang_up(answer: &'static str) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.read(&mut [0u8; 4096]).await;
            let _ = socket.write_all(answer.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    base
}

#[tokio::test]
async fn a_request_without_a_response_is_worded_as_node_does() {
    let closed = "http://127.0.0.1:1";
    let cut = hang_up("HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\nab").await;
    let silent = hang_up("").await;
    for (url, message) in [
        (closed, "fetch failed"),
        (silent.as_str(), "fetch failed"),
        (cut.as_str(), "terminated"),
    ] {
        let context = context(&[url], url, Arc::new(Accounts::default()));
        let error = request(&context, &call(url.to_owned())).await.unwrap_err();
        assert_eq!(error.message, message);
        let error = crate::quick::SdkError::from(error);
        assert_eq!(error.code, crate::quick::HostErrorCode::BadRequest);
    }
    // A guarded request is made with `node:http`.
    let later = tokio::time::Instant::now() + std::time::Duration::from_secs(9);
    let context = context(&[closed], closed, Arc::new(Accounts::default()));
    for (url, message) in [
        (closed, "connect ECONNREFUSED 127.0.0.1:1"),
        (silent.as_str(), "socket hang up"),
    ] {
        let url = Url::parse(url).unwrap();
        let sent = send(
            &context,
            &url,
            Method::GET,
            HeaderMap::new(),
            None,
            false,
            later,
        )
        .await;
        assert_eq!(sent.unwrap_err().message, message);
    }
}
