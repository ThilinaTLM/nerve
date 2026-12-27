mod discovery;
mod executor;

use super::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What the old server answers for its built-in registry (recorded before it was removed).
pub(super) fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/registry.json")).unwrap()
}

struct NoDocs;

impl LibrarySources for NoDocs {
    fn source(&self, file: &str) -> Result<String, String> {
        Err(format!("no {file}"))
    }
}

pub(super) fn libraries() -> Arc<dyn LibrarySources> {
    Arc::new(NoDocs)
}

pub(super) struct Stub;

#[async_trait::async_trait]
impl Handler for Stub {
    async fn prepare(&self, _: Vec<Value>, _: &Arc<RunEnv>) -> Result<PreparedCall, SdkError> {
        Err(SdkError::argument("stub"))
    }
}

/// The built-in registry, with the extensions' namespaces from the fixture.
pub(super) fn builtin_registry() -> Arc<Registry> {
    let fixture = fixture();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let namespaces = fixture["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let id = text(&n["id"]);
            let mut namespace: Namespace = serde_json::from_value({
                let mut n = n.clone();
                n.as_object_mut().unwrap().remove("extension");
                n
            })
            .unwrap();
            for topic in &mut namespace.docs {
                topic.text = text(&n["docTexts"][&topic.file]);
            }
            namespace.methods = n["methods"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    let spec: MethodSpec = serde_json::from_value(m.clone()).unwrap();
                    SdkMethod::new(&id, spec, Arc::new(Stub))
                })
                .collect();
            namespace.extension = Some(ExtensionNamespace {
                id: text(&n["owner"]),
                name: text(&n["extension"]),
                source: None,
            });
            namespace
        })
        .collect();
    let limits: BTreeMap<String, u64> = serde_json::from_value(fixture["limits"].clone()).unwrap();
    Arc::new(Registry::new(|_| None, namespaces, limits).unwrap())
}
