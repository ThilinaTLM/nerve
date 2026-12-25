//! The engine's `ToolHost` over `nerve-tools` (area 07). The skeleton runs
//! `read` only.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_core::ports::{
    Dispatch, HostCall, PortError, PortResult, Prepared, ToolHost, ToolOutcome, ToolSpec,
};
use nerve_tools::catalog::ToolDefinition;
use nerve_tools::compat_js::PolicyHost;
use nerve_tools::exec::{FileContext, FileQueue};
use serde_json::{Value, json};

fn failed(error: impl std::fmt::Display) -> PortError {
    PortError::new(error.to_string())
}

pub fn spec(definition: &ToolDefinition) -> ToolSpec {
    ToolSpec {
        name: definition.name.clone(),
        label: definition.label.clone(),
        description: definition.description.clone(),
        parameters: serde_json::from_str(definition.parameters.get()).unwrap_or_default(),
    }
}

pub struct ReadHost {
    pub files: Arc<FileQueue>,
    pub libraries: PolicyHost,
}

struct Read(FileContext, Value);

#[async_trait]
impl Dispatch for Read {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        let result = nerve_tools::exec::read::read(&self.0, &self.1)
            .await
            .map_err(failed)?;
        Ok(ToolOutcome::Completed {
            result: serde_json::to_value(result).map_err(failed)?,
        })
    }
}

#[async_trait]
impl ToolHost for ReadHost {
    async fn prepare(&self, call: HostCall) -> PortResult<Prepared> {
        if call.tool_name != "read" {
            return Err(PortError::new(format!(
                "The tool {} is not available in this build.",
                call.tool_name
            )));
        }
        let context = FileContext {
            cwd: call.cwd.clone().into(),
            files: (*self.files).clone(),
            libraries: self.libraries.clone(),
            cancel: call.cancel.clone(),
        };
        Ok(Prepared::Ready {
            args: call.args.clone(),
            cwd: call.cwd.clone(),
            target: json!({ "cwd": call.cwd, "path": call.args["path"] }),
            dispatch: Box::new(Read(context, call.args)),
        })
    }

    fn is_replay_safe(&self, tool_name: &str) -> bool {
        tool_name == "read"
    }
}
