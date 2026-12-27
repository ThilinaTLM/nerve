//! The engine's [`nerve_core::ToolCatalog`]: its own tools' definitions, argument checks
//! and the two projections of a finished call.

use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{ToolCallOutcome, ValidatedToolArtifact};
use nerve_core::ports::{
    PortError, PortResult, ProcessOutputInput, Projected, ProjectionInput, ToolCatalog, ToolSpec,
};
use serde_json::{Map, Value};

use crate::catalog::{Catalog, argument_errors, normalize_arguments};
use crate::compat_js::PolicyHost;
use crate::projection::{
    Context, DenialSource, Page, Policy, ProcessOutput, Status, process_output, project,
    user_projection,
};

pub struct EngineCatalog {
    catalog: Arc<Catalog>,
    libraries: PolicyHost,
}

impl EngineCatalog {
    pub fn new(catalog: Arc<Catalog>, libraries: PolicyHost) -> Self {
        Self { catalog, libraries }
    }
}

fn artifact(value: Value) -> PortResult<ValidatedToolArtifact> {
    serde_json::from_value(value).map_err(|error| PortError::new(error.to_string()))
}

#[async_trait]
impl ToolCatalog for EngineCatalog {
    fn definition(&self, tool_name: &str) -> Option<ToolSpec> {
        let definition = self.catalog.definition(tool_name, None)?;
        Some(ToolSpec {
            name: definition.name.clone(),
            label: definition.label.clone(),
            description: definition.description.clone(),
            parameters: serde_json::from_str(definition.parameters.get()).ok()?,
        })
    }

    async fn argument_errors(
        &self,
        tool_name: &str,
        args: &Map<String, Value>,
        project_dir: Option<&str>,
    ) -> Option<String> {
        let definition = self.catalog.definition(tool_name, project_dir)?;
        let libraries = self.libraries.clone();
        let args = Value::Object(args.clone());
        // The host blocks. A check that cannot run does not reject the call; the tool
        // still checks what it reads.
        tokio::task::spawn_blocking(move || {
            let args = normalize_arguments(&definition, args);
            argument_errors(&libraries, &definition, &args)
                .ok()
                .flatten()
        })
        .await
        .ok()
        .flatten()
    }

    async fn process_output(&self, input: ProcessOutputInput) -> PortResult<String> {
        let position = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
        let projected = process_output(ProcessOutput {
            combined_file: input.output_file,
            status: Some(input.status),
            exit_code: input.exit_code,
            page: input.page.map(|page| Page {
                offset: page.offset.map(position),
                limit: page.limit.map(position),
            }),
            ..ProcessOutput::default()
        })
        .await
        .map_err(|error| PortError::new(error.to_string()))?;
        Ok(projected.text)
    }

    async fn project_result(&self, input: ProjectionInput) -> PortResult<Projected> {
        let status = match input.outcome {
            ToolCallOutcome::Completed => Status::Completed,
            ToolCallOutcome::Denied => Status::Denied,
            ToolCallOutcome::Cancelled => Status::Cancelled,
            // What a lost call did is unknown; the model sees a failure.
            ToolCallOutcome::Failed | ToolCallOutcome::Indeterminate => Status::Failed,
        };
        // A failure, denial or cancellation explains itself in its content.
        let explains = matches!(
            input.outcome,
            ToolCallOutcome::Failed | ToolCallOutcome::Denied | ToolCallOutcome::Cancelled
        );
        let error = input.result["content"]
            .as_str()
            .filter(|content| explains && !content.is_empty())
            .map(str::to_owned);
        let denial_source = match input.outcome {
            ToolCallOutcome::Denied if input.denied_by_user => Some(DenialSource::User),
            ToolCallOutcome::Denied => Some(DenialSource::Policy),
            _ => None,
        };
        let definition = self
            .catalog
            .definition(&input.tool_name, input.project_dir.as_deref());
        let policy = Policy::resolve(
            &input.tool_name,
            definition.as_ref().map(|d| &d.agent_result),
        );
        let user = user_projection(&input.tool_name, &input.args, &input.complete_result);
        let context = Context {
            tool_name: input.tool_name,
            args: Value::Object(input.args),
            result: input.result,
            status,
            error,
            denial_source,
            validated_artifacts: input
                .artifacts
                .into_iter()
                .map(artifact)
                .collect::<PortResult<_>>()?,
            complete_payload: Some(artifact(input.payload_artifact)?),
            ..Context::default()
        };
        let projected = project(&context, policy);
        let value = |v: serde_json::Result<Value>| v.map_err(|e| PortError::new(e.to_string()));
        Ok(Projected {
            blocks: projected
                .blocks
                .iter()
                .map(|block| value(serde_json::to_value(block)))
                .collect::<PortResult<_>>()?,
            snapshot: value(serde_json::to_value(projected.snapshot))?,
            user,
        })
    }
}

#[cfg(test)]
#[path = "tests/core_port.rs"]
mod tests;
