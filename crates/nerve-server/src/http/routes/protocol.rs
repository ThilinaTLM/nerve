//! `POST /api/protocol/v1`: workbench operations without a session (`nerve-protocol`).

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use nerve_contracts::{NerveErrorCode, PeerDescriptor, PeerRole, ProtocolRequestMessage};
use nerve_protocol::dispatch::{Caller, Channel, Dispatcher, Operations, http_status, redact};
use nerve_protocol::ports::Ctx;
use nerve_protocol::server::SessionConfig;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::http::body;
use crate::http::error::HttpError;

const CONTENT_TYPE: &str = "application/vnd.nerve.protocol.v1+json";
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
struct Http {
    dispatcher: Dispatcher,
    /// What the workbench channel serves; HTTP serves no more.
    capabilities: Arc<[String]>,
    server: PeerDescriptor,
    cancel: CancellationToken,
}

pub fn router(operations: Arc<Operations>, daemon_id: String, cancel: CancellationToken) -> Router {
    Router::new()
        .route("/api/protocol/v1", post(dispatch))
        .with_state(Http {
            dispatcher: Dispatcher::new(operations, Channel::Workbench),
            capabilities: Channel::Workbench.capabilities().into(),
            server: SessionConfig::server_peer(daemon_id),
            cancel,
        })
}

/// A refusal before or instead of a result.
struct Refusal {
    reply_to: Option<String>,
    code: NerveErrorCode,
    message: String,
    status: u16,
    close: bool,
    retryable: Option<bool>,
    details: Option<Value>,
    recovery: Option<Value>,
}

impl Refusal {
    fn new(code: NerveErrorCode, message: &str, status: u16) -> Self {
        Refusal {
            reply_to: None,
            code,
            message: message.to_owned(),
            status,
            close: false,
            retryable: None,
            details: None,
            recovery: None,
        }
    }

    fn too_large() -> Self {
        let mut refusal = Self::new(
            NerveErrorCode::MessageTooLarge,
            "Request body is too large",
            413,
        );
        refusal.close = true;
        refusal
    }
}

async fn dispatch(State(http): State<Http>, headers: HeaderMap, request: Body) -> Response {
    match accept(&http, &headers, request).await {
        Ok(response) => response,
        Err(Unanswered::Http(error)) => error.into_response(),
        Err(Unanswered::Refused(refusal)) => refuse(&http, *refusal),
    }
}

enum Unanswered {
    /// The body did not arrive.
    Http(HttpError),
    Refused(Box<Refusal>),
}

impl From<Refusal> for Unanswered {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(Box::new(refusal))
    }
}

async fn accept(http: &Http, headers: &HeaderMap, request: Body) -> Result<Response, Unanswered> {
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > MAX_BODY_BYTES as u64) {
        return Err(Refusal::too_large().into());
    }
    let marker = HttpError::new(StatusCode::PAYLOAD_TOO_LARGE, "MESSAGE_TOO_LARGE", "");
    let bytes = body::read(request, Some(MAX_BODY_BYTES), marker)
        .await
        .map_err(|error| {
            if error.status == StatusCode::PAYLOAD_TOO_LARGE {
                Refusal::too_large().into()
            } else {
                Unanswered::Http(error)
            }
        })?;
    let raw = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes)).map_err(|_| {
        Refusal::new(
            NerveErrorCode::InvalidJson,
            "Request body is not valid JSON",
            400,
        )
    })?;
    let message = nerve_contracts::normalize::<ProtocolRequestMessage>(&raw).map_err(|issues| {
        let mut refusal = Refusal::new(
            NerveErrorCode::InvalidMessage,
            "Protocol request envelope is invalid",
            400,
        );
        refusal.reply_to = message_id(&raw);
        refusal.details = Some(issues.flatten());
        refusal
    })?;
    let id = message["id"].as_str().unwrap_or_default().to_owned();
    let data = &message["data"];
    let refused = |error: nerve_contracts::ErrorData| {
        let status = http_status(error.code);
        let mut refusal = Refusal::new(error.code, &error.message, status);
        refusal.reply_to = Some(id.clone());
        refusal.close = error.close.unwrap_or(false);
        refusal.retryable = Some(error.retryable);
        refusal.details = error.details.map(Value::Object);
        refusal.recovery = error.recovery.and_then(|r| serde_json::to_value(r).ok());
        refusal
    };
    let target = serde_json::from_value::<PeerRole>(message["target"]["role"].clone())
        .map_err(|_| Refusal::new(NerveErrorCode::InvalidMessage, "Invalid target", 400))?;
    let caller = Caller {
        target,
        session: false,
        capabilities: Some(&http.capabilities),
    };
    let ctx = Ctx {
        cancel: http.cancel.clone(),
        ..Ctx::default()
    };
    let call = http
        .dispatcher
        .prepare(data, &caller, ctx)
        .map_err(&refused)?;
    let result = call.run.await.map_err(&refused)?;
    let cursor = result.get("cursor").cloned();
    let mut response = Map::new();
    response.insert("ok".into(), true.into());
    response.insert("method".into(), data["method"].clone());
    response.insert("result".into(), result);
    if let Some(cursor) = cursor {
        response.insert("cursor".into(), cursor);
    }
    Ok(reply(http, "response", &response, Some(id), 200))
}

/// `String(raw.id)` of a body that has one.
fn message_id(raw: &Value) -> Option<String> {
    raw.get("id").map(|id| match id {
        Value::String(id) => id.clone(),
        other => nerve_compat::json::stringify_value(other),
    })
}

fn refuse(http: &Http, refusal: Refusal) -> Response {
    let retryable = refusal
        .retryable
        .unwrap_or(refusal.status == 429 || refusal.status >= 500);
    let recovery = refusal.recovery.or_else(|| {
        (refusal.status == 429).then(|| json!({ "action": "retry", "retryAfterMs": 10_000 }))
    });
    let mut error = json!({
        "code": refusal.code,
        "message": refusal.message,
        "retryable": retryable,
        "close": refusal.close,
    });
    if let Some(details) = refusal.details {
        error["details"] = redact(&details, 0);
    }
    if let Some(recovery) = recovery {
        error["recovery"] = recovery;
    }
    reply(http, "error", &error, refusal.reply_to, refusal.status)
}

fn reply<T: serde::Serialize>(
    http: &Http,
    kind: &str,
    data: &T,
    reply_to: Option<String>,
    status: u16,
) -> Response {
    let client = PeerDescriptor {
        role: PeerRole::Ui,
        id: None,
        name: None,
        instance_id: None,
    };
    let mut message = nerve_protocol::envelope::message(kind, data, &http.server, &client);
    message.reply_to = reply_to.clone();
    message.correlation_id = reply_to;
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = nerve_compat::json::stringify(&message).unwrap_or_default();
    let mut response = (status, body).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(CONTENT_TYPE));
    response
}
