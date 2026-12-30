//! File content, media, attachments, uploads, HTML previews, project icons and
//! the badges in Markdown files.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{
    DefaultBodyLimit, Extension, FromRequest, Multipart, Path, Query, Request, State,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post};
use nerve_contracts::{FilesystemFileQuery, HtmlPreviewRevokeRequest};
use nerve_workspace::ServiceError;
use nerve_workspace::badges::Badges;
use nerve_workspace::files::content::{
    ATTACHMENT_BODY_LIMIT, file_content, save_attachment, save_file_content,
};
use nerve_workspace::files::media::media_response;
use nerve_workspace::files::mutations::{UPLOAD_BODY_LIMIT, Upload, UploadFile, upload_files};
use nerve_workspace::files::project_directory;
use nerve_workspace::ports::Projects;
use nerve_workspace::preview::{HtmlPreviews, PREVIEW_BODY_LIMIT, PreviewResource};
use nerve_workspace::projects::ProjectIcons;
use serde_json::{Map, Value, json};
use tokio::io::AsyncReadExt;

use crate::http::body;
use crate::http::client::ConnInfo;
use crate::http::error::{HttpError, json_response};

#[derive(Clone)]
pub struct Routes {
    pub images: PathBuf,
    pub previews: HtmlPreviews,
    pub icons: ProjectIcons,
    pub badges: Badges,
    pub projects: Arc<dyn Projects>,
}

pub fn router(routes: Routes) -> Router {
    Router::new()
        .route("/api/filesystem/file", get(file).put(save))
        .route("/api/filesystem/media", get(media))
        .route("/api/filesystem/attachment", post(attachment))
        .route(
            "/api/filesystem/project/upload",
            post(upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/filesystem/html-preview", post(preview_create))
        .route("/api/filesystem/html-preview/{id}", delete(preview_revoke))
        .route("/html-preview/{*rest}", any(preview_resource))
        .route("/api/projects/{project}/icon", get(icon))
        .route("/api/badge", get(badge))
        .with_state(routes)
}

/// The reply of a failed service: no details, and `retryable` only when set.
struct Failed(ServiceError);

impl IntoResponse for Failed {
    fn into_response(self) -> Response {
        let error = self.0;
        let mut body = json!({ "code": error.code, "message": error.message });
        if let Some(retryable) = error.retryable {
            body["retryable"] = retryable.into();
        }
        let status =
            StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        json_response(status, &json!({ "error": body }))
    }
}

impl From<ServiceError> for Failed {
    fn from(error: ServiceError) -> Self {
        Failed(error)
    }
}

impl From<HttpError> for Failed {
    fn from(error: HttpError) -> Self {
        Failed(ServiceError::new(
            error.status.as_u16(),
            error.code,
            error.message,
        ))
    }
}

fn internal(error: impl std::fmt::Display) -> Failed {
    Failed(ServiceError::internal(error.to_string()))
}

fn ok(value: impl serde::Serialize) -> Result<Response, Failed> {
    let value = serde_json::to_value(value).map_err(internal)?;
    Ok(json_response(StatusCode::OK, &value))
}

fn parsed(bytes: &Bytes) -> Result<Value, Failed> {
    nerve_compat::json::parse(&String::from_utf8_lossy(bytes)).map_err(internal)
}

/// The first value of each parameter.
fn first_values(pairs: Vec<(String, String)>) -> Map<String, Value> {
    let mut values = Map::new();
    for (name, value) in pairs {
        values.entry(name).or_insert(Value::String(value));
    }
    values
}

async fn file(
    State(routes): State<Routes>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Response, Failed> {
    let query: FilesystemFileQuery =
        nerve_contracts::decode(&Value::Object(first_values(pairs))).map_err(internal)?;
    let directory = project_directory(routes.projects.as_ref(), &query.project_id)?;
    ok(file_content(directory, query).await?)
}

async fn save(State(routes): State<Routes>, request: Request) -> Result<Response, Failed> {
    let too_large = HttpError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "FILE_TOO_LARGE",
        "Too large.",
    );
    let input = parsed(&body::read(request.into_body(), None, too_large).await?)?;
    let project_id = input["projectId"].as_str().unwrap_or_default();
    // A request without a project id is refused as invalid by the service.
    let directory = if project_id.is_empty() {
        PathBuf::new()
    } else {
        project_directory(routes.projects.as_ref(), project_id)?
    };
    ok(save_file_content(directory, input).await?)
}

async fn media(
    State(routes): State<Routes>,
    Query(pairs): Query<Vec<(String, String)>>,
    headers: HeaderMap,
) -> Result<Response, Failed> {
    let query = first_values(pairs);
    let value = |name: &str| query.get(name).and_then(Value::as_str).unwrap_or_default();
    let (project_id, path) = (value("projectId"), nerve_compat::text::trim(value("path")));
    if project_id.is_empty() || path.is_empty() {
        return Err(Failed(ServiceError::new(
            400,
            "INVALID_MEDIA_REQUEST",
            "projectId and path are required.",
        )));
    }
    let directory = project_directory(routes.projects.as_ref(), project_id)?;
    let header = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    let found = media_response(
        directory,
        path,
        header(header::RANGE),
        header(header::IF_NONE_MATCH),
    )
    .await?;
    let body = match found.body {
        None => Body::empty(),
        Some(part) => {
            let file = part.open().await.map_err(internal)?;
            Body::from_stream(futures::stream::try_unfold(file, |mut file| async move {
                let mut chunk = vec![0; 64 * 1024];
                let read = file.read(&mut chunk).await?;
                chunk.truncate(read);
                Ok::<_, std::io::Error>((read > 0).then(|| (Bytes::from(chunk), file)))
            }))
        }
    };
    reply(found.status, found.headers, body)
}

fn reply(
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
) -> Result<Response, Failed> {
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::from_u16(status).map_err(internal)?;
    for (name, value) in headers {
        response.headers_mut().append(
            HeaderName::from_bytes(name.as_bytes()).map_err(internal)?,
            HeaderValue::from_str(&value).map_err(internal)?,
        );
    }
    Ok(response)
}

async fn attachment(State(routes): State<Routes>, request: Request) -> Result<Response, Failed> {
    let too_large = HttpError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "ATTACHMENT_TOO_LARGE",
        "Attachments must be 20 MiB or smaller.",
    );
    let limit = Some(ATTACHMENT_BODY_LIMIT);
    let input = parsed(&body::read(request.into_body(), limit, too_large).await?)?;
    ok(save_attachment(routes.images, input).await?)
}

fn invalid_upload(message: &str) -> Failed {
    Failed(ServiceError::new(400, "INVALID_UPLOAD", message))
}

async fn upload(State(routes): State<Routes>, request: Request) -> Result<Response, Failed> {
    let expected = || invalid_upload("Expected a multipart/form-data upload.");
    let too_large = HttpError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "UPLOAD_TOO_LARGE",
        "The upload is too large.",
    );
    let (parts, incoming) = request.into_parts();
    let bytes = body::read(incoming, Some(UPLOAD_BODY_LIMIT), too_large).await?;
    let request = Request::from_parts(parts, Body::from(bytes));
    let mut form = Multipart::from_request(request, &())
        .await
        .map_err(|_| expected())?;
    let (mut project_id, mut path, mut overwrite) = (None, None, None);
    let mut files = Vec::new();
    while let Some(field) = form.next_field().await.map_err(|_| expected())? {
        let name = field.name().unwrap_or_default().to_string();
        let file_name = field.file_name().map(str::to_string);
        let data = field.bytes().await.map_err(|_| expected())?;
        match file_name {
            Some(file_name) if name == "files" => files.push(UploadFile {
                name: file_name,
                data: data.to_vec(),
            }),
            Some(_) => {}
            None => {
                let held = match name.as_str() {
                    "projectId" => &mut project_id,
                    "path" => &mut path,
                    "overwrite" => &mut overwrite,
                    _ => continue,
                };
                held.get_or_insert_with(|| String::from_utf8_lossy(&data).into_owned());
            }
        }
    }
    let project_id = project_id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| invalid_upload("Missing projectId."))?;
    let directory = project_directory(routes.projects.as_ref(), &project_id)?;
    let request = Upload {
        project_id,
        path: path.unwrap_or_default(),
        overwrite: overwrite.as_deref() == Some("true"),
        files,
    };
    let entries = upload_files(directory, request).await?;
    ok(json!({ "entries": entries }))
}

/// The origin of the request's own URL.
fn request_origin(conn: ConnInfo, headers: &HeaderMap) -> String {
    let scheme = if conn.tls { "https" } else { "http" };
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .unwrap_or_default();
    let origin = format!("{scheme}://{host}");
    url::Url::parse(&origin)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or(origin)
}

fn plain(status: StatusCode, text: &'static str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "text/plain; charset=UTF-8")],
        text,
    )
        .into_response()
}

async fn preview_create(
    State(routes): State<Routes>,
    Extension(conn): Extension<ConnInfo>,
    request: Request,
) -> Result<Response, Failed> {
    let too_large = || plain(StatusCode::PAYLOAD_TOO_LARGE, "Preview request too large");
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if declared.is_some_and(|length| length > PREVIEW_BODY_LIMIT as u64) {
        return Ok(too_large());
    }
    let origin = request_origin(conn, request.headers());
    let over = HttpError::new(StatusCode::PAYLOAD_TOO_LARGE, "TOO_LARGE", "");
    let limit = Some(PREVIEW_BODY_LIMIT);
    let bytes = match body::read(request.into_body(), limit, over).await {
        Ok(bytes) => bytes,
        Err(error) if error.status == StatusCode::PAYLOAD_TOO_LARGE => return Ok(too_large()),
        Err(error) => return Err(error.into()),
    };
    let input = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes))
        .map_err(|_| ServiceError::new(400, "INVALID_PREVIEW", "Invalid JSON request."))?;
    let previews = routes.previews;
    let created = tokio::task::spawn_blocking(move || previews.create(&input, &origin))
        .await
        .map_err(internal)??;
    ok(created)
}

async fn preview_revoke(
    State(routes): State<Routes>,
    Path(id): Path<String>,
) -> Result<Response, Failed> {
    let request: HtmlPreviewRevokeRequest = nerve_contracts::decode(&json!({ "id": id }))
        .map_err(|_| ServiceError::new(400, "INVALID_PREVIEW", "Invalid preview ID."))?;
    routes.previews.revoke(&request.id);
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `/html-preview/{64 hex}/document` or `/assets/…`.
fn preview_path(path: &str) -> Option<(&str, Option<&str>)> {
    let (id, rest) = path.strip_prefix("/html-preview/")?.split_once('/')?;
    let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    if id.len() != 64 || !id.bytes().all(hex) {
        return None;
    }
    if rest == "document" {
        return Some((id, None));
    }
    let asset = rest.strip_prefix("assets/")?;
    (!asset.is_empty()).then_some((id, Some(asset)))
}

/// Capability URLs need no token. Failures say nothing about why.
async fn preview_resource(
    State(routes): State<Routes>,
    Extension(conn): Extension<ConnInfo>,
    request: Request,
) -> Response {
    let mut response = preview_reply(routes, conn, request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

async fn preview_reply(routes: Routes, conn: ConnInfo, request: Request) -> Response {
    let method = request.method();
    if method != Method::GET && method != Method::HEAD {
        let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
        response
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return response;
    }
    let Some((id, asset)) = preview_path(request.uri().path()) else {
        return plain(StatusCode::NOT_FOUND, "404 Not Found");
    };
    let (id, asset) = (id.to_string(), asset.map(str::to_string));
    let origin = request_origin(conn, request.headers());
    let head = method == Method::HEAD;
    let previews = routes.previews;
    let found = tokio::task::spawn_blocking(move || {
        previews.resource(&id, asset.as_deref(), &origin, head)
    })
    .await;
    let unavailable = || {
        Failed(ServiceError::new(
            404,
            "PREVIEW_NOT_FOUND",
            "Preview resource unavailable.",
        ))
        .into_response()
    };
    match found {
        Ok(Ok(PreviewResource { headers, body })) => {
            reply(200, headers, body.into()).unwrap_or_else(|_| unavailable())
        }
        _ => unavailable(),
    }
}

async fn icon(
    State(routes): State<Routes>,
    Path(project): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Failed> {
    let icon = routes.icons.get(&project).await?;
    let mut shared = vec![("x-content-type-options", "nosniff".to_string())];
    let Some(icon) = icon else {
        shared.push(("cache-control", "private, no-cache".into()));
        return reply(404, shared, Body::empty());
    };
    shared.push(("cache-control", "private, max-age=86400".into()));
    shared.push(("etag", icon.etag.clone()));
    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|tag| tag.as_bytes() == icon.etag.as_bytes());
    if unchanged {
        return reply(304, shared, Body::empty());
    }
    shared.push(("content-type", icon.mime_type.clone()));
    reply(200, shared, icon.bytes.clone().into())
}

/// The badge at `url`, from the web.
async fn badge(
    State(routes): State<Routes>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Response, Failed> {
    let query = first_values(pairs);
    let address = query.get("url").and_then(Value::as_str).unwrap_or_default();
    let badge = routes.badges.get(address).await?;
    let headers = vec![
        ("content-type", badge.mime_type.to_string()),
        ("cache-control", "private, max-age=300".into()),
        ("x-content-type-options", "nosniff".into()),
        // An SVG that a browser opens as a page runs nothing.
        (
            "content-security-policy",
            "default-src 'none'; sandbox".into(),
        ),
        ("content-disposition", "attachment".into()),
    ];
    reply(200, headers, badge.bytes.clone().into())
}

#[cfg(test)]
#[path = "tests/routes.rs"]
mod tests;
