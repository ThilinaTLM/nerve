//! `/api/logs*`, present only with application logging on.

use std::collections::HashMap;

use axum::Router;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use nerve_contracts::{
    ApplicationLogQuery, ApplicationLogSource, ClientApplicationLogRequest,
    ClientApplicationLogRequestLogsItemSource as ClientSource,
};
use serde_json::{Map, Value, json};

use crate::diagnostics::log_store::{Entry, LogStore};
use crate::http::body;
use crate::http::error::{HttpError, json_response};

type Reply = Result<Response, HttpError>;

fn invalid(message: &str) -> HttpError {
    HttpError::new(StatusCode::BAD_REQUEST, "VALIDATION_ERROR", message)
}

fn internal(error: impl std::fmt::Display) -> HttpError {
    HttpError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "INTERNAL_ERROR",
        error.to_string(),
    )
}

pub fn router(store: LogStore) -> Router {
    Router::new()
        .route("/api/logs", get(query))
        .route("/api/logs/client", post(client))
        .with_state(store)
}

async fn query(
    State(store): State<LogStore>,
    Query(parameters): Query<HashMap<String, String>>,
) -> Reply {
    let query = parse_query(parameters).ok_or_else(|| invalid("Invalid log query."))?;
    let page = store.query(query).await.map_err(internal)?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::to_value(page).map_err(internal)?,
    ))
}

fn parse_query(parameters: HashMap<String, String>) -> Option<ApplicationLogQuery> {
    let mut object = Map::new();
    for (name, value) in parameters {
        let value = match name.as_str() {
            "sinceSeq" | "beforeSeq" | "limit" => Value::from(value.parse::<u64>().ok()?),
            _ => Value::from(value),
        };
        object.insert(name, value);
    }
    let query: ApplicationLogQuery = serde_json::from_value(Value::Object(object)).ok()?;
    let in_range = query.before_seq != Some(0)
        && query.limit.is_none_or(|limit| (1..=500).contains(&limit))
        && query.component.as_deref() != Some("");
    in_range.then_some(query)
}

async fn client(State(store): State<LogStore>, request: Body) -> Reply {
    let bytes = body::read(request, None, invalid("Invalid request body.")).await?;
    let request: ClientApplicationLogRequest =
        serde_json::from_slice(&bytes).map_err(|_| invalid("Invalid request body."))?;
    let well_formed = (1..=50).contains(&request.logs.len())
        && request
            .logs
            .iter()
            .all(|log| !log.component.is_empty() && !log.message.is_empty());
    if !well_formed {
        return Err(invalid("Invalid request body."));
    }
    for log in request.logs {
        let mut entry = Entry::new(log.level, log.component, log.message);
        entry.source = match log.source {
            Some(ClientSource::Desktop) => ApplicationLogSource::Desktop,
            Some(ClientSource::Web) | None => ApplicationLogSource::Web,
        };
        entry.request_id = log.request_id;
        entry.project_id = log.project_id;
        entry.conversation_id = log.conversation_id;
        entry.agent_id = log.agent_id;
        entry.run_id = log.run_id;
        entry.tool_call_id = log.tool_call_id;
        entry.launch_id = log.launch_id;
        entry.duration_ms = log.duration_ms;
        entry.error = log.error;
        let mut context = log.context.unwrap_or_default();
        if let Some(ts) = log.ts {
            context.insert("clientTs".to_owned(), ts.into());
        }
        entry.context = Some(context);
        store.write(entry, true);
    }
    Ok(json_response(StatusCode::OK, &json!({ "ok": true })))
}
