use futures::future::FutureExt;
use nerve_git::cli::GitError;
use serde_json::json;

use super::*;
use crate::github::test_server::{Server, answer};

fn code(failure: &ApiFailure) -> (u16, String) {
    match &failure.error {
        Error::Git(GitError::Workflow(error)) => (error.status, error.code.clone()),
        other => panic!("not a refusal: {other}"),
    }
}

async fn fails(api: &GithubApi, ctx: &GitCtx) -> ApiFailure {
    api.get(ctx, "/x").await.expect_err("refused")
}

#[tokio::test]
async fn the_token_is_cached_and_read_again_once_after_401() {
    let server = Server::start(vec![
        answer(200, r#"{"a":1}"#),
        answer(401, ""),
        answer(200, "{}"),
        answer(401, ""),
        answer(401, ""),
    ])
    .await;
    let (api, ctx) = (server.api(), GitCtx::default());
    assert_eq!(api.get(&ctx, "/x").await.expect("read"), json!({ "a": 1 }));
    api.get(&ctx, "/x").await.expect("read with a new token");
    assert_eq!(
        code(&fails(&api, &ctx).await),
        (401, "GH_AUTH_REQUIRED".into())
    );
    let requests = server.requests();
    let used: Vec<bool> = ["token-1", "token-1", "token-2", "token-2", "token-3"]
        .iter()
        .zip(&requests)
        .map(|(token, request)| request.contains(&format!("Bearer {token}\r\n")))
        .collect();
    assert_eq!(used, [true; 5]);
    assert!(requests[0].contains("x-github-api-version: 2022-11-28"));
}

#[tokio::test]
async fn conditional_requests_send_etags_and_read_304_without_a_body() {
    let mut changed = answer(200, "[]");
    changed.headers = vec![("etag", "\"v2\"")];
    let server = Server::start(vec![answer(304, ""), changed]).await;
    let (api, ctx) = (server.api(), GitCtx::default());
    let probe = api.probe(&ctx, "/p", Some("\"v1\"")).await.expect("probe");
    assert!(matches!(probe, Probe::NotModified { .. }));
    assert!(server.requests()[0].contains("if-none-match: \"v1\""));
    let probe = api.probe(&ctx, "/p", None).await.expect("probe");
    assert!(matches!(probe, Probe::Changed { etag: Some(etag), .. } if etag == "\"v2\""));
}

#[tokio::test]
async fn refusals_have_their_codes_and_rate_limits_their_headers() {
    let mut retry = answer(403, "");
    retry.headers = vec![("retry-after", "7")];
    let mut exhausted = answer(403, "");
    exhausted.headers = vec![("x-ratelimit-remaining", "0")];
    let server = Server::start(vec![
        retry,
        exhausted,
        answer(403, "You have exceeded a secondary rate limit"),
        answer(403, "no"),
        answer(404, ""),
        answer(422, ""),
        answer(502, ""),
        answer(418, ""),
        answer(200, "not json"),
    ])
    .await;
    let (api, ctx) = (server.api(), GitCtx::default());
    let limited = fails(&api, &ctx).await;
    assert_eq!(code(&limited), (429, "GH_RATE_LIMITED".into()));
    assert_eq!(limited.rate_limit.expect("headers")["retry-after"], "7");
    for _ in 0..2 {
        assert!(fails(&api, &ctx).await.rate_limit.is_some());
    }
    for expected in [
        (403, "GH_FORBIDDEN"),
        (404, "GH_NOT_FOUND"),
        (409, "GH_CONFLICT"),
        (503, "GH_API_UNAVAILABLE"),
        (400, "GH_API_FAILED"),
        (503, "GH_API_UNAVAILABLE"),
    ] {
        let (status, name) = code(&fails(&api, &ctx).await);
        assert_eq!((status, name.as_str()), expected);
    }
}

#[tokio::test]
async fn graphql_errors_are_named_and_a_closed_client_refuses() {
    let server = Server::start(vec![
        answer(200, r#"{"data":{"a":1}}"#),
        answer(
            200,
            r#"{"errors":[{"message":"Could not resolve to a PullRequest"}]}"#,
        ),
        answer(
            200,
            r#"{"data":{},"errors":[{"message":" bad "},{"message":"worse"}]}"#,
        ),
    ])
    .await;
    let (api, ctx) = (server.api(), GitCtx::default());
    let data = api.graphql(&ctx, "query", json!({})).await.expect("data");
    assert_eq!(data, json!({ "a": 1 }));
    let missing = api
        .graphql(&ctx, "q", json!({}))
        .await
        .expect_err("missing");
    assert_eq!(code(&missing), (404, "GH_NOT_FOUND".into()));
    let bad = api.graphql(&ctx, "q", json!({})).await.expect_err("errors");
    assert_eq!(code(&bad), (502, "GH_GRAPHQL_FAILED".into()));
    assert_eq!(bad.error.to_string(), "bad; worse");
    api.close().await;
    assert!(fails(&api, &ctx).await.error.is_cancelled());
}

#[tokio::test]
async fn a_missing_cli_and_a_signed_out_one_differ() {
    for (message, expected) in [
        (
            "spawn gh: No such file or directory (os error 2)",
            "GH_CLI_UNAVAILABLE",
        ),
        ("To get started run gh auth login", "GH_AUTH_REQUIRED"),
        ("", "GH_AUTH_REQUIRED"),
    ] {
        let provider: TokenProvider = Arc::new(move |_, _| {
            let result = if message.is_empty() {
                Ok("  ".to_string())
            } else {
                Err(message.to_string())
            };
            async move { result }.boxed()
        });
        let api = GithubApi::new(GitLanes::default(), provider, None);
        let failure = api.authenticate(&CancellationToken::new()).await;
        assert_eq!(code(&failure.expect_err("no token")).1, expected);
    }
}
