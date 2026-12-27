//! `/api/auth/*` and `/api/provider-keys*` over `nerve-pi` (area 06).

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use nerve_contracts::{RespondOAuthFlowRequest, SetProviderApiKeyRequest, StartOAuthFlowRequest};
use nerve_pi::operations::{OperationError, Operations};
use nerve_pi::signin::FlowResponse;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::http::body;
use crate::http::error::{HttpError, json_response};

type Reply = Result<Response, HttpError>;
type Shared = State<Arc<Operations>>;

pub fn router(operations: Arc<Operations>) -> Router {
    Router::new()
        .route("/api/auth/providers", get(providers))
        .route("/api/auth/providers/{provider}", delete(sign_out))
        .route("/api/auth/credential-key", get(credential_key))
        .route("/api/auth/oauth/flows", post(start_flow))
        .route("/api/auth/oauth/flows/{flow}", get(flow))
        .route("/api/auth/oauth/flows/{flow}/respond", post(respond))
        .route("/api/auth/oauth/flows/{flow}/cancel", post(cancel))
        .route("/api/provider-keys", get(keys).put(set_key))
        .route("/api/provider-keys/{provider}", delete(delete_key))
        .with_state(operations)
}

fn invalid() -> HttpError {
    HttpError::new(
        StatusCode::BAD_REQUEST,
        "VALIDATION_ERROR",
        "Invalid request body.",
    )
}

fn reply(result: Result<Value, OperationError>) -> Reply {
    match result {
        Ok(value) => Ok(json_response(StatusCode::OK, &value)),
        Err(error) => Err(HttpError::new(
            StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            error.code,
            error.message,
        )),
    }
}

/// The body, once it has the shape `T` of the contracts.
async fn checked<T: DeserializeOwned>(request: Body) -> Result<Value, HttpError> {
    let bytes = body::read(request, None, invalid()).await?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    serde_json::from_value::<T>(value.clone()).map_err(|_| invalid())?;
    Ok(value)
}

async fn providers(State(operations): Shared) -> Reply {
    reply(operations.auth_providers().await)
}

async fn sign_out(State(operations): Shared, Path(provider): Path<String>) -> Reply {
    reply(operations.delete_auth_provider(&provider).await)
}

async fn credential_key(State(operations): Shared) -> Reply {
    reply(operations.credential_key())
}

async fn start_flow(State(operations): Shared, request: Body) -> Reply {
    let body = checked::<StartOAuthFlowRequest>(request).await?;
    let provider = body["provider"].as_str().ok_or_else(invalid)?;
    reply(operations.start_flow(provider).await)
}

async fn flow(State(operations): Shared, Path(flow): Path<String>) -> Reply {
    reply(operations.flow(&flow).await)
}

async fn respond(State(operations): Shared, Path(flow): Path<String>, request: Body) -> Reply {
    let body = checked::<RespondOAuthFlowRequest>(request).await?;
    let response: FlowResponse = serde_json::from_value(body).map_err(|_| invalid())?;
    reply(operations.respond_flow(&flow, response).await)
}

async fn cancel(State(operations): Shared, Path(flow): Path<String>) -> Reply {
    reply(operations.cancel_flow(&flow).await)
}

async fn keys(State(operations): Shared) -> Reply {
    reply(operations.provider_keys().await)
}

async fn set_key(State(operations): Shared, request: Body) -> Reply {
    let body = checked::<SetProviderApiKeyRequest>(request).await?;
    reply(operations.set_provider_key(&body).await)
}

async fn delete_key(State(operations): Shared, Path(provider): Path<String>) -> Reply {
    reply(operations.delete_provider_key(&provider).await)
}
