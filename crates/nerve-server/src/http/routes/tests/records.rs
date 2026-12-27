use axum::body::to_bytes;
use axum::response::IntoResponse;

use super::*;

async fn reply(error: nerve_core::Error) -> (u16, Value) {
    let response = read_failure(error).into_response();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn a_missing_asset_is_a_typed_404_without_a_path() {
    let (status, body) = reply(nerve_core::Error::not_found("Asset not found.")).await;
    assert_eq!(status, 404);
    assert_eq!(
        body,
        json!({ "error": { "code": "ASSET_NOT_FOUND", "message": "Asset not found." } })
    );
}

#[tokio::test]
async fn an_ownership_failure_is_not_a_missing_asset() {
    let error = nerve_core::Error::invalid("Asset path does not match its owner");
    let (status, body) = reply(error).await;
    assert_eq!(status, 500);
    assert_eq!(
        body,
        json!({ "error": {
            "code": "INTERNAL_ERROR",
            "message": "Asset path does not match its owner",
        } })
    );
}
