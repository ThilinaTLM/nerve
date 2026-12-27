//! The permission engine's view of a script: `nerve-config`'s [`ScriptScanner`].

use crate::quick::{Registry, Scan};
use crate::script::classify_arguments;
use async_trait::async_trait;
use nerve_config::ports::{PortError, PortResult, ScriptCall, ScriptScan, ScriptScanner};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// The SDK registry of a project, as the extension catalog has it loaded.
#[async_trait]
pub trait RegistrySource: Send + Sync {
    async fn registry(&self, project_dir: &Path) -> Result<Arc<Registry>, String>;
}

pub struct Scanner(pub Arc<dyn RegistrySource>);

fn owner(registry: &Registry, namespace: &str) -> Option<String> {
    Some(
        registry
            .namespace(namespace)?
            .extension
            .as_ref()?
            .id
            .clone(),
    )
}

/// A risk in the shared schema's type, which spells it the same.
fn converted<T: DeserializeOwned>(value: impl Serialize) -> PortResult<T> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|error| PortError(error.to_string()))
}

#[async_trait]
impl ScriptScanner for Scanner {
    async fn scan(&self, args: &Value, project_dir: &Path) -> PortResult<ScriptScan> {
        let registry = self.0.registry(project_dir).await.map_err(PortError)?;
        let scan = Scan {
            registry: registry.clone(),
            cwd: project_dir.to_path_buf(),
        };
        let found = classify_arguments(args, &scan).await;
        let calls = found
            .calls
            .into_iter()
            .map(|call| {
                let namespace = call.operation.split('.').next().unwrap_or_default();
                Ok(ScriptCall {
                    extension_id: owner(&registry, namespace),
                    risk: converted(call.risk)?,
                    operation: call.operation,
                    targets: call.targets,
                })
            })
            .collect::<PortResult<_>>()?;
        Ok(ScriptScan {
            risk: converted(found.risk)?,
            admissible: found.admissible,
            operations: found.operations,
            calls,
        })
    }

    async fn extension_of(&self, namespace: &str, project_dir: &Path) -> Option<String> {
        let registry = self.0.registry(project_dir).await.ok()?;
        owner(&registry, namespace)
    }
}

#[cfg(test)]
#[path = "tests/scanner.rs"]
mod tests;
