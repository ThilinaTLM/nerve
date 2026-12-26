//! Decides the cases of `random-policy.mjs` (random rule sets and user, project and
//! conversation rules) with the composed source and compares with the reference.
//! `POLICY_CASES=<out>/cases.json cargo test -p nerve-server random_policy -- --ignored`

use super::*;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use nerve_config::agent::documents::Files;
use nerve_config::agent::profiles::Lookup;
use nerve_config::agent::resources::{ResourceSource, ResourceValues};
use nerve_config::agent::service::AgentService;
use nerve_config::paths::ConfigPaths;
use nerve_config::permissions::PermissionDependencies;
use nerve_config::ports::{
    ConversationFacts, ConversationRef, ModelChoice, PortResult as ConfigPortResult, ProjectLookup,
    ProjectRef,
};
use nerve_config::project::ProjectMigration;
use nerve_config::trust::TrustStore;
use nerve_config::{ConfigError, Fence};
use nerve_contracts::{ModelSelection, ThinkingLevel};
use nerve_extensions::catalog::Catalog as Extensions;
use nerve_extensions::host::namespaces;
use nerve_extensions::quick::Registry;
use nerve_extensions::runtime::handlers;
use nerve_extensions::{RegistrySource, Scanner};
use nerve_storage::db::Db;
use nerve_tools::catalog::Catalog;
use nerve_tools::compat_js::{CompatBundle, HtmlHost, PolicyHost};
use serde_json::{Value, json};

use super::super::facts::CatalogTools;
use super::super::policy::ToolsPolicy;

struct World {
    project: PathBuf,
    child: bool,
}

impl ProjectLookup for World {
    fn project(&self, id: &str) -> Option<ProjectRef> {
        (id == "p").then(|| ProjectRef {
            id: id.into(),
            directory: self.project.to_string_lossy().into_owned(),
        })
    }
    fn projects(&self) -> Vec<ProjectRef> {
        self.project("p").into_iter().collect()
    }
    fn generation(&self) -> u64 {
        0
    }
}

#[async_trait]
impl ConversationFacts for World {
    async fn conversation(&self, _: &str) -> ConfigPortResult<Option<ConversationRef>> {
        Ok(Some(ConversationRef {
            project_id: "p".into(),
            parent_id: self.child.then(|| "parent".into()),
        }))
    }
    fn working_directory(&self, _: &str) -> Option<String> {
        Some(self.project.to_string_lossy().into_owned())
    }
    async fn children(&self, _: &str) -> ConfigPortResult<Vec<String>> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl ResourceSource for World {
    async fn prepare(&self, _: &str) -> nerve_config::Result<()> {
        Ok(())
    }
    fn capture(&self, _: Option<&str>) -> (ResourceValues, Fence) {
        let values = ResourceValues {
            models: Arc::new(vec![ModelChoice {
                selection: ModelSelection {
                    provider: "x".into(),
                    model_id: "m".into(),
                },
                thinking_levels: vec![ThinkingLevel::Off],
            }]),
            ..ResourceValues::default()
        };
        (values, Fence::new())
    }
}

/// The built-in extensions' namespaces.
struct BuiltIns(Arc<Registry>);

#[async_trait]
impl RegistrySource for BuiltIns {
    async fn registry(&self, _: &Path) -> Result<Arc<Registry>, String> {
        Ok(self.0.clone())
    }
}

/// Whole numbers as integers: contract numbers serialize as floats.
fn canonical(value: Value) -> Value {
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(float) if float.fract() == 0.0 => Value::from(float as i64),
            _ => Value::Number(number),
        },
        Value::Array(items) => items.into_iter().map(canonical).collect(),
        Value::Object(map) => map
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key, canonical(value)))
            .collect(),
        other => other,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the cases random-policy.mjs writes with the reference"]
async fn decides_random_rules_as_the_reference() {
    let path = std::env::var("POLICY_CASES").expect("POLICY_CASES");
    let cases: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    let bundle = CompatBundle::load(&assets).unwrap();
    let host = PolicyHost::start(bundle.clone()).unwrap();
    let catalog = Catalog::new().unwrap();
    catalog
        .register(nerve_extensions::host::quick_script_definition().unwrap())
        .unwrap();
    let catalog = Arc::new(catalog);
    let extensions = Extensions::new(None).unwrap();
    let composed = extensions.compose(None).await.extensions.clone();
    let runtime = nerve_extensions::runtime::RuntimeServices {
        files: Default::default(),
        libraries: host.clone(),
        web: nerve_extensions::runtime::WebServices {
            guard: Default::default(),
            network: Default::default(),
            html: HtmlHost::new(bundle),
            allow_private_network: false,
        },
    };
    let limits = composed.iter().flat_map(|e| e.limits.clone()).collect();
    let registry = Registry::new(handlers(runtime), namespaces(&composed), limits).unwrap();
    let registry = Arc::new(BuiltIns(Arc::new(registry)));

    let scratch = tempfile::tempdir().unwrap();
    let (mut checked, mut different) = (0usize, Vec::new());
    for (number, case) in cases.iter().enumerate() {
        let root = PathBuf::from(case["root"].as_str().unwrap());
        let home = root.join("home");
        let project = root.join("project");
        let database = scratch.path().join(format!("{number}.sqlite"));
        let db = Db::open(database, Arc::new(|_| {})).unwrap();
        let directory = project.to_string_lossy().into_owned();
        db.call(move |session| {
            session.conn().execute(
                "INSERT INTO project (id, name, directory, created_at, updated_at) \
                 VALUES ('p', 'p', ?, 'x', 'x')",
                [directory],
            )?;
            Ok::<_, ConfigError>(())
        })
        .await
        .unwrap();
        let trust = TrustStore::load(db).await.unwrap();
        for decision in case["trust"].as_array().unwrap() {
            let decision = serde_json::from_value(decision.clone()).unwrap();
            trust.decide(decision, None).await.unwrap();
        }
        let world = Arc::new(World {
            project: project.clone(),
            child: case["child"] == true,
        });
        let files = Files {
            paths: ConfigPaths {
                user_home: root.join("user"),
                ..ConfigPaths::new(&home)
            },
            projects: world.clone(),
            migrations: ProjectMigration::new(&home, Some(trust.clone())),
            trust,
        };
        // Only the permission source sees a sub-agent: the settings document is a lead's.
        let lead = Arc::new(World {
            project: project.clone(),
            child: false,
        });
        let agents = AgentService::new(files.clone(), lead.clone(), lead);
        let lookup = agents.lead_profile("coding", "p").await.unwrap();
        let definition = lookup.definition().unwrap().clone();
        let digest = match &lookup {
            Lookup::Available { digest, .. } => digest.clone(),
            Lookup::Unavailable { .. } => String::new(),
        };
        let document = json!({
            "schemaVersion": 1,
            "revision": 1,
            "appliedProfile": {
                "name": "coding",
                "source": "builtin",
                "sourceDigest": digest,
                "instructions": definition["instructions"],
                "recommendations": definition.get("recommendations").cloned().unwrap_or(json!({})),
                "requirements": definition.get("requirements").cloned().unwrap_or(json!({})),
            },
            "overrides": {
                "model": { "provider": "x", "modelId": "m" },
                "permissionRuleSetId": case["selected"],
            },
        });
        let agent = files
            .paths
            .conversation_config_dir("c")
            .unwrap()
            .join("agent.json");
        std::fs::write(agent, document.to_string()).unwrap();
        let source = PermissionSource::new(PermissionDependencies {
            files,
            agents,
            conversations: world,
            engine: Arc::new(ToolsPolicy {
                catalog: catalog.clone(),
                host: host.clone(),
            }),
            scanner: Arc::new(Scanner(registry.clone())),
            tools: Arc::new(CatalogTools(catalog.clone())),
            request_generations: Arc::new(|_| None),
        });
        for call in case["calls"].as_array().unwrap() {
            checked += 1;
            let target = if call["nested"] == true {
                json!({ "kind": "quick_script_nested" })
            } else {
                json!({})
            };
            let prepared = source
                .prepare(AdmissionRequest {
                    tool_call_id: "call".into(),
                    conversation_id: "c".into(),
                    tool_name: call["toolName"].as_str().unwrap().into(),
                    args: call["args"].clone(),
                    cwd: project.to_string_lossy().into_owned(),
                    target,
                    capture_id: None,
                })
                .await;
            let actual = match prepared.map(|admission| admission.check()) {
                Err(error) => json!({ "kind": "error", "message": error.to_string() }),
                Ok(Decision::Stale) => json!({ "kind": "stale" }),
                Ok(Decision::Blocked(blocked)) => json!({
                    "kind": "blocked",
                    "diagnostics": blocked
                        .diagnostics
                        .iter()
                        .map(|d| json!([d.code, d.path]))
                        .collect::<Vec<_>>(),
                }),
                Ok(Decision::Policy { supervision, .. }) => {
                    json!({ "kind": "policy", "supervision": *supervision })
                }
            };
            let (actual, expected) = (canonical(actual), canonical(call["expected"].clone()));
            if actual != expected {
                different.push(json!({
                    "root": case["root"],
                    "selected": case["selected"],
                    "child": case["child"],
                    "call": call["toolName"],
                    "args": call["args"],
                    "expected": expected,
                    "actual": actual,
                }));
            }
        }
    }
    println!("{checked} cases, {} differ", different.len());
    for difference in different.iter().take(10) {
        println!("{difference}");
    }
    std::fs::write(
        "/tmp/nerve-07-random-differences.json",
        serde_json::to_vec(&different).unwrap(),
    )
    .unwrap();
    assert!(different.is_empty());
}
