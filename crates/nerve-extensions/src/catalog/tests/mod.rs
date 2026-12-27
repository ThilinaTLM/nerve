use super::*;
use std::sync::Mutex;

/// A trust store that remembers consent by digest.
#[derive(Default)]
struct Trust(Mutex<Vec<String>>);

#[async_trait::async_trait]
impl ExtensionTrust for Trust {
    fn review(&self, _: Option<&str>, _: &str, digest: &str) -> Review {
        let trusted = self.0.lock().unwrap().iter().any(|d| d == digest);
        Review {
            state: if trusted {
                TrustState::Trusted
            } else {
                TrustState::NeedsReview
            },
            approved_grants: None,
        }
    }

    async fn trust(
        &self,
        _: Option<&str>,
        _: &str,
        _: &str,
        digest: &str,
        _: Value,
    ) -> Result<(), String> {
        self.0.lock().unwrap().push(digest.to_owned());
        Ok(())
    }

    fn project_id_of(&self, _: &Path) -> Option<String> {
        Some("p".into())
    }
}

/// An extension as `nerve-ext build` leaves it.
fn write_extension(root: &Path, id: &str) {
    let dist = root.join(id).join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    let namespace = format!(
        r#"{{ "id": "{id}", "summary": "s", "types": "", "methods": {{ "get": {{ "risk": "read", "signature": "get(): Promise<string>", "parse": true, "authorize": true, "run": true }} }} }}"#
    );
    let manifest = format!(
        r#"{{ "id": "{id}", "name": "Acme", "description": "d", "icon": "globe", "enabledByDefault": false, "settings": {{ "version": 1, "fields": {{}} }}, "namespaces": [{namespace}], "version": "1.0.0", "sdkVersion": "0.44.0" }}"#
    );
    std::fs::write(dist.join("manifest.json"), manifest).unwrap();
    let backend = format!(
        r#"globalThis.__nerveExtension = {{ id: "{id}", name: "Acme", description: "d", icon: "globe", enabledByDefault: false, settings: {{ version: 1, fields: {{}} }}, namespaces: [{{ id: "{id}", summary: "s", types: "", methods: {{ get: {{ risk: "read", signature: "get(): Promise<string>", parse: () => ({{}}), authorize: () => undefined, run: async () => "ok" }} }} }}] }};"#
    );
    std::fs::write(dist.join("backend.js"), backend).unwrap();
}

#[tokio::test]
async fn an_installed_extension_runs_only_after_consent() {
    let home = tempfile::tempdir().unwrap();
    write_extension(home.path(), "acme");
    write_extension(home.path(), "diagram");
    let catalog = Catalog::new(Some(InstalledSources {
        user_root: home.path().to_owned(),
        version: "0.44.0".into(),
        trust: Arc::new(Trust::default()),
    }))
    .unwrap();
    let composed = catalog.compose(None).await;
    let entry = |composed: &Composed, id: &str| {
        let found = composed.entries.iter().rfind(|e| e.id == id);
        serde_json::to_value(found.unwrap()).unwrap()
    };
    let pending = entry(&composed, "acme");
    assert_eq!(pending["state"], "pending_consent", "{pending}");
    assert_eq!(
        pending["consent"]["text"],
        "- Adds SDK namespace acme (operations get)"
    );
    assert_eq!(entry(&composed, "diagram")["state"], "invalid");

    let hash = pending["consent"]["contentHash"].as_str().unwrap();
    let target = ExtensionRef {
        id: "acme",
        project_dir: None,
    };
    let granted = catalog.grant_consent(target, hash).await.unwrap();
    assert_eq!(granted, "granted");
    let composed = catalog.compose(None).await;
    let enabled = entry(&composed, "acme");
    assert_eq!(enabled["state"], "enabled", "{enabled}");
    assert!(composed.extensions.iter().any(|e| e.id == "acme"));
    assert_eq!(catalog.generation(), 1);
}

#[test]
fn a_view_names_its_own_arguments_unique_sections_and_streams_only_into_text() {
    let tool = |view: Value| ToolData {
        parameters: json!({ "properties": { "query": {} } }),
        view: Some(view),
        ..ToolData::default()
    };
    let fine = json!({
        "header": { "argument": "query" },
        "sections": [{ "id": "a", "type": "text", "live": "stream" }],
    });
    assert_eq!(view_problem(&tool(fine)), None);
    for (view, expected) in [
        (
            json!({ "header": { "argument": "nope" }, "sections": [{ "id": "a" }] }),
            "unknown argument 'nope'",
        ),
        (
            json!({ "sections": [{ "id": "a" }, { "id": "a" }] }),
            "repeats section 'a'",
        ),
        (
            json!({ "sections": [{ "id": "a", "type": "links", "live": "stream" }] }),
            "live but not text or markdown",
        ),
    ] {
        let problem = view_problem(&tool(view)).unwrap_or_default();
        assert!(problem.contains(expected), "{problem}");
    }
}

/// `tests/fixtures/sdk-probe/dist` is what `nerve-ext build` writes for the integration
/// template (`packages/extension-sdk/scripts/fixture.ts`), here with the pages an extension built
/// for an earlier Nerve declares.
#[tokio::test]
async fn the_sdk_built_extension_loads_after_consent_even_with_pages() {
    let built =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/catalog/tests/fixtures/sdk-probe/dist");
    let home = tempfile::tempdir().unwrap();
    let dist = home.path().join("sdk-probe").join("dist");
    std::fs::create_dir_all(dist.join("docs")).unwrap();
    for file in ["backend.js", "docs/usage.md"] {
        std::fs::copy(built.join(file), dist.join(file)).unwrap();
    }
    let manifest = std::fs::read_to_string(built.join("manifest.json")).unwrap();
    let mut manifest: Value = serde_json::from_str(&manifest).unwrap();
    manifest["ui"] = json!({ "pages": [{
        "id": "overview", "label": "Overview", "icon": "layers",
        "entry": "ui/overview/index.html",
    }] });
    std::fs::write(dist.join("manifest.json"), manifest.to_string()).unwrap();

    let catalog = Catalog::new(Some(InstalledSources {
        user_root: home.path().to_owned(),
        version: env!("CARGO_PKG_VERSION").into(),
        trust: Arc::new(Trust::default()),
    }))
    .unwrap();
    let entry = |composed: &Composed| {
        let found = composed.entries.iter().rfind(|e| e.id == "sdk-probe");
        serde_json::to_value(found.unwrap()).unwrap()
    };
    let pending = entry(&*catalog.compose(None).await);
    assert_eq!(pending["state"], "pending_consent", "{pending}");
    let hash = pending["consent"]["contentHash"].as_str().unwrap();
    let target = ExtensionRef {
        id: "sdk-probe",
        project_dir: None,
    };
    catalog.grant_consent(target, hash).await.unwrap();
    let composed = catalog.compose(None).await;
    assert_eq!(entry(&composed)["state"], "enabled", "{}", entry(&composed));
    let loaded = composed.extensions.iter().find(|e| e.id == "sdk-probe");
    assert_eq!(loaded.unwrap().namespaces[0].id, "sdkProbe");
}
