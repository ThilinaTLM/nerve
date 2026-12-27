//! What the last upgrade set aside, until the user dismisses it.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use nerve_storage::home::{dismiss_report, is_step_id, unseen_upgrade_reports};
use serde_json::json;

use crate::http::error::json_response;

pub fn router(home: PathBuf) -> Router {
    Router::new()
        .route("/api/storage/upgrade-reports", get(unseen))
        .route("/api/storage/upgrade-reports/{step}/dismiss", post(dismiss))
        .with_state(Arc::new(home))
}

fn failure(status: StatusCode, message: &str) -> Response {
    json_response(status, &json!({ "error": message }))
}

async fn unseen(State(home): State<Arc<PathBuf>>) -> Response {
    json_response(
        StatusCode::OK,
        &json!({ "reports": unseen_upgrade_reports(&home) }),
    )
}

async fn dismiss(State(home): State<Arc<PathBuf>>, Path(step): Path<String>) -> Response {
    if !is_step_id(&step) {
        return failure(StatusCode::BAD_REQUEST, "Invalid upgrade step id.");
    }
    match dismiss_report(&home, &step).await {
        Ok(true) => json_response(StatusCode::OK, &json!({ "ok": true })),
        Ok(false) => failure(StatusCode::NOT_FOUND, "Upgrade report not found."),
        Err(error) => failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}
