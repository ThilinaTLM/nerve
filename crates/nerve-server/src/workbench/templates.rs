//! `promptTemplate.*`, and prompt templates in the configuration list and its reviews.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use nerve_config::ConfigError;
use nerve_config::resources::{Approval, ResourceContext, ResourceProvider};
use nerve_config::review::{Resolved, ReviewSource, ReviewTarget};
use nerve_contracts::operations::*;
use nerve_contracts::{
    PromptTemplate, PromptTemplateListResult, PromptTemplateSource, PromptTemplateState,
};
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_workspace::templates::{PromptTemplates, TemplateDependencies};
use serde_json::{Value, json};

use super::{Dependencies, Registered, failed, ok, shaped};

const KIND: &str = "prompt-template";
const APPROVAL_PLACE: &str = "Settings → Prompt templates";

/// The service comes later than the registry that asks. Templates are read from disk at
/// every use, so reload equals check.
#[derive(Clone, Default)]
pub struct TemplateResources(Arc<OnceLock<PromptTemplates>>);

#[async_trait]
impl ReviewSource for TemplateResources {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn label(&self) -> &'static str {
        "Prompt template"
    }

    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved, ConfigError> {
        let Some(service) = self.0.get() else {
            return Err(ConfigError::msg("Nerve is still starting. Try again."));
        };
        service.review(target).await
    }
}

fn resource(template: &PromptTemplate) -> Value {
    let approval = Approval::trust(APPROVAL_PLACE);
    let (state, diagnostics) = match template.state {
        _ if template.overridden => ("shadowed", json!([])),
        PromptTemplateState::Active => ("active", json!([])),
        PromptTemplateState::NeedsReview => ("needs_review", json!([approval.waiting()])),
        PromptTemplateState::Declined => ("declined", json!([approval.declined()])),
    };
    let mut resource = json!({
        "kind": KIND,
        "id": template.name,
        "scope": template.source,
        "state": state,
        "diagnostics": diagnostics,
    });
    if matches!(state, "needs_review" | "declined") {
        resource["approval"] = json!({ "kind": approval.kind, "where": approval.place });
    }
    resource
}

/// The resources of one scope, with the files that cannot be used. The user's scope has
/// the built-in templates as well.
fn resources(
    project: bool,
    user_directory: &Path,
    listed: &PromptTemplateListResult,
) -> Vec<Value> {
    let mut found: Vec<Value> = listed
        .templates
        .iter()
        .filter(|template| (template.source == PromptTemplateSource::Project) == project)
        .map(resource)
        .collect();
    for diagnostic in &listed.diagnostics {
        let mut diagnostic = json!(diagnostic);
        let path = diagnostic
            .as_object_mut()
            .and_then(|fields| fields.shift_remove("path"));
        let Some(path) = path.as_ref().and_then(Value::as_str).map(Path::new) else {
            continue;
        };
        if path.starts_with(user_directory) == project {
            continue;
        }
        found.push(json!({
            "kind": KIND,
            "id": path.file_stem().unwrap_or_default().to_string_lossy(),
            "scope": if project { "project" } else { "user" },
            "path": path.to_string_lossy(),
            "state": "invalid",
            "diagnostics": [diagnostic],
        }));
    }
    found
}

impl TemplateResources {
    async fn problems(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        let mut found = self.list(context).await?;
        found.retain(|entry| {
            entry["diagnostics"]
                .as_array()
                .is_some_and(|d| !d.is_empty())
        });
        Ok(found)
    }
}

#[async_trait]
impl ResourceProvider for TemplateResources {
    fn kind(&self) -> &'static str {
        KIND
    }

    async fn list(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        let Some(service) = self.0.get() else {
            return Ok(Vec::new());
        };
        let listed = service
            .list(context.project_id.as_deref())
            .await
            .map_err(|error| ConfigError::msg(error.message))?;
        let project = context.scope() == "project";
        Ok(resources(project, service.user_directory(), &listed))
    }

    async fn check(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problems(context).await
    }

    async fn reload(&self, context: &ResourceContext) -> nerve_config::Result<Vec<Value>> {
        self.problems(context).await
    }
}

pub(super) fn register(
    registry: &mut dyn OperationRegistry,
    dependencies: &Dependencies<'_>,
) -> Registered {
    let service = PromptTemplates::new(TemplateDependencies {
        user_directory: dependencies.home.join("agent").join("templates"),
        projects: dependencies.projects.clone(),
        trust: dependencies.trust.clone(),
        notices: dependencies.notices.clone(),
    });
    let _ = dependencies.template_resources.0.set(service.clone());
    let held = service.clone();
    registry.handle::<PromptTemplateList, _, _>(move |_, params| {
        let templates = held.clone();
        async move {
            let listed = templates.list(params.project_id.as_deref()).await;
            listed.map_err(failed)
        }
    })?;
    let held = service.clone();
    registry.handle::<PromptTemplateSave, _, _>(move |_, params| {
        let templates = held.clone();
        async move {
            templates.save(params).await.map_err(failed)?;
            shaped(ok())
        }
    })?;
    registry.handle::<PromptTemplateDelete, _, _>(move |_, params| {
        let templates = service.clone();
        async move {
            templates.delete(params).await.map_err(failed)?;
            shaped(ok())
        }
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/templates.rs"]
mod tests;
