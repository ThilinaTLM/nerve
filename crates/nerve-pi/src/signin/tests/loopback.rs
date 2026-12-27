use super::*;

async fn get(listener: &LoopbackListener, query: &str) -> u16 {
    let url = format!("{}?{query}", listener.redirect_uri);
    let client = nerve_net::client::builder()
        .unwrap()
        .no_proxy()
        .build()
        .unwrap();
    client.get(url).send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn waits_for_its_own_state_and_returns_the_code() {
    let listener = listen(None, &CancellationToken::new()).await.unwrap();
    assert!(listener.redirect_uri.ends_with("/callback"));
    assert_eq!(get(&listener, "state=other&code=x").await, 400);
    let state = listener.state.clone();
    assert_eq!(get(&listener, &format!("state={state}")).await, 400);
    assert_eq!(
        get(&listener, &format!("state={state}&code=a+b")).await,
        200
    );
    assert_eq!(listener.code().await, Ok("a b".to_owned()));
}

#[tokio::test]
async fn reports_a_refusal_and_closing() {
    let listener = listen(Some("/oauth/done"), &CancellationToken::new())
        .await
        .unwrap();
    let query = format!("state={}&error=denied&error_description=no", listener.state);
    assert_eq!(get(&listener, &query).await, 200);
    assert_eq!(
        listener.code().await.unwrap_err().0,
        "The service refused the sign-in: denied (no)"
    );
    let cancel = CancellationToken::new();
    let listener = listen(None, &cancel).await.unwrap();
    cancel.cancel();
    assert_eq!(listener.code().await.unwrap_err().0, CLOSED);
}

#[tokio::test]
async fn refuses_a_path_a_browser_would_change() {
    for path in ["callback", "/a/../b", "/a//b", "/a b", "/a?x"] {
        let result = listen(Some(path), &CancellationToken::new()).await;
        assert!(result.is_err(), "{path}");
    }
    assert!(valid_path("/") && valid_path("/a.b/c~-_/"));
}

/// The other cases of `loopback-listener.test.ts`.
#[tokio::test]
async fn each_listener_has_its_own_state_and_serves_only_its_path() {
    let custom = listen(Some("/oauth/callback"), &CancellationToken::new())
        .await
        .unwrap();
    let plain = listen(None, &CancellationToken::new()).await.unwrap();
    assert!(custom.redirect_uri.starts_with("http://127.0.0.1:"));
    assert!(custom.redirect_uri.ends_with("/oauth/callback"));
    assert_ne!(custom.state, plain.state);
    assert!(custom.state.len() >= 22);
    let elsewhere = custom.redirect_uri.replace("/oauth/callback", "/callback");
    let client = nerve_net::client::builder()
        .unwrap()
        .no_proxy()
        .build()
        .unwrap();
    let url = format!("{elsewhere}?state={}&code=c", custom.state);
    assert_eq!(client.get(url).send().await.unwrap().status(), 404);
    let query = format!("state={}&code=c", custom.state);
    assert_eq!(get(&custom, &query).await, 200);
    assert_eq!(custom.code().await, Ok("c".to_owned()));
    for path in ["/./cb", "/cb#f", "//cb", "/%41"] {
        let result = listen(Some(path), &CancellationToken::new()).await;
        assert!(result.is_err(), "{path}");
    }
}
