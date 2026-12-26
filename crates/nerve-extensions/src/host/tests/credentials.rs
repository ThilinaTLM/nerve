use super::*;
use nerve_pi::accounts::provider::CredentialCode;
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

/// A bundle as `nerve-ext build` emits it: it registers its provider.
fn run(provider: &str, operation: &'static str) -> CredentialRun {
    CredentialRun {
        code: Arc::new(CredentialCode {
            extension_id: "acme".into(),
            bundle: format!("globalThis.__nerveCredentialProvider = {provider};"),
            sha256: "0".into(),
            operations: vec![operation.into()],
        }),
        operation,
        account: json!({ "id": "a", "kind": "acme", "fields": {} }),
        secrets: BTreeMap::from([("key".to_owned(), "s3cret".to_owned())]),
        state: None,
        request: None,
        services: CredentialServices::default(),
        cancel: CancellationToken::new(),
    }
}

#[tokio::test]
async fn applies_a_signature_over_the_request() {
    let mut run = run(
        r#"{ async apply(ctx) {
            const mac = await ctx.crypto.hmac("sha256", ctx.secrets.key, ctx.request.path);
            const body = await ctx.request.body.digest("sha256");
            return { headers: { "x-sig": `${mac.length}.${body.length}` }, query: Object.fromEntries(ctx.request.query) };
        } }"#,
        "apply",
    );
    run.request = Some(
        json!({ "method": "POST", "url": "https://a.test/v1?x=%20y", "headers": {}, "bodySize": 3 }),
    );
    run.services.body = Some(Arc::new(b"abc".to_vec()));
    let value = SandboxCredentials.run(run).await.unwrap();
    assert_eq!(value["headers"]["x-sig"], "32.32");
    assert_eq!(value["query"]["x"], " y");
}

#[tokio::test]
async fn names_the_digest_algorithm_it_refuses() {
    let mut run = run(
        r#"{ async apply(ctx) { await ctx.request.body.digest("md4"); return {}; } }"#,
        "apply",
    );
    run.request = Some(json!({ "url": "https://a.test/", "bodySize": 1 }));
    run.services.body = Some(Arc::new(b"a".to_vec()));
    let error = SandboxCredentials.run(run).await.unwrap_err();
    assert!(
        error.contains("Unsupported digest algorithm md4."),
        "{error}"
    );
}

#[tokio::test]
async fn refuses_to_hand_over_a_large_streamed_body() {
    let large = Arc::new(vec![0; 20 * 1024 * 1024 + 1]);
    let read = async |streamed| {
        let mut run = run(
            r#"{ async apply(ctx) { await ctx.request.body.bytes(); return {}; } }"#,
            "apply",
        );
        run.request = Some(json!({ "url": "https://a.test/", "bodySize": large.len() }));
        run.services.body = Some(large.clone());
        run.services.streamed = streamed;
        SandboxCredentials.run(run).await
    };
    let error = read(true).await.unwrap_err();
    assert!(error.contains("larger than 20 MiB"), "{error}");
    // Only a multipart form was ever streamed; other bodies have no cap.
    // Only a multipart form was ever streamed; other bodies fail on the sandbox's memory alone.
    let error = read(false).await.unwrap_err();
    assert!(!error.contains("larger than"), "{error}");
}

#[tokio::test]
async fn refuses_services_an_operation_does_not_have() {
    let mut network = run(
        r#"{ async apply(ctx) { return { headers: { http: String(ctx.http) } }; } }"#,
        "apply",
    );
    network.request = Some(json!({ "url": "https://a.test/", "bodySize": null }));
    let value = SandboxCredentials.run(network).await.unwrap();
    assert_eq!(value["headers"]["http"], "undefined");
    let ui = run(
        r#"{ async signIn(ctx) { return ctx.ui.askText("Code?"); } }"#,
        "signIn",
    );
    let error = SandboxCredentials.run(ui).await.unwrap_err();
    assert_eq!(error, NEEDS_USER_MESSAGE);
}
