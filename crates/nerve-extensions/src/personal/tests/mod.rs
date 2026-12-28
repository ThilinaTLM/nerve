use super::*;
use crate::catalog::{Catalog, ExtensionTrust, InstalledSources, Review};
use crate::host::{
    Deltas, ExtensionError, ExtensionModels, ImageRequest, ImageResponse, Selection,
};
use async_trait::async_trait;
use nerve_config::ports::{ExtensionCatalog as _, ExtensionRef};
use nerve_contracts::{ExtensionPanelView, PanelEventKind, TrustState};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const REPHRASE: &str = r#"// Fixes the grammar of a text.
import { labels } from "./labels.ts";
type State = { text: string; tone: string; result: string; busy: boolean };
export default (nerve: any) => {
  nerve.panel("main", {
    title: "Rephrase",
    icon: "sparkles",
    state: { text: "", tone: "keep", result: "", busy: false },
    render: (ui: any, s: State) =>
      ui.column([
        ui.textarea({ bind: "text", lines: 8 }),
        ui.segmented({ bind: "tone", options: labels }),
        s.busy && ui.spinner(),
        ui.button({ label: "Go", disabled: !s.text, busy: s.busy, onClick: go }),
        s.result && ui.markdown(s.result),
      ]),
  });
  async function go(s: State) {
    if (s.text === "throw") throw new Error("no luck");
    if (s.text === "loop") for (;;) {}
    s.busy = true;
    s.result = await nerve.model.complete({ system: s.tone, prompt: s.text });
    s.busy = false;
  }
};
"#;
const LABELS: &str = r#"export const labels = { keep: "Keep", formal: "Formal" };"#;

/// Trusts one digest per folder.
#[derive(Default)]
struct Trust(Mutex<std::collections::HashMap<String, String>>);

#[async_trait]
impl ExtensionTrust for Trust {
    fn review(&self, _: Option<&str>, folder: &str, digest: &str) -> Review {
        let trusted = self.0.lock().unwrap().get(folder).cloned();
        Review {
            state: match trusted.as_deref() == Some(digest) {
                true => TrustState::Trusted,
                false => TrustState::NeedsReview,
            },
            approved_grants: None,
        }
    }
    async fn trust(
        &self,
        _: Option<&str>,
        folder: &str,
        _: &str,
        digest: &str,
        _: Value,
    ) -> Result<(), String> {
        self.0.lock().unwrap().insert(folder.into(), digest.into());
        Ok(())
    }
    fn project_id_of(&self, _: &Path) -> Option<String> {
        None
    }
}

/// Answers once it is let through.
struct Model(Arc<Notify>);

#[async_trait]
impl ExtensionModels for Model {
    async fn generate_image(
        &self,
        _: ImageRequest,
        _: &CancellationToken,
    ) -> Result<ImageResponse, ExtensionError> {
        unreachable!()
    }
    async fn image_ready(&self, _: &Selection) -> bool {
        false
    }
    async fn explain_image(
        &self,
        _: Selection,
        _: Vec<u8>,
        _: Option<String>,
        _: Deltas,
        _: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        unreachable!()
    }
    async fn vision_ready(&self, _: &Selection) -> bool {
        false
    }
    async fn complete_text(
        &self,
        model: Selection,
        system: Option<String>,
        prompt: String,
        _: Option<u64>,
        _: Deltas,
        _: &CancellationToken,
    ) -> Result<Value, ExtensionError> {
        self.0.notified().await;
        let system = system.unwrap_or_default();
        Ok(json!({ "text": format!("{}:{system}:{prompt}", model.model_id) }))
    }
    async fn text_ready(&self, _: &Selection) -> bool {
        true
    }
    async fn default_model(&self) -> Option<Value> {
        Some(json!({ "provider": "p", "modelId": "m", "reasoningLevel": "off" }))
    }
}

struct Ports {
    project: PathBuf,
    on: Mutex<HashSet<String>>,
    model: Arc<Notify>,
    revisions: tokio::sync::mpsc::UnboundedSender<u64>,
}

#[async_trait]
impl PanelPorts for Ports {
    async fn scope(&self, _: &str) -> Result<PanelScope, String> {
        Ok(PanelScope {
            directory: self.project.clone(),
            enabled: self.on.lock().unwrap().clone(),
            models: Some(Arc::new(Model(self.model.clone()))),
        })
    }
    fn changed(&self, _: &str, _: &str, _: &str, revision: u64) {
        let _ = self.revisions.send(revision);
    }
}

use std::path::PathBuf;

struct Fixture {
    home: tempfile::TempDir,
    catalog: Arc<Catalog>,
    panels: Panels,
    ports: Arc<Ports>,
    revisions: tokio::sync::mpsc::UnboundedReceiver<u64>,
}

impl Fixture {
    async fn new(files: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("extensions/rephrase");
        std::fs::create_dir_all(&folder).unwrap();
        for (path, content) in files {
            std::fs::write(folder.join(path), content).unwrap();
        }
        let sources = InstalledSources {
            user_root: home.path().join("extensions"),
            version: "0.45.0".into(),
            trust: Arc::new(Trust::default()),
        };
        let catalog = Arc::new(Catalog::new(Some(sources)).unwrap());
        let (sender, revisions) = tokio::sync::mpsc::unbounded_channel();
        let ports = Arc::new(Ports {
            project: home.path().join("project"),
            on: Mutex::new(["rephrase".to_owned()].into()),
            model: Arc::default(),
            revisions: sender,
        });
        let panels = Panels::new(catalog.clone(), ports.clone());
        Self {
            home,
            catalog,
            panels,
            ports,
            revisions,
        }
    }

    async fn state(&self) -> Value {
        self.catalog.reload_all();
        let composed = self.catalog.compose(Some(&self.ports.project)).await;
        let entry = composed
            .entries
            .iter()
            .map(|e| serde_json::to_value(e).unwrap());
        entry.into_iter().find(|e| e["id"] == "rephrase").unwrap()
    }

    async fn approve(&self) {
        let folder = self.home.path().join("extensions/rephrase");
        let hash = crate::catalog::hash_content(&folder);
        let target = ExtensionRef {
            id: "rephrase",
            project_dir: None,
        };
        let granted = self.catalog.grant_consent(target, &hash).await.unwrap();
        assert_eq!(granted, "granted");
    }

    async fn get(&self) -> ExtensionPanelView {
        self.panels.get("prj", "rephrase", "main").await.unwrap()
    }

    async fn event(&self, key: &str, event: PanelEventKind, values: Value) -> ExtensionPanelView {
        let values = values.as_object().unwrap();
        self.panels
            .event("prj", "rephrase", "main", key, event, values)
            .await
            .unwrap()
    }
}

fn tree(view: &ExtensionPanelView) -> Value {
    serde_json::to_value(view.tree.as_ref().unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_handler_runs_on_after_its_answer() {
    let mut f = Fixture::new(&[("index.ts", REPHRASE), ("labels.ts", LABELS)]).await;
    f.approve().await;
    let listed = f.panels.list("prj").await.unwrap();
    assert_eq!(listed[0].1.title, "Rephrase");
    let first = f.get().await;
    assert_eq!(tree(&first)["children"][2]["disabled"], true);

    // Typing alone enables the button.
    let typed = f
        .event("0/0", PanelEventKind::Change, json!({ "text": "helo" }))
        .await;
    assert!(typed.revision > first.revision);
    let button = tree(&typed)["children"][2].clone();
    assert_eq!(
        (&button["key"], &button["disabled"]),
        (&json!("0/3"), &json!(false))
    );

    let click = f
        .event("0/3", PanelEventKind::Click, json!({ "tone": "formal" }))
        .await;
    assert_eq!(tree(&click)["children"][2]["type"], "spinner");
    f.ports.model.notify_one();
    let done = loop {
        let revision = tokio::time::timeout(Duration::from_secs(5), f.revisions.recv());
        if revision.await.unwrap().unwrap() > click.revision {
            break f.get().await;
        }
    };
    let children = tree(&done)["children"].clone();
    assert_eq!(children[3]["text"], "m:formal:helo");
    assert_eq!(children[2]["key"], "0/3", "the button keeps its key");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_model_answers_instead_of_the_default() {
    const SOURCE: &str = r#"export default (nerve) => {
  nerve.panel("main", {
    title: "T",
    state: { model: null, result: "" },
    render: (ui, s) => ui.column([
      ui.model({ bind: "model", models: "all" }),
      ui.button({ label: "Go", onClick: go }),
      ui.text(s.result),
    ]),
  });
  async function go(s) {
    s.result = await nerve.model.complete({ prompt: "p", model: s.model });
  }
};"#;
    let mut f = Fixture::new(&[("index.ts", SOURCE)]).await;
    f.approve().await;
    let picker = tree(&f.get().await)["children"][0].clone();
    assert_eq!(
        picker,
        json!({ "type": "model", "key": "0/0", "bind": "model", "models": "all" })
    );
    let chosen = json!({ "provider": "q", "modelId": "other", "reasoningLevel": "high" });
    for (value, expected) in [(chosen, "other::p"), (Value::Null, "m::p")] {
        let values = json!({ "model": value });
        let shown = f.event("0/1", PanelEventKind::Click, values).await;
        let picked = tree(&shown)["children"][0].clone();
        assert_eq!(picked["value"], value);
        f.ports.model.notify_one();
        while tree(&f.get().await)["children"][2]["text"] != expected {
            let next = tokio::time::timeout(Duration::from_secs(5), f.revisions.recv());
            next.await.unwrap().unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_handler_is_shown_until_the_next_one() {
    let mut f = Fixture::new(&[("index.ts", REPHRASE), ("labels.ts", LABELS)]).await;
    f.approve().await;
    f.get().await;
    f.event("0/3", PanelEventKind::Click, json!({ "text": "throw" }))
        .await;
    while f.get().await.error.is_none() {
        let next = tokio::time::timeout(Duration::from_secs(5), f.revisions.recv());
        next.await.unwrap().unwrap();
    }
    assert_eq!(
        f.get().await.error.as_deref(),
        Some("no luck (index.ts:19)")
    );
    let next = f
        .event("0/3", PanelEventKind::Click, json!({ "text": "a" }))
        .await;
    assert_eq!(next.error, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn endless_code_is_stopped_and_starts_again() {
    let f = Fixture::new(&[("index.ts", REPHRASE), ("labels.ts", LABELS)]).await;
    f.approve().await;
    let stuck = f
        .event("0/3", PanelEventKind::Click, json!({ "text": "loop" }))
        .await;
    assert!(stuck.error.is_some());
    assert_eq!(tree(&f.get().await)["children"][0]["value"], "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_file_waits_for_approval() {
    let f = Fixture::new(&[("index.ts", REPHRASE), ("labels.ts", LABELS)]).await;
    let waiting = f.state().await;
    assert_eq!(waiting["state"], "pending_consent");
    assert_eq!(waiting["description"], "Fixes the grammar of a text.");
    assert!(f.panels.list("prj").await.unwrap().is_empty());
    f.approve().await;
    f.get().await;

    let labels = f.home.path().join("extensions/rephrase/labels.ts");
    std::fs::write(labels, "export const labels = { keep: 'Other' };").unwrap();
    assert_eq!(f.state().await["state"], "pending_consent");
    assert!(f.panels.get("prj", "rephrase", "main").await.is_err());
    f.approve().await;
    let options = tree(&f.get().await)["children"][1]["options"].clone();
    assert_eq!(options, json!([{ "value": "keep", "label": "Other" }]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_switched_off_extension_has_no_panels() {
    let f = Fixture::new(&[("index.ts", REPHRASE), ("labels.ts", LABELS)]).await;
    f.approve().await;
    f.get().await;
    f.ports.on.lock().unwrap().clear();
    assert!(f.panels.list("prj").await.unwrap().is_empty());
    assert!(f.panels.get("prj", "rephrase", "main").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn mistakes_name_their_place() {
    let panel = |render: &str| {
        format!(
            "export default (nerve) => {{\n  nerve.panel('main', {{ title: 'T', state: {{ a: '' }},\n    render: (ui, s) => {render},\n  }});\n}};"
        )
    };
    for (source, expected) in [
        ("const a = 1;\nenum B { C }".to_owned(), "index.ts:2"),
        (
            "export default (nerve) => {\n  nerve.nothing();\n};".into(),
            "index.ts:2",
        ),
        (
            "import x from 'zod';\nexport default x;".into(),
            "packages cannot be imported",
        ),
        ("export const a = 1;".into(), "must export a function"),
        (
            "export default (nerve) => {\n  let = ;\n}".into(),
            "index.ts:2",
        ),
    ] {
        let f = Fixture::new(&[("index.ts", &source)]).await;
        // What cannot be read is refused before the user is asked.
        if f.state().await["state"] == "pending_consent" {
            f.approve().await;
        }
        let state = f.state().await;
        let message = state["diagnostics"][0]["message"]
            .as_str()
            .unwrap_or_default();
        assert_eq!(state["state"], "invalid", "{source}");
        assert!(message.contains(expected), "{expected}: {message}");
    }
    for (render, expected) in [
        (
            "ui.input({ bind: 'b' })",
            "bind must name a key of the panel's state (a).",
        ),
        (
            "ui.button({ label: 'x', onPress: () => 1 })",
            "ui.button has no onPress. It takes onClick.",
        ),
        ("ui.button({ label: 'x', colour: 'red' })", "colour"),
        (
            "ui.model({ bind: 'a' })",
            "ui.model: state.a must be null, for Nerve's default model",
        ),
        ("s.b.c", "index.ts:3"),
    ] {
        let source = panel(render);
        let f = Fixture::new(&[("index.ts", &source)]).await;
        f.approve().await;
        let error = f.get().await.error.unwrap_or_default();
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

/// The declarations the `configure-nerve` skill gives the model.
#[tokio::test(flavor = "multi_thread")]
async fn the_skill_declares_every_component() {
    let source = r#"export default (nerve) => {
  nerve.panel("main", { title: "T", render: (ui) => ui.text(Object.keys(ui).join(" ")) });
};"#;
    let f = Fixture::new(&[("index.ts", source)]).await;
    f.approve().await;
    let shown = tree(&f.get().await)["text"].clone();
    let skill = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/skills/configure-nerve/reference/extensions/panel-api.d.ts");
    let declared = std::fs::read_to_string(skill).unwrap();
    let ui = declared.split("export interface Ui {").nth(1).unwrap();
    for name in shown.as_str().unwrap().split(' ') {
        assert!(ui.contains(&format!("\n  {name}(")), "{name}");
    }
}

/// The example of the skill is what a model copies.
#[tokio::test(flavor = "multi_thread")]
async fn the_example_of_the_skill_runs() {
    let skill = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/skills/configure-nerve/reference/extensions/panels.md");
    let guide = std::fs::read_to_string(skill).unwrap();
    let example = guide.split("## Example").nth(1).unwrap();
    let example = example.split("```ts\n").nth(1).unwrap();
    let example = example.split("```").next().unwrap();
    let mut f = Fixture::new(&[("index.ts", example)]).await;
    f.approve().await;
    let values = json!({ "notes": "n" });
    f.event("0/3", PanelEventKind::Click, values).await;
    f.ports.model.notify_one();
    let system = "Write a short status update from the user's notes. Return only the update.";
    while tree(&f.get().await)["children"][5]["text"] != format!("m:{system}:n") {
        let next = tokio::time::timeout(Duration::from_secs(5), f.revisions.recv());
        next.await.unwrap().unwrap();
    }
}
