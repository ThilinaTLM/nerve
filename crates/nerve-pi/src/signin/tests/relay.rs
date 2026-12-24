use super::*;
use crate::signin::loopback::listen;

fn target() -> RelayTarget {
    derive_target(
        "https://auth.test/a?state=s&redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fcb%3Fk%3D1",
    )
    .unwrap()
}

#[test]
fn derives_only_loopback_callbacks_with_one_state() {
    assert_eq!(target().redirect_uri, "http://localhost:1455/cb?k=1");
    for url in [
        "https://auth.test/a?redirect_uri=http%3A%2F%2Flocalhost%3A1%2F",
        "https://auth.test/a?state=s&state=t&redirect_uri=http%3A%2F%2Flocalhost%3A1%2F",
        "https://auth.test/a?state=s&redirect_uri=https%3A%2F%2Flocalhost%3A1%2F",
        "https://auth.test/a?state=s&redirect_uri=http%3A%2F%2Fevil.test%3A1%2F",
        "https://auth.test/a?state=s&redirect_uri=http%3A%2F%2Flocalhost%2F",
    ] {
        assert_eq!(derive_target(url), None, "{url}");
    }
}

#[test]
fn refuses_a_redirect_that_differs_from_the_target() {
    let error = |url: &str| validate_redirect(&target(), url).unwrap_err().to_string();
    assert!(validate_redirect(&target(), " http://localhost:1455/cb?k=1&state=s&code=c ").is_ok());
    assert!(error("x").contains("target is not"));
    assert!(error("http://evil.test:1455/cb").contains("must be a loopback"));
    assert!(error("http://127.0.0.1:1455/cb?k=1&state=s&code=c").contains("does not match the"));
    assert!(error("http://localhost:1455/cb?state=s&code=c").contains("parameter k."));
    assert!(error("http://localhost:1455/cb?k=1&state=t&code=c").contains("state does not"));
    assert!(error("http://localhost:1455/cb?k=1&state=s&code=c&error=e").contains("exactly one"));
    assert!(error("http://localhost:1455/cb?k=1&state=s").contains("exactly one"));
}

#[tokio::test]
async fn relays_one_request_to_the_local_listener() {
    let listener = listen(None, &CancellationToken::new()).await.unwrap();
    let redirect = listener.redirect_uri.replace("127.0.0.1", "localhost");
    let target = RelayTarget {
        redirect_uri: redirect.clone(),
        state: listener.state.clone(),
    };
    let pasted = format!("{redirect}?state={}&code=c", listener.state);
    let status = relay(&target, &pasted, CancellationToken::new()).await;
    assert_eq!(status.unwrap(), 200);
    assert_eq!(listener.code().await, Ok("c".to_owned()));
}
