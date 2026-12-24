//! Request bodies. No route has an implicit limit; each states its own.

use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::StatusCode;
use http_body_util::{BodyExt, LengthLimitError, Limited};

use super::error::HttpError;

/// Node's bound on receiving a whole request.
const RECEIVE_TIMEOUT: Duration = Duration::from_secs(300);

/// The whole body. `too_large` is the route's reply above `limit`.
pub async fn read(
    body: Body,
    limit: Option<usize>,
    too_large: HttpError,
) -> Result<Bytes, HttpError> {
    let limited = Limited::new(body, limit.unwrap_or(usize::MAX));
    let failed = |message: String| {
        HttpError::new(StatusCode::BAD_REQUEST, "INVALID_REQUEST", message)
    };
    match tokio::time::timeout(RECEIVE_TIMEOUT, limited.collect()).await {
        Ok(Ok(collected)) => Ok(collected.to_bytes()),
        Ok(Err(error)) if error.is::<LengthLimitError>() => Err(too_large),
        Ok(Err(error)) => Err(failed(error.to_string())),
        Err(_) => Err(HttpError::new(
            StatusCode::REQUEST_TIMEOUT,
            "REQUEST_TIMEOUT",
            "The request took too long to arrive.",
        )),
    }
}
