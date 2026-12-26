use super::*;
use tokio::sync::oneshot;

#[derive(Default)]
struct Recorded(std::sync::Mutex<Vec<(String, Value)>>);

impl Notices for Recorded {
    fn publish<'a>(&'a self, kind: &'a str, data: Value) -> PortFuture<'a, ()> {
        self.0.lock().unwrap().push((kind.to_owned(), data));
        Box::pin(async {})
    }
}

fn service() -> (Arc<Recorded>, SignInService) {
    let notices = Arc::new(Recorded::default());
    (notices.clone(), SignInService::new(notices))
}

async fn until(service: &SignInService, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..1000 {
        let info = service.get(id).await.unwrap();
        if ready(&info) {
            return info;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("the flow did not get there");
}

/// Asks one choice and one secret, and succeeds with `key`.
fn login(interaction: SignInInteraction) -> PortFuture<'static, Result<(), String>> {
    Box::pin(async move {
        let options = json!({ "type": "select", "message": "How?",
            "options": [{ "id": "a", "label": "A" }] });
        let none = CancellationToken::new;
        interaction.prompt(&options, none()).await?.await?;
        let secret = json!({ "type": "secret", "message": "Key" });
        let key = interaction.prompt(&secret, none()).await?.await?;
        if key == "key" {
            Ok(())
        } else {
            Err("fetch failed".to_owned())
        }
    })
}

#[tokio::test]
async fn a_new_flow_can_start_while_the_last_one_still_publishes() {
    let (_, service) = service();
    let ok = |_: SignInInteraction| -> PortFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    };
    let slow = |_| -> PortFuture<'static, ()> { Box::pin(std::future::pending()) };
    let first = service.start("p", "P", None, ok, slow).await.unwrap();
    let id = first["flowId"].as_str().unwrap();
    until(&service, id, |info| info["state"] == "succeeded").await;
    start(&service).await.unwrap();
}

async fn start(service: &SignInService) -> Result<String, SignInError> {
    let info = service
        .start("p", "P", None, login, |_| Box::pin(async {}))
        .await?;
    Ok(info["flowId"].as_str().unwrap().to_owned())
}

fn interaction_id(info: &Value) -> String {
    info["interaction"]["interactionId"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

async fn answer(service: &SignInService, id: &str, key: &str) {
    let info = until(service, id, |info| info["interaction"]["type"] == "choice").await;
    let wrong = FlowResponse::Select {
        interaction_id: interaction_id(&info),
        selected_id: "b".into(),
    };
    let refused = service.respond(id, wrong).await.unwrap_err();
    assert_eq!(refused.code, "OAUTH_OPTION_INVALID");
    let chosen = FlowResponse::Select {
        interaction_id: interaction_id(&info),
        selected_id: "a".into(),
    };
    service.respond(id, chosen).await.unwrap();
    let info = until(service, id, |info| {
        info["interaction"]["type"] == "text_input"
    })
    .await;
    assert_eq!(info["interaction"]["inputKind"], "secret");
    let text = |value: &str| FlowResponse::Text {
        interaction_id: interaction_id(&info),
        value: value.to_owned(),
    };
    let empty = service.respond(id, text(" ")).await.unwrap_err();
    assert_eq!(empty.code, "OAUTH_RESPONSE_REQUIRED");
    service.respond(id, text(key)).await.unwrap();
    let stale = service.respond(id, text(key)).await;
    assert!(stale.map_or_else(|error| error.code == "OAUTH_PROMPT_MISMATCH", |_| true));
}

#[tokio::test]
async fn one_flow_per_subject_until_it_ends() {
    let (notices, service) = service();
    let id = start(&service).await.unwrap();
    let busy = start(&service).await.unwrap_err();
    assert_eq!(busy.message, "OAuth login for p is already active.");
    answer(&service, &id, "key").await;
    let info = until(&service, &id, |info| info["state"] == "succeeded").await;
    assert_eq!(info["successMessage"], "Connected to P.");
    assert!(info.get("interaction").is_none());
    let kinds: Vec<_> = notices
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|notice| notice.0.clone())
        .collect();
    assert_eq!(kinds, ["auth.oauth_flow_updated"; 4]);
    until(&service, &id, |_| true).await;
    tokio::task::yield_now().await;
    start(&service).await.unwrap();
}

#[tokio::test]
async fn a_failure_carries_advice_and_is_announced() {
    let (notices, service) = service();
    let id = start(&service).await.unwrap();
    answer(&service, &id, "bad").await;
    let info = until(&service, &id, |info| info["state"] == "failed").await;
    assert_eq!(info["failure"]["message"], FAILED);
    let detail = info["failure"]["detail"].as_str().unwrap();
    assert!(detail.starts_with("fetch failed\n\nThis looks like a network"));
    let last = notices.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last.0, "auth.oauth_login_failed");
}

#[tokio::test]
async fn cancelling_ends_the_prompt_and_stays_cancelled() {
    let (_, service) = service();
    let id = start(&service).await.unwrap();
    until(&service, &id, |info| {
        info["interaction"]["type"] == "choice"
    })
    .await;
    assert_eq!(service.cancel(&id).await.unwrap()["state"], "cancelled");
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(service.get(&id).await.unwrap()["state"], "cancelled");
    start(&service).await.unwrap();
    assert_eq!(service.get("gone").await.unwrap_err().status, 404);
}

/// The other cases of `sign-in-service.test.ts`. `gate` lets a login wait for the test.
type Gate = Arc<tokio::sync::Notify>;

fn showing(
    event: Value,
    gate: Gate,
) -> impl FnOnce(SignInInteraction) -> PortFuture<'static, Result<(), String>> + Send + 'static {
    move |interaction| {
        Box::pin(async move {
            interaction.notify(&event).await;
            gate.notified().await;
            Ok(())
        })
    }
}

fn nothing(_: Value) -> PortFuture<'static, ()> {
    Box::pin(async {})
}

async fn run(
    service: &SignInService,
    login: impl FnOnce(SignInInteraction) -> PortFuture<'static, Result<(), String>> + Send + 'static,
) -> String {
    let info = service.start("p", "P", None, login, nothing).await.unwrap();
    info["flowId"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_device_code_has_its_expiry_and_nothing_changes_after_success() {
    let (_, service) = service();
    let gate = Gate::default();
    let event = json!({ "type": "device_code", "userCode": "ABCD-EFGH",
        "verificationUri": "https://example.com/device", "intervalSeconds": 5,
        "expiresInSeconds": 60 });
    let before = now_ms() as i64;
    let id = run(&service, showing(event, gate.clone())).await;
    let info = until(&service, &id, |info| {
        info["interaction"]["type"] == "device_code"
    })
    .await;
    let interaction = &info["interaction"];
    assert_eq!(interaction["userCode"], "ABCD-EFGH");
    assert_eq!(interaction["intervalSeconds"].as_f64(), Some(5.0));
    let expires = interaction["expiresAt"].as_str().unwrap();
    assert!(date::parse(expires).unwrap().epoch_ms(0) >= before + 59_000);
    gate.notify_one();
    let info = until(&service, &id, |info| info["state"] == "succeeded").await;
    assert!(info.get("interaction").is_none());
}

#[tokio::test]
async fn typed_authorization_input_reaches_the_provider() {
    let (_, service) = service();
    let (sent, received) = oneshot::channel();
    let id = run(&service, move |interaction: SignInInteraction| {
        Box::pin(async move {
            let event = json!({ "type": "auth_url",
                "url": "https://provider.example/authorize",
                "instructions": "Continue in your browser." });
            interaction.notify(&event).await;
            let prompt = json!({ "type": "manual_code",
                "message": "Paste the authorization code or redirect URL",
                "placeholder": "Authorization code" });
            let value = interaction.prompt(&prompt, CancellationToken::new());
            let value = value.await?.await?;
            let _ = sent.send(value);
            Ok(())
        })
    })
    .await;
    let info = until(&service, &id, |info| {
        info["interaction"]["manualEntry"]["acceptedInput"] == "authorization_input"
    })
    .await;
    assert_eq!(info["interaction"]["type"], "browser");
    let entry = &info["interaction"]["manualEntry"];
    let response = FlowResponse::ManualRedirect {
        interaction_id: entry["interactionId"].as_str().unwrap().into(),
        value: "provider-code".into(),
    };
    service.respond(&id, response).await.unwrap();
    assert_eq!(received.await.unwrap(), "provider-code");
    until(&service, &id, |info| info["state"] == "succeeded").await;
}

#[tokio::test]
async fn a_pasted_loopback_redirect_is_relayed_to_the_providers_callback() {
    let (_, service) = service();
    let listener = listen(None, &CancellationToken::new()).await.unwrap();
    let callback = listener.redirect_uri.replace("127.0.0.1", "localhost");
    let state = listener.state.clone();
    let mut authorization = Url::parse("https://provider.example/authorize").unwrap();
    authorization
        .query_pairs_mut()
        .append_pair("redirect_uri", &callback)
        .append_pair("state", &state);
    let id = run(&service, move |interaction: SignInInteraction| {
        Box::pin(async move {
            let event = json!({ "type": "auth_url", "url": authorization.as_str() });
            interaction.notify(&event).await;
            let code = listener.code().await.map_err(|error| error.0)?;
            (code == "auth-code").then_some(()).ok_or(code)
        })
    })
    .await;
    let info = until(&service, &id, |info| {
        info["interaction"]["type"] == "browser"
    })
    .await;
    let entry = &info["interaction"]["manualEntry"];
    assert_eq!(entry["acceptedInput"], "redirect_url");
    let response = FlowResponse::ManualRedirect {
        interaction_id: entry["interactionId"].as_str().unwrap().into(),
        value: format!("{callback}?code=auth-code&state={state}"),
    };
    service.respond(&id, response).await.unwrap();
    until(&service, &id, |info| info["state"] == "succeeded").await;
}

const ACCOUNT: Option<(&str, &str)> = Some(("svc", "acct-1"));

#[tokio::test]
async fn an_accounts_login_reports_success_once() {
    let (_, service) = service();
    let gate = Gate::default();
    let done = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = done.clone();
    let event = json!({ "type": "device_code", "userCode": "ABCD",
        "verificationUri": "https://example.test/device" });
    let flow = service
        .start(
            "account:acct-1",
            "Work",
            ACCOUNT,
            showing(event, gate.clone()),
            move |info| {
                seen.lock().unwrap().push(info["state"].clone());
                Box::pin(async {})
            },
        )
        .await
        .unwrap();
    assert_eq!(flow["account"], json!({ "kind": "svc", "id": "acct-1" }));
    assert_eq!(flow["provider"], "account:acct-1");
    assert_eq!(flow["providerName"], "Work");
    let id = flow["flowId"].as_str().unwrap();
    until(&service, id, |info| {
        info["interaction"]["type"] == "device_code"
    })
    .await;
    gate.notify_one();
    let info = until(&service, id, |info| info["state"] == "succeeded").await;
    assert_eq!(info["account"]["id"], "acct-1");
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(*done.lock().unwrap(), ["succeeded"]);
}

fn waiting(interaction: SignInInteraction) -> PortFuture<'static, Result<(), String>> {
    Box::pin(async move {
        interaction.cancel.cancelled().await;
        Err("stop".to_owned())
    })
}

#[tokio::test]
async fn one_sign_in_per_account_and_a_failure_carries_the_logins_message() {
    let (_, service) = service();
    let start = |subject: &'static str| service.start(subject, "Work", ACCOUNT, waiting, nothing);
    let first = start("account:acct-1").await.unwrap();
    let busy = start("account:acct-1").await.unwrap_err();
    assert!(busy.message.contains("already active"), "{}", busy.message);
    start("account:acct-2").await.unwrap();
    let id = first["flowId"].as_str().unwrap();
    service.cancel(id).await.unwrap();
    assert_eq!(service.get(id).await.unwrap()["state"], "cancelled");
    let expired = |_: SignInInteraction| -> PortFuture<'static, Result<(), String>> {
        Box::pin(async { Err("The sign-in code expired.".to_owned()) })
    };
    let failing = service
        .start("account:acct-1", "Work", ACCOUNT, expired, nothing)
        .await
        .unwrap();
    let id = failing["flowId"].as_str().unwrap();
    let info = until(&service, id, |info| info["state"] == "failed").await;
    assert_eq!(info["failure"]["detail"], "The sign-in code expired.");
}

#[tokio::test(start_paused = true)]
async fn cancelling_closes_the_listener_and_a_flow_outliving_its_timeout_fails() {
    let (_, service) = service();
    let (sent, listening) = oneshot::channel();
    let (closed, result) = oneshot::channel();
    let flow = service
        .start(
            "account:acct-1",
            "Work",
            ACCOUNT,
            move |interaction| {
                Box::pin(async move {
                    let listener = interaction.listen_loopback(None).await;
                    let listener = listener.map_err(|error| error.0)?;
                    let _ = sent.send(());
                    let _ = closed.send(listener.code().await.is_err());
                    Ok(())
                })
            },
            nothing,
        )
        .await
        .unwrap();
    listening.await.unwrap();
    let id = flow["flowId"].as_str().unwrap();
    service.cancel(id).await.unwrap();
    assert!(result.await.unwrap());

    let slow = service
        .start("account:acct-2", "Work", ACCOUNT, waiting, nothing)
        .await
        .unwrap();
    let id = slow["flowId"].as_str().unwrap();
    tokio::time::sleep(Duration::from_secs(10 * 60 + 1)).await;
    let info = until(&service, id, |info| info["state"] == "failed").await;
    assert!(info["failure"].is_object(), "{info}");
}
