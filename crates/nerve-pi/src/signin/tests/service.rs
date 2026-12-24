use super::*;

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
