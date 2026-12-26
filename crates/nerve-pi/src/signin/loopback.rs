//! Port of `domains/auth/loopback-listener.ts`: a one-shot listener on 127.0.0.1 for the
//! redirect of an authorization request. The pages and error texts are the released ones.

use nerve_compat::{base64, json as compat_json, utf16};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::{CancellationToken, DropGuard};
use url::Url;

/// Node's limit for request headers.
const MAX_HEAD: usize = 16 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(60);
const CLOSED: &str = "The sign-in redirect listener was closed.";
const PATH_RULE: &str = "a URL path such as `/oauth/callback`: segments of letters, digits and `._~-` between single slashes, no `.` or `..` segments, no query or fragment, at most 200 characters";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LoopbackError(pub String);

/// Dropping it closes the listener.
pub struct LoopbackListener {
    /// The `redirect_uri` to send with the authorization request.
    pub redirect_uri: String,
    /// The `state` to send with it; a redirect without it is refused.
    pub state: String,
    code: oneshot::Receiver<Result<String, LoopbackError>>,
    closed: CancellationToken,
    _guard: DropGuard,
}

impl LoopbackListener {
    /// The authorization code, or the service's refusal, or that the listener was closed.
    pub async fn code(self) -> Result<String, LoopbackError> {
        self.code
            .await
            .unwrap_or_else(|_| Err(LoopbackError(CLOSED.to_owned())))
    }

    pub fn close(&self) {
        self.closed.cancel();
    }
}

/// Only characters a browser sends unchanged: a path it would normalize never matches.
fn valid_path(path: &str) -> bool {
    utf16::len(path) <= 200
        && path.starts_with('/')
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._~-/".contains(c))
        && !path.contains("//")
        && !path.split('/').any(|segment| matches!(segment, "." | ".."))
}

/// `path` of the redirect URI defaults to `/callback`. `cancel` closes the listener.
pub async fn listen(
    path: Option<&str>,
    cancel: &CancellationToken,
) -> Result<LoopbackListener, LoopbackError> {
    let path = path.unwrap_or("/callback");
    if !valid_path(path) {
        let got = compat_json::stringify(utf16::truncate(path, 200)).unwrap_or_default();
        return Err(LoopbackError(format!(
            "The redirect path must be {PATH_RULE}; got {got}."
        )));
    }
    let failed = |error: &dyn std::fmt::Display| {
        LoopbackError(format!(
            "Could not listen for the sign-in redirect: {error}"
        ))
    };
    let mut random = [0u8; 16];
    aws_lc_rs::rand::fill(&mut random).map_err(|error| failed(&error))?;
    let state = base64::encode_url(&random);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|error| failed(&error))?;
    let port = listener
        .local_addr()
        .map_err(|error| failed(&error))?
        .port();
    let closed = cancel.child_token();
    let (sender, code) = oneshot::channel();
    tokio::spawn(serve(
        listener,
        path.to_owned(),
        state.clone(),
        sender,
        closed.clone(),
    ));
    Ok(LoopbackListener {
        redirect_uri: format!("http://127.0.0.1:{port}{path}"),
        state,
        code,
        _guard: closed.clone().drop_guard(),
        closed,
    })
}

type Outcome = Result<String, LoopbackError>;

struct Answer {
    status: &'static str,
    message: &'static str,
    /// Ends the listener.
    outcome: Option<Outcome>,
}

async fn serve(
    listener: TcpListener,
    path: String,
    state: String,
    sender: oneshot::Sender<Outcome>,
    closed: CancellationToken,
) {
    let (done, mut outcomes) = mpsc::channel::<Outcome>(1);
    // Ends the connections still open when the listener does.
    let connections = CancellationToken::new();
    let _guard = connections.clone().drop_guard();
    let outcome = loop {
        tokio::select! {
            () = closed.cancelled() => break Err(LoopbackError(CLOSED.to_owned())),
            Some(outcome) = outcomes.recv() => break outcome,
            accepted = listener.accept() => {
                let Ok((socket, _)) = accepted else {
                    continue;
                };
                let (path, state, done) = (path.clone(), state.clone(), done.clone());
                let connections = connections.clone();
                tokio::spawn(async move {
                    tokio::select! {
                        () = connections.cancelled() => {}
                        () = connection(socket, &path, &state, done) => {}
                    }
                });
            }
        }
    };
    let _ = sender.send(outcome);
}

async fn connection(mut socket: TcpStream, path: &str, state: &str, done: mpsc::Sender<Outcome>) {
    let Ok(Some(head)) = tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut socket)).await else {
        return;
    };
    let mut line = head.lines().next().unwrap_or_default().split(' ');
    let answer = answer(
        line.next().unwrap_or_default(),
        line.next().unwrap_or("/"),
        path,
        state,
    );
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Nerve</title><body style=\"font-family:system-ui;margin:3rem\"><p>{}</p>",
        answer.message
    );
    let response = format!(
        "HTTP/1.1 {}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        answer.status,
        body.len()
    );
    // The page is sent before the outcome ends the connections.
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
    if let Some(outcome) = answer.outcome {
        let _ = done.try_send(outcome);
    }
}

async fn read_head(socket: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0; 2048];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = socket.read(&mut chunk).await.ok()?;
        if read == 0 || head.len() + read > MAX_HEAD {
            return None;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

fn answer(method: &str, target: &str, path: &str, state: &str) -> Answer {
    let reply = |status, message| Answer {
        status,
        message,
        outcome: None,
    };
    let url = Url::parse("http://127.0.0.1").and_then(|base| base.join(target));
    let url = match url {
        Ok(url) if method == "GET" && url.path() == path => url,
        _ => return reply("404 Not Found", "Not found."),
    };
    let get = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if get("state").as_deref() != Some(state) {
        return reply(
            "400 Bad Request",
            "This sign-in link does not belong to the active sign-in.",
        );
    }
    let present = |name: &str| get(name).filter(|value| !value.is_empty());
    if let Some(error) = present("error") {
        let description = present("error_description")
            .map(|description| format!(" ({description})"))
            .unwrap_or_default();
        return Answer {
            status: "200 OK",
            message: "Sign-in was refused. You can close this tab.",
            outcome: Some(Err(LoopbackError(format!(
                "The service refused the sign-in: {error}{description}"
            )))),
        };
    }
    match present("code") {
        Some(code) => Answer {
            status: "200 OK",
            message: "Signed in. You can close this tab and return to Nerve.",
            outcome: Some(Ok(code)),
        },
        None => reply(
            "400 Bad Request",
            "The redirect carried no authorization code.",
        ),
    }
}

#[cfg(test)]
#[path = "tests/loopback.rs"]
mod tests;
