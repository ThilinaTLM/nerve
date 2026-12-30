use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::{Method, Request};
use axum::middleware::from_fn_with_state;
use axum::routing::get as get_route;
use sha2::{Digest, Sha256};

use super::*;
use crate::access::clock::Clock;
use crate::access::gate::Via;
use crate::access::service::{ShareOrigin, ShareOrigins};
use crate::http::app::Front;
use crate::http::auth::{self, ApiGate};
use crate::http::client::{ClientResolution, ConnInfo, PeerMatcher};
use crate::http::host::{HostAllowlist, HostSources};
use nerve_contracts::{PairingLinkKind, PairingPurpose};

const TOKEN: &str = "nt_test-local-token";
const LAN_HOST: &str = "192.168.1.5:3748";

struct TunnelHostName;

impl HostSources for TunnelHostName {
    fn tunnel_host(&self) -> Option<String> {
        Some("pc.tail1234.ts.net".to_owned())
    }
}

struct Fixture {
    home: tempfile::TempDir,
    access: Arc<AccessService>,
    front: Arc<Front>,
}

fn system_clock() -> Clock {
    Arc::new(|| {
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        since.unwrap().as_millis() as i64
    })
}

async fn fixture_at(home: tempfile::TempDir, public_url: Option<&str>) -> Fixture {
    let public_url: Option<url::Url> = public_url.map(|url| url.parse().unwrap());
    std::fs::create_dir_all(home.path().join("secrets")).unwrap();
    let access = AccessService::open(
        home.path(),
        TOKEN.to_owned(),
        public_url.clone(),
        system_clock(),
    )
    .await
    .unwrap();
    let router = router(access.clone())
        .route("/api/ping", get_route(|| async { "{\"ok\":true}" }))
        .layer(from_fn_with_state(
            ApiGate::Gate(access.gate()),
            auth::require,
        ));
    let allowlist = HostAllowlist::new(
        "0.0.0.0",
        "192.168.1.5,nerve.example.com,pc.tail1234.ts.net,evil.example",
        Arc::new(TunnelHostName),
    );
    let resolution = move || ClientResolution {
        public_url: public_url.clone(),
        trusted_peers: PeerMatcher::new(&["172.17.0.0/16"]).unwrap(),
        tunnel_origin: Some("https://pc.tail1234.ts.net".parse().unwrap()),
    };
    let front = Front::new(allowlist, resolution, router);
    Fixture {
        home,
        access,
        front,
    }
}

async fn fixture() -> Fixture {
    fixture_at(tempfile::tempdir().unwrap(), None).await
}

struct Call<'a> {
    method: Method,
    path: &'a str,
    conn: ConnInfo,
    host: &'a str,
    headers: Vec<(&'static str, String)>,
    body: String,
}

struct Reply {
    status: u16,
    headers: axum::http::HeaderMap,
    body: Value,
}

impl Reply {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }

    fn text(&self, field: &str) -> String {
        self.body[field].as_str().unwrap_or_default().to_owned()
    }
}

fn conn(peer: &str, tls: bool) -> ConnInfo {
    ConnInfo {
        peer: Some(peer.parse().unwrap()),
        tls,
        via_tunnel: false,
        iroh_key: None,
    }
}

/// From this machine, over plain HTTP.
fn here(method: Method, path: &str) -> Call<'_> {
    Call {
        method,
        path,
        conn: conn("127.0.0.1", false),
        host: "127.0.0.1:43967",
        headers: Vec::new(),
        body: String::new(),
    }
}

/// From a LAN client, through a TLS listener.
fn lan(method: Method, path: &str) -> Call<'_> {
    Call {
        conn: conn("192.168.1.20", true),
        host: LAN_HOST,
        ..here(method, path)
    }
}

impl<'a> Call<'a> {
    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn local(self) -> Self {
        self.with("authorization", format!("Bearer {TOKEN}"))
    }

    fn bearer(self, credential: &str) -> Self {
        self.with("authorization", format!("Bearer {credential}"))
    }

    fn json(mut self, body: Value) -> Self {
        self.body = body.to_string();
        self.with("content-type", "application/json")
    }

    async fn send(self, fixture: &Fixture) -> Reply {
        let mut request = Request::builder()
            .method(self.method)
            .uri(self.path)
            .header("host", self.host);
        for (name, value) in self.headers {
            request = request.header(name, value);
        }
        let request = request.body(Body::from(self.body)).unwrap();
        let response = fixture.front.handle(request, self.conn).await.unwrap();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }
}

async fn pair_code(fixture: &Fixture, purpose: &str) -> String {
    let reply = here(Method::POST, "/api/access/pairing-codes")
        .local()
        .json(json!({ "purpose": purpose }))
        .send(fixture)
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.text("code")
}

fn redeem(code: &str, name: &str, kind: &str) -> Value {
    json!({ "code": code, "deviceName": name, "kind": kind })
}

fn bearer_redeem(code: &str, name: &str) -> Value {
    json!({ "code": code, "deviceName": name, "kind": "browser", "delivery": "bearer" })
}

/// Pairs over TLS and returns `(credential, device id)`.
async fn pair_bearer(fixture: &Fixture, name: &str) -> (String, String) {
    let code = pair_code(fixture, "mobile").await;
    let reply = lan(Method::POST, "/api/access/pair")
        .json(bearer_redeem(&code, name))
        .send(fixture)
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let id = reply.body["device"]["id"].as_str().unwrap().to_owned();
    (reply.text("credential"), id)
}

fn cookie_of(reply: &Reply) -> String {
    let cookie = reply.header("set-cookie");
    cookie.split(';').next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn pairs_a_phone_with_a_cookie_lists_it_and_revokes_it() {
    let fixture = fixture().await;
    let code = pair_code(&fixture, "mobile").await;
    let paired = lan(Method::POST, "/api/access/pair")
        .json(redeem(&code, "Pixel 8", "mobile"))
        .send(&fixture)
        .await;
    assert_eq!(paired.status, 200);
    assert_eq!(paired.body.get("credential"), None, "browsers never see it");
    let set = paired.header("set-cookie");
    assert!(set.starts_with("__Host-nerve_session=nd_dev_"), "{set}");
    assert!(set.contains("; Secure") && set.contains("SameSite=Strict"));
    let cookie = cookie_of(&paired);
    let id = paired.body["device"]["id"].as_str().unwrap().to_owned();

    let ping = lan(Method::GET, "/api/ping").with("cookie", &cookie);
    assert_eq!(ping.send(&fixture).await.status, 200);

    let again = lan(Method::POST, "/api/access/pair")
        .json(redeem(&code, "Other", "mobile"))
        .send(&fixture)
        .await;
    assert_eq!((again.status, again.code()), (400, "PAIRING_CODE_INVALID"));

    let listed = lan(Method::GET, "/api/access/devices")
        .with("cookie", &cookie)
        .send(&fixture)
        .await;
    let devices = listed.body["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0]["name"], "Pixel 8");
    assert_eq!(devices[0]["current"], true);

    let socket = fixture.access.sockets.track(&Principal::Device {
        id: id.clone(),
        via: Via::Bearer,
    });
    let path = format!("/api/access/devices/{id}");
    let revoked = here(Method::DELETE, &path).local().send(&fixture).await;
    assert_eq!(revoked.status, 200);
    assert!(socket.revoked.is_cancelled());
    let after = lan(Method::GET, "/api/ping").with("cookie", &cookie);
    assert_eq!(after.send(&fixture).await.status, 401);

    let events = serde_json::to_value(fixture.access.audit.recent(50).await).unwrap();
    let text = events.to_string();
    assert!(text.contains("\"pair\"") && text.contains("\"revoked\""));
    assert!(!text.contains("nd_dev_"));
}

#[tokio::test]
async fn gives_bearer_clients_the_credential_and_refuses_plaintext_lan_use() {
    let fixture = fixture().await;
    let code = pair_code(&fixture, "desktop").await;
    let plaintext = |method, path| Call {
        conn: conn("192.168.1.20", false),
        host: "192.168.1.5:3747",
        ..here(method, path)
    };
    let body = json!({
        "code": code, "deviceName": "Remote desktop", "kind": "desktop", "delivery": "bearer",
    });
    let plain = plaintext(Method::POST, "/api/access/pair")
        .json(body.clone())
        .send(&fixture)
        .await;
    assert_eq!((plain.status, plain.code()), (403, "TLS_REQUIRED"));

    let paired = lan(Method::POST, "/api/access/pair")
        .json(body)
        .send(&fixture)
        .await;
    let credential = paired.text("credential");
    assert!(credential.starts_with("nd_dev_"), "{credential}");
    assert_eq!(paired.header("set-cookie"), "");
    let ping = lan(Method::GET, "/api/ping").bearer(&credential);
    assert_eq!(ping.send(&fixture).await.status, 200);
    let plain = plaintext(Method::GET, "/api/ping")
        .bearer(&credential)
        .send(&fixture)
        .await;
    assert_eq!((plain.status, plain.code()), (403, "TLS_REQUIRED"));
}

#[tokio::test]
async fn throttles_wrong_codes_with_retry_after() {
    let fixture = fixture().await;
    let mut last = None;
    for attempt in 0..11 {
        let reply = lan(Method::POST, "/api/access/pair")
            .json(redeem(&format!("WRONG{attempt}XX"), "x", "browser"))
            .send(&fixture)
            .await;
        last = Some(reply);
    }
    let last = last.unwrap();
    assert_eq!((last.status, last.code()), (429, "RATE_LIMITED"));
    assert!(last.header("retry-after").parse::<u64>().unwrap() > 0);
}

#[tokio::test]
async fn the_local_token_keeps_working_while_a_stale_browser_is_throttled() {
    let fixture = fixture().await;
    let mut last = 0;
    for _ in 0..25 {
        let stale = here(Method::GET, "/api/ping").with("cookie", "nerve_session=nd_dev_0.stale");
        last = stale.send(&fixture).await.status;
    }
    assert_eq!(last, 429);
    let owner = here(Method::GET, "/api/ping").local();
    assert_eq!(owner.send(&fixture).await.status, 200);
    let guess = here(Method::GET, "/api/ping").bearer("nt_wrong");
    assert_eq!(guess.send(&fixture).await.status, 429);
}

#[tokio::test]
async fn the_local_token_is_loopback_only_and_only_its_owner_rotates_it() {
    let fixture = fixture().await;
    const ROTATE: &str = "/api/access/local-token/rotate";
    let remote = lan(Method::GET, "/api/ping").local();
    assert_eq!(remote.send(&fixture).await.status, 401);
    let remote = lan(Method::POST, ROTATE).local();
    assert_eq!(remote.send(&fixture).await.status, 401);
    let cookie = lan(Method::GET, "/api/ping").with("cookie", format!("nerve_token={TOKEN}"));
    assert_eq!(cookie.send(&fixture).await.status, 401);
    let proxied = here(Method::POST, ROTATE)
        .local()
        .with("x-forwarded-for", "1.2.3.4");
    assert_eq!(proxied.send(&fixture).await.status, 401);

    let rotated = here(Method::POST, ROTATE).local().send(&fixture).await;
    assert_eq!(rotated.status, 200);
    let token = std::fs::read_to_string(fixture.home.path().join("secrets/daemon-token")).unwrap();
    let token = token.trim();
    assert_ne!(token, TOKEN);
    let old = here(Method::GET, "/api/ping").local();
    assert_eq!(old.send(&fixture).await.status, 401);
    let new = here(Method::GET, "/api/ping").bearer(token);
    assert_eq!(new.send(&fixture).await.status, 200);
}

#[tokio::test]
async fn revokes_all_devices_except_the_caller() {
    let fixture = fixture().await;
    let (a, _) = pair_bearer(&fixture, "a").await;
    let (b, _) = pair_bearer(&fixture, "b").await;
    pair_bearer(&fixture, "c").await;
    let result = lan(Method::POST, "/api/access/devices/revoke-all")
        .bearer(&a)
        .json(json!({}))
        .send(&fixture)
        .await;
    assert_eq!(result.body, json!({ "revoked": 2 }));
    let kept = lan(Method::GET, "/api/ping").bearer(&a);
    assert_eq!(kept.send(&fixture).await.status, 200);
    let gone = lan(Method::GET, "/api/ping").bearer(&b);
    assert_eq!(gone.send(&fixture).await.status, 401);
}

#[tokio::test]
async fn cookie_writes_need_the_origin_proof() {
    let fixture = fixture().await;
    let code = pair_code(&fixture, "mobile").await;
    let paired = lan(Method::POST, "/api/access/pair")
        .json(redeem(&code, "b", "browser"))
        .send(&fixture)
        .await;
    let cookie = cookie_of(&paired);
    let mint = || {
        lan(Method::POST, "/api/access/pairing-codes")
            .with("cookie", &cookie)
            .json(json!({ "purpose": "mobile" }))
    };
    assert_eq!(mint().send(&fixture).await.status, 403);
    let same = mint().with("origin", format!("https://{LAN_HOST}"));
    assert_eq!(same.send(&fixture).await.status, 200);
}

#[tokio::test]
async fn a_web_client_on_another_origin_uses_its_own_credential_only() {
    let fixture = fixture().await;
    const PAGE: &str = "https://pc.tail1234.ts.net:8443";
    let from_page = |call: Call<'static>| {
        call.with("origin", PAGE)
            .with("sec-fetch-site", "cross-site")
    };
    let code = pair_code(&fixture, "browser").await;
    let paired = from_page(here(Method::POST, "/api/access/pair"))
        .json(bearer_redeem(&code, "b"))
        .send(&fixture)
        .await;
    assert_eq!(paired.header("access-control-allow-origin"), PAGE);
    assert_eq!(paired.header("access-control-allow-credentials"), "");
    let credential = paired.text("credential");
    let ping = || from_page(here(Method::GET, "/api/ping"));
    assert_eq!(ping().bearer(&credential).send(&fixture).await.status, 200);
    let session = ping().with("cookie", format!("nerve_session={credential}"));
    assert_eq!(session.send(&fixture).await.status, 401);
    let token = ping().with("cookie", format!("nerve_token={TOKEN}"));
    assert_eq!(token.send(&fixture).await.status, 401);
    assert_eq!(ping().local().send(&fixture).await.status, 403);
    let opaque = here(Method::GET, "/api/ping")
        .with("origin", "null")
        .bearer(&credential);
    assert_eq!(opaque.send(&fixture).await.status, 403);
}

#[tokio::test]
async fn reports_session_state_without_a_credential() {
    let fixture = fixture().await;
    let anonymous = Call {
        conn: conn("192.168.1.20", false),
        host: "192.168.1.5:3747",
        ..here(Method::GET, "/api/access/session")
    }
    .send(&fixture)
    .await;
    assert_eq!(anonymous.status, 200);
    assert_eq!(anonymous.body["authenticated"], false);
    assert_eq!(anonymous.body["principal"], "none");
    assert_eq!(anonymous.body["pairingAvailable"], false);
    assert_eq!(
        anonymous.body["pairingBlockedReason"],
        "plaintext_transport"
    );
    let own = here(Method::GET, "/api/access/session")
        .local()
        .send(&fixture)
        .await;
    assert_eq!(own.body["principal"], "local");
}

/// A request a trusted proxy forwards from the public URL.
fn proxied(method: Method, path: &str) -> Call<'_> {
    Call {
        conn: conn("172.17.0.2", false),
        host: "nerve.example.com",
        ..here(method, path)
    }
    .with("x-forwarded-for", "203.0.113.7")
    .with("x-forwarded-proto", "https")
}

async fn public_fixture() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    fixture_at(home, Some("https://nerve.example.com")).await
}

#[tokio::test]
async fn a_proxied_request_without_a_credential_is_refused() {
    let fixture = public_fixture().await;
    let ping = proxied(Method::GET, "/api/ping").send(&fixture).await;
    assert_eq!(ping.status, 401);
    let mint = proxied(Method::POST, "/api/access/pairing-codes")
        .json(json!({ "purpose": "browser" }))
        .send(&fixture)
        .await;
    assert_eq!(mint.status, 401);
}

#[tokio::test]
async fn a_remote_browser_pairs_through_the_public_url() {
    let fixture = public_fixture().await;
    let code = fixture
        .access
        .create_pairing_code(PairingPurpose::Browser, 120)
        .unwrap();
    let links = serde_json::to_value(&code.links).unwrap();
    let url = format!("https://nerve.example.com/#pair={}", code.code);
    assert_eq!(
        links,
        json!([{ "kind": "public", "label": "Public URL", "url": url }])
    );
    let paired = proxied(Method::POST, "/api/access/pair")
        .json(redeem(&code.code, "Laptop", "browser"))
        .send(&fixture)
        .await;
    assert_eq!(paired.status, 200, "{}", paired.body);
    let ping = proxied(Method::GET, "/api/ping").with("cookie", cookie_of(&paired));
    assert_eq!(ping.send(&fixture).await.status, 200);
}

#[tokio::test]
async fn announces_a_browser_code_until_a_device_exists() {
    let fixture = public_fixture().await;
    let code = fixture.access.first_run_code(true).unwrap();
    assert_eq!(code.purpose, PairingPurpose::Browser);
    assert_eq!(code.links[0].kind, PairingLinkKind::Public);
    pair_bearer(&fixture, "d").await;
    assert!(fixture.access.first_run_code(true).is_none());
}

#[tokio::test]
async fn keeps_a_passkey_device_of_an_older_release_signed_in() {
    let home = tempfile::tempdir().unwrap();
    let secret = "s".repeat(43);
    let id = "dev_0123456789abcdef";
    let now = system_clock()();
    let hash: String = Sha256::digest(secret.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    std::fs::create_dir_all(home.path().join("secrets")).unwrap();
    let file = json!({
        "version": 1,
        "devices": [{
            "device": {
                "id": id, "name": "Old browser", "kind": "browser", "createdAt": now,
                "lastSeenAt": now, "method": "passkey",
                "expiresAt": now + 180i64 * 24 * 60 * 60 * 1000,
            },
            "secretHash": hash,
            "secretIssuedAt": now,
        }],
        "owner": { "passkeys": [
            { "id": "pk1", "publicKey": "k", "counter": 0, "name": "Key", "createdAt": now },
        ] },
    });
    let path = nerve_storage::paths::HomePaths::new(home.path()).devices;
    std::fs::write(path, file.to_string()).unwrap();
    let fixture = fixture_at(home, None).await;
    let listed = lan(Method::GET, "/api/access/devices")
        .bearer(&format!("nd_{id}.{secret}"))
        .send(&fixture)
        .await;
    assert_eq!(listed.status, 200, "{}", listed.body);
    assert_eq!(listed.body["devices"][0]["method"], "passkey");
    assert_eq!(listed.body["devices"][0]["current"], true);
}

#[tokio::test]
async fn serves_push_only_to_paired_devices() {
    let fixture = fixture().await;
    for (method, path) in [
        (Method::GET, "/api/access/push"),
        (Method::DELETE, "/api/access/push/subscription"),
        (Method::POST, "/api/access/push/test"),
    ] {
        let reply = here(method, path).local().send(&fixture).await;
        assert_eq!(reply.status, 403, "{path}");
    }
}

/// On a socket the tunnel listener accepted.
fn tunnelled(method: Method, path: &str) -> Call<'_> {
    Call {
        conn: ConnInfo {
            via_tunnel: true,
            ..conn("127.0.0.1", false)
        },
        host: "pc.tail1234.ts.net",
        ..here(method, path)
    }
}

#[tokio::test]
async fn the_tunnel_refuses_the_local_token() {
    let fixture = fixture().await;
    let reply = tunnelled(Method::GET, "/api/ping")
        .local()
        .with("x-forwarded-for", "100.64.0.9")
        .send(&fixture)
        .await;
    assert_eq!(reply.status, 401);
}

#[tokio::test]
async fn refuses_requests_marked_as_funnel_traffic() {
    let fixture = fixture().await;
    let reply = tunnelled(Method::GET, "/api/ping")
        .with("tailscale-funnel-request", "?1")
        .send(&fixture)
        .await;
    assert_eq!(reply.status, 403);
}

struct Tunnel(std::sync::Mutex<Option<String>>);

impl ShareOrigins for Tunnel {
    fn iroh(&self) -> Option<String> {
        None
    }

    fn tunnel(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn lan(&self) -> Vec<ShareOrigin> {
        Vec::new()
    }
}

struct Silent;

impl crate::access::service::AccessNotifier for Silent {
    fn device_paired(&self, _: &nerve_contracts::Device) {}
    fn device_revoked(&self, _: &str, _: &'static str) {}
    fn local_token_rotated(&self, _: &str) {}
}

#[tokio::test]
async fn lists_the_tunnel_link_first_and_only_while_it_is_on() {
    let fixture = fixture().await;
    let tunnel = Arc::new(Tunnel(std::sync::Mutex::new(None)));
    fixture.access.bind(Arc::new(Silent), tunnel.clone());
    let links = |fixture: &Fixture| {
        let code = fixture
            .access
            .create_pairing_code(PairingPurpose::Mobile, 120);
        code.unwrap().links
    };
    assert!(
        links(&fixture)
            .iter()
            .all(|link| link.kind != PairingLinkKind::Tunnel)
    );
    *tunnel.0.lock().unwrap() = Some("https://pc.tail1234.ts.net:8443".to_owned());
    let links = links(&fixture);
    assert_eq!(links[0].kind, PairingLinkKind::Tunnel);
    assert!(
        links[0]
            .url
            .starts_with("https://pc.tail1234.ts.net:8443/#pair="),
        "{}",
        links[0].url
    );
}
