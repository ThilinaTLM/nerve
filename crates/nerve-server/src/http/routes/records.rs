//! `GET /api/assets/:assetId`, the images of conversations, and
//! `GET /api/projects/:projectId`, the record of a project.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use nerve_core::store::{assets, conversations, projects};
use nerve_core::{Engine, ErrorKind};
use nerve_storage::db::{Db, DbError};
use serde_json::{Value, json};

use crate::http::error::{HttpError, json_response};

const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

#[derive(Clone)]
struct Records {
    db: Db,
    engine: Engine,
}

fn internal(error: impl std::fmt::Display) -> HttpError {
    HttpError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "INTERNAL_ERROR",
        error.to_string(),
    )
}

pub fn router(db: Db, engine: Engine) -> Router {
    Router::new()
        .route("/api/assets/{asset}", get(asset))
        .route("/api/projects/{project}", get(project))
        .with_state(Records { db, engine })
}

/// The media type of an asset that is an image of a conversation that exists.
async fn image_type(db: &Db, id: String) -> Result<Option<String>, HttpError> {
    let found = db.call(move |session| {
        let db = session.conn();
        let read = || {
            let Some(asset) = assets::get(db, &id)? else {
                return Ok(None);
            };
            if !conversations::exists(db, &asset.conversation_id)? {
                return Ok(None);
            }
            Ok::<_, nerve_core::Error>(Some(serde_json::to_value(asset)?))
        };
        Ok::<_, DbError>(read().map_err(|error| error.to_string()))
    });
    let found: Option<Value> = found.await.map_err(internal)?.map_err(internal)?;
    Ok(found
        .filter(|asset| asset["category"] == "image")
        .and_then(|asset| asset["mediaType"].as_str().map(str::to_owned))
        .filter(|media| IMAGE_TYPES.contains(&media.as_str())))
}

fn missing() -> HttpError {
    HttpError::new(StatusCode::NOT_FOUND, "ASSET_NOT_FOUND", "Asset not found.")
}

/// Only a row or file that is gone reads as missing; an unsafe or damaged one
/// is an error.
fn read_failure(error: nerve_core::Error) -> HttpError {
    match error.kind {
        ErrorKind::NotFound => missing(),
        _ => internal(error),
    }
}

async fn asset(
    State(records): State<Records>,
    Path(id): Path<String>,
) -> Result<Response, HttpError> {
    let media = image_type(&records.db, id.clone())
        .await?
        .ok_or_else(missing)?;
    let bytes = records.engine.read_asset(&id).await.map_err(read_failure)?;
    let headers = [
        (header::CONTENT_TYPE, media),
        (header::CACHE_CONTROL, "private, max-age=86400".to_owned()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    Ok((headers, bytes).into_response())
}

async fn project(
    State(records): State<Records>,
    Path(id): Path<String>,
) -> Result<Response, HttpError> {
    let missing = id.clone();
    let found = records.db.call(move |session| {
        Ok::<_, DbError>(projects::get(session.conn(), &id).map_err(|e| e.to_string()))
    });
    let found = found.await.map_err(internal)?.map_err(internal)?;
    let project = found.ok_or_else(|| internal(format!("Project not found: {missing}")))?;
    Ok(json_response(StatusCode::OK, &json!(project)))
}

#[cfg(test)]
#[path = "tests/records.rs"]
mod tests;
