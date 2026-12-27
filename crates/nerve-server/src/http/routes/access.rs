//! `/api/access/*`: the session probe, pairing, devices, audit and the local
//! token.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Extension, extract::Request};
use nerve_contracts::{
    PairRedeemRequest, PairingCodeCreateRequest, PushSubscription, RenameDeviceRequest,
    RevokeAllDevicesRequest,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::access::cookies;
use crate::access::gate::Principal;
use crate::access::service::{AccessService, RequestMeta};
use crate::http::auth::Caller;
use crate::http::body;
use crate::http::client::{ClientInfo, header_value};
use crate::http::error::{HttpError, json_response};

type Service = State<Arc<AccessService>>;
type Reply = Result<Response, HttpError>;

/// The context every handler reads.
struct Ctx {
    principal: Option<Principal>,
    client: ClientInfo,
    user_agent: Option<String>,
}

impl Ctx {
    fn of(request: &Request) -> Result<Self, HttpError> {
        let missing = || {
            HttpError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                "The request has no access context.",
            )
        };
        Ok(Ctx {
            principal: request
                .extensions()
                .get::<Caller>()
                .ok_or_else(missing)?
                .0
                .clone(),
            client: request
                .extensions()
                .get::<ClientInfo>()
                .ok_or_else(missing)?
                .clone(),
            user_agent: header_value(request.headers(), header::USER_AGENT.as_str()),
        })
    }

    fn meta(&self) -> RequestMeta<'_> {
        RequestMeta {
            client: &self.client,
            user_agent: self.user_agent.as_deref(),
        }
    }

    fn device(&self) -> Result<&str, HttpError> {
        self.session()?.device_id().ok_or_else(|| {
            HttpError::new(
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Push notifications are only available to paired devices.",
            )
        })
    }

    fn session(&self) -> Result<&Principal, HttpError> {
        self.principal.as_ref().ok_or_else(|| {
            HttpError::new(
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "Authentication required.",
            )
        })
    }
}

fn ok(value: &impl serde::Serialize) -> Reply {
    let value = serde_json::to_value(value).map_err(|error| {
        HttpError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            error.to_string(),
        )
    })?;
    Ok(json_response(StatusCode::OK, &value))
}

fn invalid() -> HttpError {
    HttpError::new(
        StatusCode::BAD_REQUEST,
        "VALIDATION_ERROR",
        "Invalid request body.",
    )
}

/// The body as `T`; an empty one reads as `{}`.
async fn parse<T: DeserializeOwned>(request: Body) -> Result<T, HttpError> {
    let bytes = body::read(request, None, invalid()).await?;
    let bytes: &[u8] = if bytes.is_empty() { b"{}" } else { &bytes };
    serde_json::from_slice(bytes).map_err(|_| invalid())
}

/// A string between 1 and `max` characters.
fn bounded(value: &str, max: usize) -> Result<&str, HttpError> {
    let length = value.encode_utf16().count();
    (length >= 1 && length <= max)
        .then_some(value)
        .ok_or_else(invalid)
}

pub fn router(service: Arc<AccessService>) -> Router {
    Router::new()
        .route("/api/access/session", get(session))
        .route("/api/access/push", get(push_state))
        .route(
            "/api/access/push/subscription",
            put(subscribe).delete(unsubscribe),
        )
        .route("/api/access/push/test", post(push_test))
        .route("/api/access/pair", post(pair))
        .route("/api/access/pairing-codes", post(pairing_code))
        .route("/api/access/socket-tickets", post(ticket))
        .route("/api/access/devices", get(devices))
        .route("/api/access/devices/revoke-all", post(revoke_all))
        .route(
            "/api/access/devices/{id}",
            patch(rename).merge(delete(revoke)),
        )
        .route("/api/access/logout", post(logout))
        .route("/api/access/audit", get(audit).merge(delete(clear_audit)))
        .route("/api/access/local-token/rotate", post(rotate))
        .with_state(service)
}

async fn session(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    ok(&access.session(ctx.principal.as_ref(), &ctx.client))
}

fn grant(issued: crate::access::service::IssuedGrant) -> Reply {
    let mut response = ok(&issued.grant)?;
    if let Some(cookie) = issued.cookie
        && let Ok(value) = HeaderValue::from_str(&cookie)
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    Ok(response)
}

async fn push_state(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    ok(&access.push.state(ctx.device()?).await?)
}

async fn subscribe(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let device = ctx.device()?;
    let subscription: PushSubscription = parse(request.into_body()).await?;
    if !subscription.endpoint.starts_with("https://")
        || url::Url::parse(&subscription.endpoint).is_err()
        || subscription.keys.p256dh.is_empty()
        || subscription.keys.auth.is_empty()
    {
        return Err(invalid());
    }
    ok(&access.push.subscribe(device, subscription).await?)
}

async fn unsubscribe(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    ok(&access.push.unsubscribe(ctx.device()?).await?)
}

async fn push_test(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    access.push.send_test(ctx.device()?).await?;
    ok(&json!({ "ok": true }))
}

async fn pair(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let input: PairRedeemRequest = parse(request.into_body()).await?;
    let issued = access
        .redeem_pairing(
            bounded(&input.code, 32)?,
            bounded(&input.device_name, 80)?,
            input.kind,
            input.delivery,
            ctx.meta(),
        )
        .await?;
    grant(issued)
}

async fn pairing_code(State(access): Service, request: Request) -> Reply {
    Ctx::of(&request)?.session()?;
    let input: PairingCodeCreateRequest = parse(request.into_body()).await?;
    if !(30..=300).contains(&input.ttl_seconds) {
        return Err(invalid());
    }
    ok(&access.create_pairing_code(input.purpose, input.ttl_seconds)?)
}

async fn ticket(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let ticket = access.issue_ticket(ctx.session()?.clone())?;
    ok(&json!({ "ticket": ticket }))
}

async fn devices(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let current = ctx.session()?.device_id();
    ok(&json!({ "devices": access.list_devices(current) }))
}

async fn rename(State(access): Service, Path(id): Path<String>, request: Request) -> Reply {
    Ctx::of(&request)?.session()?;
    let input: RenameDeviceRequest = parse(request.into_body()).await?;
    let name = bounded(input.name.trim(), 80)?;
    ok(&json!({ "device": access.rename_device(&id, name).await? }))
}

async fn revoke_all(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let current = ctx.session()?.device_id().map(str::to_owned);
    let input: RevokeAllDevicesRequest = parse(request.into_body()).await?;
    let keep = current.filter(|_| input.keep_current);
    let revoked = access.revoke_all(keep.as_deref(), ctx.meta()).await?;
    ok(&json!({ "revoked": revoked }))
}

async fn revoke(State(access): Service, Path(id): Path<String>, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    ctx.session()?;
    access.revoke_device(&id, "revoked", ctx.meta()).await?;
    ok(&json!({ "ok": true }))
}

async fn logout(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    if let Some(id) = ctx.session()?.device_id() {
        access.revoke_device(id, "logout", ctx.meta()).await?;
    }
    let mut response = ok(&json!({ "ok": true }))?;
    for cookie in cookies::clear() {
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    Ok(response)
}

async fn audit(
    State(access): Service,
    Query(query): Query<Vec<(String, String)>>,
    Extension(caller): Extension<Caller>,
) -> Response {
    if caller.0.is_none() {
        return HttpError::new(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Authentication required.",
        )
        .into_response();
    }
    let limit = query
        .iter()
        .find(|(name, _)| name == "limit")
        .and_then(|(_, value)| value.trim().parse::<f64>().ok())
        .filter(|limit| *limit != 0.0 && !limit.is_nan())
        .map_or(100, |limit| limit.clamp(1.0, 500.0) as usize);
    let events: Value = json!({ "events": access.audit.recent(limit).await });
    json_response(StatusCode::OK, &events)
}

async fn clear_audit(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    let by = ctx.session()?.device_id();
    access.clear_audit(by, ctx.meta()).await;
    ok(&json!({ "ok": true }))
}

async fn rotate(State(access): Service, request: Request) -> Reply {
    let ctx = Ctx::of(&request)?;
    if *ctx.session()? != Principal::Local {
        return Err(HttpError::new(
            StatusCode::FORBIDDEN,
            "LOCAL_ONLY",
            "This action is only available to the local owner on the host machine.",
        ));
    }
    let rotated_at = access.rotate_local_token(ctx.meta()).await?;
    ok(&json!({ "rotatedAt": rotated_at }))
}

#[cfg(test)]
#[path = "tests/access.rs"]
mod tests;
