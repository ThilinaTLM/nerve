//! `/api/settings` and `/api/settings/health`: the saved settings, which user
//! documents are invalid, and the user's choice of resetting or rereading one.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use nerve_config::home::{HomeDocument, HomeSettings};
use nerve_config::permissions::PermissionSource;
use nerve_contracts::SettingsResolutionRequest;
use nerve_pi::effects::AccountEffects;
use nerve_storage::paths::HomePaths;
use serde_json::{Value, json};

use crate::effects::Effects;
use crate::http::body;
use crate::http::error::{HttpError, json_response};
use crate::ws::hub::Hub;
use nerve_protocol::ports::NoticeSink;

pub struct SettingsHealthRoutes {
    pub home: std::path::PathBuf,
    pub settings: HomeSettings,
    pub permissions: PermissionSource,
    pub effects: Arc<Effects>,
    pub hub: Arc<Hub>,
}

type Shared = State<Arc<SettingsHealthRoutes>>;

pub fn router(routes: Arc<SettingsHealthRoutes>) -> Router {
    Router::new()
        .route("/api/settings", get(current))
        .route("/api/settings/health", get(health))
        .route("/api/settings/health/resolve", post(resolve))
        .with_state(routes)
}

fn failure(status: StatusCode, message: &str) -> Response {
    json_response(status, &json!({ "error": { "message": message } }))
}

async fn report(settings: &HomeSettings) -> Value {
    let invalid: Vec<Value> = settings
        .health()
        .await
        .into_iter()
        .map(|problem| {
            json!({
                "id": problem.id.id(),
                "path": problem.path.to_string_lossy(),
                "reason": problem.reason,
            })
        })
        .collect();
    json!({ "invalid": invalid })
}

async fn current(State(routes): Shared) -> Result<Response, HttpError> {
    let settings = routes.settings.current().settings().map_err(|error| {
        HttpError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            error.to_string(),
        )
    })?;
    Ok(json_response(StatusCode::OK, &json!(settings)))
}

async fn health(State(routes): Shared) -> Response {
    json_response(StatusCode::OK, &report(&routes.settings).await)
}

/// The providers `providers.json` names anywhere.
fn providers(settings: &HomeSettings) -> BTreeSet<String> {
    let documents = settings.current();
    let document = documents.get(HomeDocument::Providers);
    [
        ("providers", "id"),
        ("models", "provider"),
        ("authentication", "provider"),
    ]
    .into_iter()
    .flat_map(|(list, key)| {
        let entries = document[list].as_array().into_iter().flatten();
        entries.filter_map(move |entry| entry[key].as_str().map(str::to_owned))
    })
    .collect()
}

async fn resolve(State(routes): Shared, request: Body) -> Result<Response, HttpError> {
    let invalid = || {
        failure(
            StatusCode::BAD_REQUEST,
            "Choose a settings document and reset or reload.",
        )
    };
    let bytes = body::read(
        request,
        None,
        HttpError::new(
            StatusCode::BAD_REQUEST,
            "VALIDATION_ERROR",
            "Choose a settings document and reset or reload.",
        ),
    )
    .await?;
    let Some(choice) = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|value| nerve_contracts::decode::<SettingsResolutionRequest>(&value).ok())
    else {
        return Ok(invalid());
    };
    Ok(match apply(&routes, &choice).await {
        Ok(health) => json_response(StatusCode::OK, &health),
        Err(error) => failure(StatusCode::CONFLICT, &error.to_string()),
    })
}

async fn apply(
    routes: &SettingsHealthRoutes,
    choice: &SettingsResolutionRequest,
) -> nerve_config::Result<Value> {
    let settings = &routes.settings;
    let choice = serde_json::to_value(choice)
        .map_err(|error| nerve_config::ConfigError::msg(error.to_string()))?;
    let id = HomeDocument::parse(choice["id"].as_str().unwrap_or_default())?;
    let mut known = providers(settings);
    if choice["action"] == "reset" {
        settings.reset(id).await?;
    } else {
        let home = settings.clone();
        settings
            .serialize(async move {
                home.reload(id).await;
                Ok(())
            })
            .await?;
    }
    if id == HomeDocument::Permissions {
        let path = HomePaths::new(&routes.home).permissions_config;
        routes.permissions.reload(Some(&[path])).await;
    }
    let home = settings.clone();
    settings
        .serialize(async move {
            home.reread().await;
            Ok(())
        })
        .await?;
    let health = report(settings).await;
    if !settings.is_invalid(id) {
        if id == HomeDocument::Providers {
            known.extend(providers(settings));
            for provider in known {
                routes.effects.provider_catalog_changed(&provider).await;
                let data = json!({ "provider": provider });
                routes.hub.publish("providers.catalog_changed", data);
            }
        }
        routes.effects.settings_changed();
        let saved = serde_json::to_value(settings.current().settings()?)
            .map_err(|error| nerve_config::ConfigError::msg(error.to_string()))?;
        routes
            .hub
            .publish("settings.updated", json!({ "settings": saved }));
    }
    Ok(health)
}
