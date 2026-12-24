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
        extension_id: None,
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
