//! The runtimes a request capture pins: the Python interpreter and the shell.

use std::path::PathBuf;

use async_trait::async_trait;
use nerve_config::ports::{
    ExecutorResources, ExecutorResourcesInput, PortResult, RuntimeResources,
};
use nerve_process::shell::{process_environment, resolve_shell_path};
use nerve_tools::exec::python::{RuntimeOptions, resolve_runtime};
use serde_json::json;

use crate::adapters::tools::python_target;

pub struct Runtimes;

#[async_trait]
impl ExecutorResources for Runtimes {
    async fn resolve(&self, input: ExecutorResourcesInput<'_>) -> PortResult<RuntimeResources> {
        let python = if input.python {
            let options = RuntimeOptions {
                cwd: PathBuf::from(input.cwd),
                manual_path: input.python_path.map(str::to_owned),
                env: process_environment(),
                home: std::env::home_dir(),
            };
            resolve_runtime(&options)
                .await
                .ok()
                .map(|runtime| python_target(&runtime))
        } else {
            None
        };
        let configured = input.shell_path.map(str::to_owned);
        let shell = tokio::task::spawn_blocking(move || resolve_shell_path(configured.as_deref()))
            .await
            .ok()
            .flatten();
        Ok(RuntimeResources {
            python,
            shell: match shell {
                Some(path) => json!({ "available": true, "path": path }),
                None => json!({ "available": false }),
            },
        })
    }
}
