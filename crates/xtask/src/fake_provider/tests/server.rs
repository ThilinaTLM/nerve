use super::*;

async fn post(fake: &FakeProvider, path: &str, body: &str) -> (u16, String) {
    let response = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("HTTP client")
        .post(format!("{}{path}", fake.url()))
        .body(body.to_owned())
        .send()
        .await
        .expect("request");
    let status = response.status().as_u16();
    (status, response.text().await.unwrap_or_default())
}

#[tokio::test]
async fn rules_gates_and_the_log_work_together() {
    let fake = FakeProvider::start(0).await.expect("listener");
    fake.reset(
        serde_json::from_value(serde_json::json!([
            { "when": { "lastUser": "hi" }, "times": 1,
              "respond": { "text": ["one", "two"], "gate": "mid" } },
        ]))
        .expect("rules"),
    );
    let body = r#"{"model":"m","messages":[{"role":"user","content":"hi"}]}"#;
    let request = post(&fake, "/v1/chat/completions", body);
    let release = async {
        while !fake.gate_reached("mid") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        fake.release("mid");
    };
    let ((status, text), ()) = tokio::join!(request, release);
    assert_eq!(status, 200);
    assert!(
        text.contains("two") && text.ends_with("[DONE]\n\n"),
        "{text}"
    );

    // Used up: the next one is unmatched and recorded as such.
    let (status, _) = post(&fake, "/v1/chat/completions", body).await;
    assert_eq!(status, 500);
    let log = fake.log();
    assert_eq!(log[0].rule, Some(0));
    assert_eq!(log[1].rule, None);
    assert_eq!(log[1].body, body);
}

#[tokio::test]
async fn a_cut_drops_the_connection_mid_stream() {
    let fake = FakeProvider::start(0).await.expect("listener");
    fake.reset(
        serde_json::from_value(serde_json::json!([
            { "respond": { "text": ["one", "two"], "cutAfter": 2 } },
        ]))
        .expect("rules"),
    );
    let response = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("HTTP client")
        .post(format!("{}/v1/messages", fake.url()))
        .body("{}")
        .send()
        .await
        .expect("request");
    assert!(response.text().await.is_err());
}
