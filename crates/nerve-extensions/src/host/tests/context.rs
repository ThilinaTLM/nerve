//! The reference's `runtime.test.ts`: what `ctx.authorize`, `ctx.models` and
//! `ctx.artifacts` allow.

use super::*;
use crate::host::store::ExtensionStore;
use crate::host::{
    AccountSelection, Application, ApplyInput, CredentialState, Deltas, ExtensionAccounts,
    ExtensionModels, ImageRequest, ImageResponse, Selection,
};
use crate::quick::{NestedAuthorizer, NestedRequest, Registry, RunHost};
use crate::runtime::ports::RunPorts;
use async_trait::async_trait;
use nerve_contracts::AccountKind;
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_tools::compat_js::{CompatBundle, HtmlHost};
use std::collections::BTreeMap;
use std::path::Path;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Approvals(Mutex<Vec<String>>);

#[async_trait]
impl NestedAuthorizer for Approvals {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError> {
        if let NestedRequest::Operation { operation, .. } = request {
            self.0.lock().unwrap().push(operation);
        }
        Ok(())
    }
}

struct NoAccounts;

#[async_trait]
impl ExtensionAccounts for NoAccounts {
    async fn get(&self, _: &str, _: &str, _: AccountSelection<'_>) -> Option<Value> {
        None
    }
    async fn state(&self, _: &str, _: &str) -> CredentialState {
        CredentialState::NeedsSignIn
    }
    async fn problem(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    async fn apply(&self, _: &str, _: &str, _: ApplyInput) -> Result<Application, ExtensionError> {
        Ok(Application::Unreachable)
    }
    async fn refresh_after_rejection(&self, _: &str, _: &str, _: i64) -> bool {
        false
    }
    fn platform_kinds(&self, _: &str) -> Vec<AccountKind> {
        Vec::new()
    }
}

/// Answers a completion with the model it was asked for.
struct Models;

#[async_trait]
impl ExtensionModels for Models {
    async fn generate_image(
        &self,
        _: ImageRequest,
        _: &CancellationToken,
    ) -> Result<ImageResponse, ExtensionError> {
        Err(ExtensionError::plain("not used"))
    }
    async fn image_ready(&self, _: &Selection) -> bool {
        true
    }
    async fn explain_image(
        &self,
        _: Selection,
        _: Vec<u8>,
        _: Option<String>,
        _: Deltas,
        _: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        Err(ExtensionError::plain("not used"))
    }
    async fn vision_ready(&self, _: &Selection) -> bool {
        true
    }
    async fn complete_text(
        &self,
        model: Selection,
        _: Option<String>,
        _: String,
        _: Option<u64>,
        _: Deltas,
        _: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        Ok(json!({ "model": model.model_id }))
    }
    async fn text_ready(&self, _: &Selection) -> bool {
        true
    }
    async fn default_model(&self) -> Option<Value> {
        Some(json!({ "provider": "d", "modelId": "default" }))
    }
}

fn context(approvals: Arc<Approvals>) -> Context {
    context_in(approvals, None)
}

fn context_in(approvals: Arc<Approvals>, conversation: Option<&Path>) -> Context {
    let data = json!({
        "id": "demo",
        "name": "Demo",
        "description": "Demo",
        "settings": { "fields": {
            "summaryModel": { "type": "model", "label": "Model" },
            "image": { "type": "imageModel", "label": "Image" },
        } },
        "permissions": { "models": ["text"] },
    });
    let extension =
        Extension::from_data(&data.to_string(), "user", "".into(), BTreeMap::new()).unwrap();
    let settings = json!({
        "summaryModel": { "provider": "p", "modelId": "m" },
        "image": { "provider": "openai-codex", "modelId": "gpt-image" },
    });
    let settings = settings.as_object().cloned().unwrap();
    let mut run_ports = RunPorts::default();
    run_ports.set_authorizer(approvals);
    let registry = Registry::new(|_| None, Vec::new(), BTreeMap::new()).unwrap();
    let env = RunEnv::new(
        RunHost {
            cwd: "/tmp".into(),
            conversation_dir: conversation.map(Path::to_path_buf),
            availability: BTreeMap::new(),
            ports: run_ports,
        },
        Arc::new(registry),
        CancellationToken::new(),
    );
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    Context {
        extension: Arc::new(extension),
        ports: HostPorts {
            settings: Arc::new(move |_| settings.clone()),
            accounts: Arc::new(NoAccounts),
            models: Some(Arc::new(Models)),
            store: None,
        },
        env,
        web: WebServices {
            guard: UrlGuard::default(),
            network: NetworkSettings::default(),
            html: HtmlHost::new(CompatBundle::load(&assets).unwrap()),
            allow_private_network: false,
        },
        progress: Arc::new(|_, _| true),
        authorized_reads: Arc::default(),
    }
}

fn call(risk: MethodRisk) -> CallName {
    CallName {
        name: "demo.items.update".into(),
        risk,
    }
}

async fn serve(
    context: &Context,
    method: &str,
    argument: Value,
    call: Option<&CallName>,
) -> Result<Value, ExtensionError> {
    context.serve(method, &[argument], call).await
}

#[tokio::test]
async fn authorize_stays_within_the_declared_risk_and_needs_a_method_call() {
    let approvals = Arc::new(Approvals::default());
    let context = context(approvals.clone());
    let check = |risk: &str| json!({ "operation": "demo.items.delete", "risk": risk });
    let write = call(MethodRisk::ExternalWrite);
    serve(&context, "authorize", check("external_read"), Some(&write))
        .await
        .unwrap();
    let read = call(MethodRisk::ExternalRead);
    let error = serve(&context, "authorize", check("destructive"), Some(&read))
        .await
        .unwrap_err();
    assert!(error.message.contains("declares risk"), "{}", error.message);
    let error = serve(&context, "authorize", check("read"), None)
        .await
        .unwrap_err();
    assert!(
        error.message.contains("inside a method call"),
        "{}",
        error.message
    );
    assert_eq!(*approvals.0.lock().unwrap(), ["demo.items.delete"]);
}

#[tokio::test]
async fn only_the_models_the_user_chose_and_the_declared_services_answer() {
    let context = context(Arc::default());
    let complete = |provider: &str, model: &str| json!({ "model": { "provider": provider, "modelId": model }, "prompt": "hi" });
    for (provider, model) in [("p", "m"), ("d", "default")] {
        let answer = serve(
            &context,
            "models.text.complete",
            complete(provider, model),
            None,
        );
        assert_eq!(answer.await.unwrap()["model"], model);
    }
    // An `imageModel` value is not a chat model choice.
    for (provider, model) in [("p", "other"), ("openai-codex", "gpt-image")] {
        let answer = serve(
            &context,
            "models.text.complete",
            complete(provider, model),
            None,
        );
        assert!(answer.await.is_err(), "{provider}/{model}");
    }
    let vision = serve(&context, "models.vision.explain", complete("p", "m"), None);
    let error = vision.await.unwrap_err();
    assert!(error.message.contains("not available"), "{}", error.message);
}

#[tokio::test]
async fn a_stored_value_has_to_be_given() {
    let dir = tempfile::tempdir().unwrap();
    let mut context = context(Arc::default());
    let store = ExtensionStore::new(dir.path().to_path_buf(), |_| true);
    context.ports.store = Some((Arc::new(store), "proj_a".into()));
    // The runtime leaves a value JSON cannot hold out of the call.
    let error = serve(&context, "store.set", json!("key"), None)
        .await
        .unwrap_err();
    assert_eq!(error.message, "The value is not JSON.");
    context
        .serve("store.set", &[json!("key"), Value::Null], None)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_workspace_file_is_read_only_after_its_check_and_the_store_needs_a_project() {
    let context = context(Arc::default());
    let error = serve(&context, "artifacts.read", json!("notes.txt"), None)
        .await
        .unwrap_err();
    assert!(
        error.message.contains("not authorized"),
        "{}",
        error.message
    );
    let error = serve(&context, "store.get", json!("key"), None)
        .await
        .unwrap_err();
    assert_eq!(error.message, "No project is open.");
}

#[tokio::test]
async fn file_handles_stream_up_to_100_mb_and_read_up_to_20() {
    let conversation = tempfile::tempdir().unwrap();
    let folder = conversation.path().join("quick-script");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, megabytes) in [("mid.bin", 60), ("huge.bin", 101)] {
        let file = std::fs::File::create(folder.join(name)).unwrap();
        file.set_len(megabytes * 1024 * 1024).unwrap();
    }
    let context = context_in(Arc::default(), Some(conversation.path()));
    let info = serve(&context, "artifacts.info", json!("artifact:mid.bin"), None)
        .await
        .unwrap();
    assert_eq!(info["bytes"], 60 * 1024 * 1024);
    for (method, handle, limit) in [
        ("artifacts.read", "artifact:mid.bin", "the limit is 20.0 MB"),
        (
            "artifacts.info",
            "artifact:huge.bin",
            "the limit is 100.0 MB",
        ),
    ] {
        let error = serve(&context, method, json!(handle), None)
            .await
            .unwrap_err();
        assert!(error.message.contains(limit), "{}", error.message);
    }
}
