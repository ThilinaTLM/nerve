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
