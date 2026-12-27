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

fn authorization(redirect: &str) -> String {
    let mut url = url::Url::parse("https://issuer.example/authorize").unwrap();
    url.query_pairs_mut()
        .append_pair("redirect_uri", redirect)
        .append_pair("state", "expected-state");
    url.into()
}

/// The other cases of `oauth-loopback-relay.test.ts`.
#[test]
fn an_ipv6_loopback_counts_and_a_user_or_missing_port_does_not() {
    let target = derive_target(&authorization("http://[::1]:53692/callback")).unwrap();
    assert_eq!(target.redirect_uri, "http://[::1]:53692/callback");
    for redirect in [
        "https://localhost:1455/callback",
        "http://example.com:1455/callback",
        "http://127.0.0.1/callback",
        "http://user@127.0.0.1:1455/callback",
    ] {
        assert_eq!(derive_target(&authorization(redirect)), None, "{redirect}");
    }
}

#[test]
fn the_port_path_fixed_parameters_and_single_values_must_match() {
    let fixed = "http://localhost:1455/auth/callback?fixed=yes";
    let target = derive_target(&authorization(fixed)).unwrap();
    let pasted = format!(" {fixed}&code=abc&state=expected-state ");
    let url = validate_redirect(&target, &pasted).unwrap();
    assert!(
        url.query_pairs()
            .any(|(name, value)| name == "code" && value == "abc")
    );
    for redirect in [
        "http://localhost:1456/auth/callback?fixed=yes&code=abc&state=expected-state",
        "http://localhost:1455/other?fixed=yes&code=abc&state=expected-state",
        "http://localhost:1455/auth/callback?fixed=no&code=abc&state=expected-state",
        "http://localhost:1455/auth/callback?fixed=yes&code=abc&state=expected-state&state=expected-state",
        "http://localhost:1455/auth/callback?fixed=yes&code=a&code=b&state=expected-state",
    ] {
        assert!(validate_redirect(&target, redirect).is_err(), "{redirect}");
    }
}

#[tokio::test]
async fn the_relay_does_not_follow_a_redirect_and_checks_the_target_again() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut chunk = [0; 2048];
        let read = socket.read(&mut chunk).await.unwrap();
        let response = "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:9/unexpected\r\n\
            content-length: 0\r\nconnection: close\r\n\r\n";
        socket.write_all(response.as_bytes()).await.unwrap();
        let request = String::from_utf8_lossy(&chunk[..read]).into_owned();
        request.lines().next().unwrap_or_default().to_owned()
    });
    let redirect = format!("http://localhost:{port}/callback");
    let target = derive_target(&authorization(&redirect)).unwrap();
    let pasted = format!("{redirect}?code=code-1&state=expected-state");
    let status = relay(&target, &pasted, CancellationToken::new()).await;
    assert_eq!(status.unwrap(), 302);
    assert_eq!(
        served.await.unwrap(),
        "GET /callback?code=code-1&state=expected-state HTTP/1.1"
    );

    let forged = RelayTarget {
        redirect_uri: "http://example.com:80/callback".into(),
        state: "state".into(),
    };
    let pasted = "http://example.com:80/callback?state=state";
    let refused = relay(&forged, pasted, CancellationToken::new()).await;
    assert!(refused.is_err());
}
