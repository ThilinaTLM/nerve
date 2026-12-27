use axum::http::HeaderValue;

use super::*;
use crate::http::client::{self, ClientResolution, ConnInfo};

struct OneDevice;

impl Devices for OneDevice {
    fn authenticate<'a>(
        &'a self,
        credential: &'a str,
        _: &'a ClientInfo,
        _: Option<&'a str>,
        _: bool,
    ) -> BoxFuture<'a, DeviceAuth> {
        Box::pin(async move {
            match credential {
                "nd_good" => DeviceAuth::Accepted {
                    id: "dev_1".to_owned(),
                    rotated: None,
                },
                "nd_old" => DeviceAuth::Expired,
                _ => DeviceAuth::Unknown,
            }
        })
    }

    fn redeem_ticket<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<Principal>> {
        Box::pin(async { None })
    }

    fn refused(&self, _: &ClientInfo, _: Option<&str>) {}
}

fn gate() -> AccessGate {
    AccessGate::new(|| Some("nt_local".to_owned()), Arc::new(OneDevice))
}

async fn call(
    gate: &AccessGate,
    method: Method,
    peer: &str,
    pairs: &[(&'static str, &str)],
    websocket: bool,
) -> Result<Admitted, (u16, String)> {
    let mut headers = HeaderMap::new();
    headers.insert("host", HeaderValue::from_static("localhost:1"));
    for (name, value) in pairs {
        headers.insert(*name, value.parse().unwrap());
    }
    let conn = ConnInfo {
        peer: Some(peer.parse().unwrap()),
        ..ConnInfo::default()
    };
    let client = client::resolve(&headers, conn, &ClientResolution::default());
    let request = GateRequest {
        method: &method,
        headers: &headers,
        client: &client,
        websocket,
        ticket: None,
    };
    gate.authenticate(request, false)
        .await
        .map_err(|error| (error.status.as_u16(), error.message))
}

#[tokio::test]
async fn the_local_token_works_only_from_this_machine() {
    let gate = gate();
    let bearer = [("authorization", "Bearer nt_local")];
    let admitted = call(&gate, Method::GET, "127.0.0.1", &bearer, false)
        .await
        .unwrap();
    assert_eq!(admitted.principal, Some(Principal::Local));
    let remote = call(&gate, Method::GET, "10.0.0.1", &bearer, false).await;
    assert_eq!(remote.unwrap_err().0, 401);
}

#[tokio::test]
async fn refuses_other_pages_before_reading_credentials() {
    let gate = gate();
    for headers in [
        &[
            ("sec-fetch-site", "cross-site"),
            ("authorization", "Bearer nt_local"),
        ][..],
        &[("origin", "null"), ("authorization", "Bearer nt_local")][..],
        // A web client on another origin may not use the local token.
        &[
            ("origin", "http://other.example"),
            ("authorization", "Bearer nt_local"),
        ][..],
    ] {
        let refused = call(&gate, Method::GET, "127.0.0.1", headers, false).await;
        assert_eq!(refused.unwrap_err().0, 403, "{headers:?}");
    }
}

#[tokio::test]
async fn a_device_credential_needs_a_safe_transport_and_same_origin_cookies() {
    let gate = gate();
    let cookie = [("cookie", "nerve_session=nd_good")];
    assert!(
        call(&gate, Method::GET, "127.0.0.1", &cookie, false)
            .await
            .is_ok()
    );
    let post = call(&gate, Method::POST, "127.0.0.1", &cookie, false).await;
    assert_eq!(
        post.unwrap_err().1,
        "Cookie-authenticated requests must be same-origin."
    );
    let socket = call(&gate, Method::GET, "127.0.0.1", &cookie, true).await;
    assert_eq!(socket.unwrap_err().0, 403);
    let plaintext = call(&gate, Method::GET, "10.0.0.1", &cookie, false).await;
    assert_eq!(plaintext.unwrap_err().0, 403);
}

#[tokio::test]
async fn throttles_wrong_credentials_but_not_expired_ones_or_the_local_token() {
    let gate = gate();
    let old = [("authorization", "Bearer nd_old")];
    for _ in 0..30 {
        let expired = call(&gate, Method::GET, "127.0.0.1", &old, false).await;
        assert_eq!(expired.unwrap_err().0, 401);
    }
    let wrong = [("authorization", "Bearer nd_wrong")];
    for _ in 0..20 {
        let _ = call(&gate, Method::GET, "127.0.0.1", &wrong, false).await;
    }
    let blocked = call(&gate, Method::GET, "127.0.0.1", &wrong, false).await;
    assert_eq!(blocked.unwrap_err().0, 429);
    let local = [("authorization", "Bearer nt_local")];
    assert!(
        call(&gate, Method::GET, "127.0.0.1", &local, false)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn refuses_opaque_and_cross_site_traffic_before_cookie_or_bearer() {
    let gate = gate();
    for credential in [
        ("authorization", "Bearer nt_local"),
        ("cookie", "nerve_token=nt_local"),
    ] {
        let mut refused: Vec<Vec<(&'static str, &str)>> = vec![
            vec![("origin", "null")],
            vec![("origin", "null"), ("sec-fetch-site", "same-origin")],
        ];
        for dest in ["script", "image", "document", "empty"] {
            refused.push(vec![
                ("sec-fetch-site", "cross-site"),
                ("sec-fetch-dest", dest),
            ]);
        }
        // Another page is judged by its own credential, and has none.
        refused.push(vec![("origin", "https://untrusted.test")]);
        for mut headers in refused {
            headers.push(credential);
            let outcome = call(&gate, Method::GET, "127.0.0.1", &headers, false).await;
            assert!(outcome.is_err(), "{headers:?}");
        }
        for mut headers in [
            vec![],
            vec![
                ("sec-fetch-site", "same-origin"),
                ("origin", "http://localhost:1"),
            ],
            vec![("sec-fetch-site", "none"), ("sec-fetch-dest", "document")],
        ] {
            headers.push(credential);
            let outcome = call(&gate, Method::GET, "127.0.0.1", &headers, false).await;
            assert!(outcome.is_ok(), "{headers:?}");
        }
    }
    let anonymous = call(&gate, Method::GET, "127.0.0.1", &[], false).await;
    assert_eq!(anonymous.unwrap_err().0, 401);
}

#[test]
fn compares_tokens_by_value() {
    assert!(tokens_equal("nt_a", "nt_a"));
    assert!(!tokens_equal("nt_a", "nt_b"));
    assert!(!tokens_equal("nt_a", "nt_aa"));
}
