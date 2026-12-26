use super::*;
use crate::ports::Notices;
use crate::signin::SignInService;
use crate::test_support::{Hit, fake_service};
use tokio::sync::oneshot;

struct Quiet;

impl Notices for Quiet {
    fn publish<'a>(&'a self, _: &'a str, _: Value) -> PortFuture<'a, ()> {
        Box::pin(async {})
    }
}

type Hits = Arc<Mutex<Vec<Hit>>>;

async fn service(
    answer: impl Fn(&Hit, usize) -> (u16, Value) + Send + Sync + 'static,
) -> (String, Hits) {
    let hits = Hits::default();
    let seen = hits.clone();
    let base = fake_service(move |hit| {
        let mut seen = seen.lock().unwrap();
        let count = seen.iter().filter(|other| other.path == hit.path).count();
        seen.push(hit.clone());
        answer(hit, count)
    })
    .await;
    (base, hits)
}

fn provider() -> OAuth2Provider {
    let wait: Wait = Arc::new(|_| Box::pin(async {}));
    OAuth2Provider::with_wait(UrlGuard::default(), true, wait)
}

fn account(provider: Value) -> ProviderAccount {
    let kind = json!({ "kind": "svc", "label": "Service",
        "fields": {
            "clientId": { "type": "string", "label": "Client id", "default": "shipped-id" },
            "tenant": { "type": "string", "label": "Tenant" } },
        "provider": provider });
    ProviderAccount {
        id: "a".into(),
        kind: Arc::new(kind),
        fields: Map::new(),
        credentials: None,
    }
}

fn signed(refresh: Option<&str>) -> CredentialBlob {
    let mut blob = CredentialBlob::new(BTreeMap::new());
    let mut state = json!({ "accessToken": "old" });
    if let Some(refresh) = refresh {
        state["refreshToken"] = refresh.into();
    }
    blob.state = Some(state);
    blob.granted_scopes = Some(vec!["kept".into()]);
    blob
}

#[tokio::test]
async fn refresh_keeps_what_the_answer_leaves_out_and_maps_errors() {
    let (base, hits) = service(|_, count| match count {
        0 => (200, json!({ "access_token": "new", "expires_in": "60" })),
        1 => (400, json!({ "error": "invalid_grant" })),
        2 => (
            401,
            json!({ "error": "invalid_client", "error_description": "no" }),
        ),
        3 => (503, json!({})),
        _ => (200, json!("text")),
    })
    .await;
    let account = account(json!({ "type": "oauth2", "tokenUrl": format!("{base}/token") }));
    let provider = provider();
    let credential = signed(Some("r1"));
    let refresh = || provider.refresh(&account, &credential, CancellationToken::new());
    let Ok(Outcome::Ready(ready)) = refresh().await else {
        panic!("not ready");
    };
    assert_eq!(
        ready.state,
        Some(json!({ "accessToken": "new", "refreshToken": "r1" }))
    );
    assert_eq!(ready.granted_scopes, Some(vec!["kept".to_owned()]));
    assert!(ready.expires_at.is_some());
    assert_eq!(
        hits.lock().unwrap()[0].body,
        "grant_type=refresh_token&refresh_token=r1&client_id=shipped-id"
    );
    assert!(matches!(refresh().await, Ok(Outcome::NeedsSignIn(Some(_)))));
    let Ok(Outcome::Failed(Some(message))) = refresh().await else {
        panic!("not failed");
    };
    assert!(message.contains("client id or secret (no)"), "{message}");
    assert!(
        matches!(refresh().await, Err(ProviderError::Transient(message)) if message.ends_with("(HTTP 503)."))
    );
    assert!(
        matches!(refresh().await, Err(ProviderError::Other(message)) if message.contains("did not answer with JSON"))
    );
    assert!(!provider.can_refresh(&signed(None), &account));
}

/// Runs the interactive sign-in inside a flow and hands back its outcome.
async fn sign_in(
    provider: Arc<OAuth2Provider>,
    account: ProviderAccount,
) -> (
    SignInService,
    String,
    oneshot::Receiver<Result<Outcome, ProviderError>>,
) {
    let flows = SignInService::new(Arc::new(Quiet));
    let (done, outcome) = oneshot::channel();
    let info = flows
        .start(
            "account:a",
            "A",
            Some(("svc", "a")),
            move |interaction| {
                Box::pin(async move {
                    let secrets = BTreeMap::new();
                    let result = provider
                        .sign_in(&account, &secrets, Some(interaction))
                        .await;
                    let _ = done.send(result);
                    Ok(())
                })
            },
            |_| Box::pin(async {}),
        )
        .await
        .unwrap();
    let id = info["flowId"].as_str().unwrap().to_owned();
    (flows, id, outcome)
}

async fn until(flows: &SignInService, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..2000 {
        let info = flows.get(id).await.unwrap();
        if ready(&info) {
            return info;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the flow did not get there");
}

#[tokio::test]
async fn signs_in_with_a_pkce_redirect_and_reads_the_identity() {
    let (base, hits) = service(|hit, _| match hit.path.as_str() {
        "/.well-known/openid-configuration" => (200, json!({})),
        "/token" => (
            200,
            json!({ "access_token": "a", "refresh_token": "r", "scope": "x y" }),
        ),
        _ => (200, json!({ "user": { "login": "octo", "id": 7 } })),
    })
    .await;
    let account = account(json!({ "type": "oauth2",
        "authorizationUrl": format!("{base}/authorize?prompt=old&keep=1"),
        "tokenUrl": format!("{base}/token"),
        "authorizationParams": { "prompt": "consent", "client_id": "overridden" },
        "userinfo": { "url": format!("{base}/me"),
            "identity": { "login": "user.login", "id": "user.id", "no": "user.missing" } } }));
    let (flows, id, outcome) = sign_in(Arc::new(provider()), account).await;
    let info = until(&flows, &id, |info| info["interaction"]["type"] == "browser").await;
    let url = Url::parse(info["interaction"]["authorizationUrl"].as_str().unwrap()).unwrap();
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(
        (query["prompt"].as_str(), query["keep"].as_str()),
        ("consent", "1")
    );
    assert_eq!(query["client_id"], "shipped-id");
    let redirect = format!("{}?code=c&state={}", query["redirect_uri"], query["state"]);
    let client = nerve_net::client::builder()
        .unwrap()
        .no_proxy()
        .build()
        .unwrap();
    client.get(redirect).send().await.unwrap();
    let Ok(Ok(Outcome::Ready(ready))) = outcome.await else {
        panic!("not signed in");
    };
    assert_eq!(
        ready.granted_scopes,
        Some(vec!["x".to_owned(), "y".to_owned()])
    );
    let identity = ready.identity.unwrap();
    assert_eq!(
        (
            identity["login"].as_str(),
            identity["id"].as_str(),
            identity.len()
        ),
        ("octo", "7", 2)
    );
    let hits = hits.lock().unwrap();
    let body: HashMap<String, String> = form_urlencoded::parse(hits[0].body.as_bytes())
        .into_owned()
        .collect();
    let proof = base64::encode_url(digest(&SHA256, body["code_verifier"].as_bytes()).as_ref());
    assert_eq!(proof, query["code_challenge"]);
    assert_eq!(hits[1].authorization.as_deref(), Some("Bearer a"));
}

#[tokio::test]
async fn polls_a_device_code_after_the_user_chooses_it() {
    let (base, hits) = service(|hit, count| match (hit.path.as_str(), count) {
        ("/device", _) => (
            200,
            json!({ "device_code": "d", "user_code": "U-1",
            "verification_url": "https://svc.test/activate", "expires_in": 600 }),
        ),
        (_, 0) => (400, json!({ "error": "authorization_pending" })),
        (_, 1) => (400, json!({ "error": "slow_down" })),
        _ => (400, json!({ "error": "access_denied" })),
    })
    .await;
    let account = account(
        json!({ "type": "oauth2", "flows": ["authorization_code", "device_code"],
        "deviceAuthorizationUrl": format!("{base}/device"), "tokenUrl": format!("{base}/token") }),
    );
    let (flows, id, outcome) = sign_in(Arc::new(provider()), account).await;
    let info = until(&flows, &id, |info| info["interaction"]["type"] == "choice").await;
    let chosen = crate::signin::FlowResponse::Select {
        interaction_id: info["interaction"]["interactionId"]
            .as_str()
            .unwrap()
            .into(),
        selected_id: "device_code".into(),
    };
    flows.respond(&id, chosen).await.unwrap();
    assert_eq!(
        outcome.await.unwrap(),
        Ok(Outcome::NeedsSignIn(Some(
            "The sign-in was declined.".into()
        )))
    );
    assert_eq!(hits.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn refuses_private_origins_unless_allowed() {
    let guarded = OAuth2Provider::new(UrlGuard::default(), false);
    let account = account(json!({ "type": "oauth2", "tokenUrl": "http://127.0.0.1:1/token" }));
    let refused = guarded
        .refresh(&account, &signed(Some("r")), CancellationToken::new())
        .await;
    assert!(
        matches!(refused, Err(ProviderError::Other(message)) if message.contains("blocked by host policy"))
    );
}

/// The other cases of `oauth2-provider.test.ts` and `github-device-flow.test.ts`.
fn client(extra: Value, fields: Value, base: &str) -> ProviderAccount {
    let mut definition = json!({ "type": "oauth2",
        "authorizationUrl": format!("{base}/authorize"), "tokenUrl": format!("{base}/token"),
        "deviceAuthorizationUrl": format!("{base}/device"), "scopes": ["read", "write"],
        "clientSecret": "clientSecret" });
    for (name, value) in extra.as_object().unwrap() {
        definition[name] = value.clone();
    }
    let mut account = account(definition);
    account.fields = fields.as_object().unwrap().clone();
    account
}

fn form(body: &str) -> HashMap<String, String> {
    form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect()
}

/// Opens the redirect of a browser flow as the service would, with `answer` as query.
async fn redirect_back(flows: &SignInService, id: &str, answer: &str) -> HashMap<String, String> {
    let info = until(flows, id, |info| info["interaction"]["type"] == "browser").await;
    let url = info["interaction"]["authorizationUrl"].as_str().unwrap();
    let url = Url::parse(url).unwrap();
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    let client = nerve_net::client::builder()
        .unwrap()
        .no_proxy()
        .build()
        .unwrap();
    let redirect = &query["redirect_uri"];
    let bad = client.get(format!("{redirect}?code=evil&state=nope"));
    assert_eq!(bad.send().await.unwrap().status(), 400);
    let good = format!("{redirect}?{answer}&state={}", query["state"]);
    client.get(good).send().await.unwrap();
    query
}

#[tokio::test]
async fn the_client_id_field_wins_and_the_redirect_path_is_the_authors() {
    let (base, hits) = service(|_, _| (200, json!({ "access_token": "t" }))).await;
    let account = client(
        json!({ "redirectPath": "/oauth/callback" }),
        json!({ "clientId": "mine" }),
        &base,
    );
    let (flows, id, outcome) = sign_in(Arc::new(provider()), account).await;
    let query = redirect_back(&flows, &id, "code=the-code").await;
    assert_eq!(query["client_id"], "mine");
    assert_eq!(query["scope"], "read write");
    assert_eq!(query["code_challenge_method"], "S256");
    let redirect = Url::parse(&query["redirect_uri"]).unwrap();
    assert_eq!(redirect.host_str(), Some("127.0.0.1"));
    assert_eq!(redirect.path(), "/oauth/callback");
    let Ok(Ok(Outcome::Ready(ready))) = outcome.await else {
        panic!("not signed in");
    };
    // No expiry and no scope in the answer: it does not expire and has what was asked.
    assert_eq!(ready.expires_at, None);
    assert_eq!(
        ready.granted_scopes,
        Some(vec!["read".to_owned(), "write".to_owned()])
    );
    let sent = form(&hits.lock().unwrap()[0].body);
    assert_eq!(sent["grant_type"], "authorization_code");
    assert_eq!(sent["code"], "the-code");
}

#[tokio::test]
async fn a_refused_authorization_ends_the_sign_in_with_the_services_error() {
    let (base, _) = service(|_, _| (404, json!({}))).await;
    let account = client(json!({}), json!({}), &base);
    let (flows, id, outcome) = sign_in(Arc::new(provider()), account).await;
    redirect_back(&flows, &id, "error=access_denied").await;
    let error = outcome.await.unwrap().unwrap_err();
    assert!(error.to_string().contains("access_denied"), "{error}");
}

#[tokio::test]
async fn a_device_code_is_shown_and_polled_through_pending_and_slow_down() {
    let (base, hits) = service(|hit, count| match (hit.path.as_str(), count) {
        ("/device", _) => (
            200,
            json!({ "device_code": "dev-1", "user_code": "ABCD-1234",
            "verification_uri": "https://example.test/device", "expires_in": 900,
            "interval": 5 }),
        ),
        ("/me", _) => (200, json!({ "login": "octo" })),
        (_, 0) => (400, json!({ "error": "authorization_pending" })),
        // GitHub answers polls with 200 and an error.
        (_, 1) => (200, json!({ "error": "slow_down" })),
        _ => (
            200,
            json!({ "access_token": "dev-access", "refresh_token": "dev-refresh" }),
        ),
    })
    .await;
    let waits = Arc::new(Mutex::new(Vec::new()));
    let seen = waits.clone();
    let wait: Wait = Arc::new(move |millis| {
        seen.lock().unwrap().push(millis);
        Box::pin(async { tokio::time::sleep(Duration::from_millis(20)).await })
    });
    let provider = OAuth2Provider::with_wait(UrlGuard::default(), true, wait);
    let account = client(
        json!({ "flows": ["device_code"], "userinfo": { "url": format!("{base}/me"),
            "identity": { "login": "login" } } }),
        json!({ "clientId": "Iv1.example" }),
        &base,
    );
    let (flows, id, outcome) = sign_in(Arc::new(provider), account).await;
    let info = until(&flows, &id, |info| {
        info["interaction"]["userCode"] == "ABCD-1234"
    })
    .await;
    assert_eq!(
        info["interaction"]["verificationUrl"],
        "https://example.test/device"
    );
    assert_eq!(info["interaction"]["intervalSeconds"].as_f64(), Some(5.0));
    assert!(info["interaction"]["expiresAt"].is_string());
    let Ok(Ok(Outcome::Ready(ready))) = outcome.await else {
        panic!("not signed in");
    };
    assert_eq!(ready.identity.unwrap()["login"], "octo");
    assert_eq!(*waits.lock().unwrap(), [5000, 5000, 10_000]);
    let hits = hits.lock().unwrap();
    let device = form(&hits[0].body);
    assert_eq!(device["client_id"], "Iv1.example");
    assert_eq!(device["scope"], "read write");
    let poll = form(&hits[1].body);
    assert_eq!(
        poll["grant_type"],
        "urn:ietf:params:oauth:grant-type:device_code"
    );
    assert_eq!(poll["device_code"], "dev-1");
}

#[tokio::test]
async fn a_declined_or_expired_device_code_needs_a_new_sign_in() {
    for (code, message) in [("access_denied", "declined"), ("expired_token", "expired")] {
        let (base, _) = service(move |hit, _| match hit.path.as_str() {
            "/device" => (
                200,
                json!({ "device_code": "d", "user_code": "U",
                "verification_uri": "https://example.test/device", "expires_in": 900 }),
            ),
            _ => (400, json!({ "error": code })),
        })
        .await;
        let account = client(json!({ "flows": ["device_code"] }), json!({}), &base);
        let (_flows, _, outcome) = sign_in(Arc::new(provider()), account).await;
        let Ok(Ok(Outcome::NeedsSignIn(Some(said)))) = outcome.await else {
            panic!("{code}");
        };
        assert!(said.contains(message), "{said}");
    }
}

#[tokio::test]
async fn endpoints_come_from_discovery_and_field_templates() {
    let origin = Arc::new(Mutex::new(String::new()));
    let known = origin.clone();
    let (base, _) = service(move |hit, _| {
        let base = known.lock().unwrap().clone();
        match hit.path.as_str() {
            "/acme/.well-known/openid-configuration" => (
                200,
                json!({ "authorization_endpoint": format!("{base}/authorize"),
                    "token_endpoint": format!("{base}/real-token") }),
            ),
            "/real-token" => (200, json!({ "access_token": "new" })),
            _ => (404, json!({})),
        }
    })
    .await;
    *origin.lock().unwrap() = base.clone();
    let extra = json!({ "discovery": format!("{base}/{{tenant}}"), "tokenUrl": null,
        "authorizationUrl": null });
    let provider = provider();
    let credential = signed(Some("r"));
    let acme = client(extra.clone(), json!({ "tenant": "acme" }), &base);
    let refreshed = provider.refresh(&acme, &credential, CancellationToken::new());
    assert!(matches!(refreshed.await, Ok(Outcome::Ready(_))));
    let missing = client(extra, json!({}), &base);
    let refused = provider.refresh(&missing, &credential, CancellationToken::new());
    let error = refused.await.unwrap_err();
    assert!(error.to_string().contains("Fill in \"Tenant\""), "{error}");
}

#[tokio::test]
async fn refresh_rotates_the_token_sends_the_secret_and_takes_the_scopes() {
    let (base, hits) = service(|_, count| match count {
        0 => (
            200,
            json!({ "access_token": "a2", "refresh_token": "r-new", "expires_in": 60 }),
        ),
        _ => (200, json!({ "access_token": "a", "scope": "read" })),
    })
    .await;
    let account = client(json!({}), json!({}), &base);
    let provider = provider();
    let mut credential = signed(Some("r-old"));
    credential
        .secrets
        .insert("clientSecret".into(), "shh".into());
    let refresh = || provider.refresh(&account, &credential, CancellationToken::new());
    let Ok(Outcome::Ready(rotated)) = refresh().await else {
        panic!("not ready");
    };
    assert_eq!(
        rotated.state,
        Some(json!({ "accessToken": "a2", "refreshToken": "r-new" }))
    );
    let Ok(Outcome::Ready(narrowed)) = refresh().await else {
        panic!("not ready");
    };
    assert_eq!(narrowed.granted_scopes, Some(vec!["read".to_owned()]));
    let sent = form(&hits.lock().unwrap()[0].body);
    assert_eq!(sent["refresh_token"], "r-old");
    assert_eq!(sent["client_secret"], "shh");
}

#[tokio::test]
async fn an_unreachable_service_is_transient_and_no_refresh_token_needs_sign_in() {
    let account = client(json!({}), json!({}), "http://127.0.0.1:1");
    let provider = provider();
    let refresh = |credential: CredentialBlob| {
        let (provider, account) = (&provider, &account);
        async move {
            let cancel = CancellationToken::new();
            provider.refresh(account, &credential, cancel).await
        }
    };
    let down = refresh(signed(Some("r"))).await;
    assert!(matches!(down, Err(ProviderError::Transient(_))), "{down:?}");
    assert!(provider.can_refresh(&signed(Some("r")), &account));
    assert!(!provider.can_refresh(&signed(None), &account));
    let bare = refresh(signed(None)).await;
    assert!(matches!(bare, Ok(Outcome::NeedsSignIn(_))), "{bare:?}");
}

#[tokio::test]
async fn the_access_token_is_a_bearer_header_and_the_scopes_are_named() {
    let account = client(json!({}), json!({}), "http://127.0.0.1:1");
    let provider = provider();
    let request = ApplyRequest {
        method: "GET".into(),
        url: Url::parse("https://x.test").unwrap(),
        headers: BTreeMap::new(),
        body: None,
        streamed: false,
    };
    let applied = provider.apply(&account, &signed(None), &request).await;
    let applied = applied.unwrap();
    assert_eq!(
        applied.headers,
        BTreeMap::from([("authorization".to_owned(), "Bearer old".to_owned())])
    );
    assert!(applied.query.is_empty());
    assert_eq!(provider.required_scopes(&account), ["read", "write"]);
    let secrets = BTreeMap::new();
    let unattended = provider.sign_in(&account, &secrets, None).await;
    assert!(matches!(unattended, Ok(Outcome::NeedsSignIn(_))));
}

#[tokio::test]
async fn revoke_sends_the_refresh_token_to_the_revocation_endpoint() {
    let (base, hits) = service(|_, _| (200, json!({}))).await;
    let account = client(
        json!({ "revocationUrl": format!("{base}/revoke") }),
        json!({}),
        &base,
    );
    provider().revoke(&account, &signed(Some("r"))).await;
    let hits = hits.lock().unwrap();
    let sent = form(&hits.iter().find(|hit| hit.path == "/revoke").unwrap().body);
    assert_eq!(sent["token"], "r");
    assert_eq!(sent["token_type_hint"], "refresh_token");
}
