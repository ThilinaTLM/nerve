//! Prompt templates: text that `/name` inserts in the composer. [`Templates`] holds what
//! each project offers, for the composer and Settings; [`dialog`] creates and edits one.

pub mod dialog;
pub mod text;

use std::collections::HashMap;

use gpui::{App, Context, Entity, Task};
use nerve_client::contracts::operations::{
    PromptTemplateDelete, PromptTemplateList, PromptTemplateSave,
};
use nerve_client::contracts::{
    ConfigurationReviewTarget, ConfigurationReviewTargetKind, ConfigurationReviewTargetScope,
    Layer, PromptTemplate, PromptTemplateDeleteParams, PromptTemplateListParams,
    PromptTemplateListResult, PromptTemplateSaveParams, PromptTemplateSource, PromptTemplateState,
};
use nerve_client::{Client, ClientError};

use crate::hub::{Hub, HubEvent};

/// What a project offers; `None` is outside any project.
type Project = Option<String>;

pub struct Templates {
    workbench: Client,
    lists: HashMap<Project, PromptTemplateListResult>,
    error: Option<String>,
    /// Bumped per read; late answers are dropped.
    reads: HashMap<Project, u64>,
}

fn message(error: ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message,
        other => other.to_string(),
    }
}

/// The folder a template is in; the built-in ones have none.
pub fn layer(source: PromptTemplateSource) -> Option<Layer> {
    match source {
        PromptTemplateSource::Builtin => None,
        PromptTemplateSource::User => Some(Layer::User),
        PromptTemplateSource::Project => Some(Layer::Project),
    }
}

/// What the review dialog opens for a project's template.
pub fn review_target(
    template: &PromptTemplate,
    project: Option<&str>,
) -> Option<ConfigurationReviewTarget> {
    Some(ConfigurationReviewTarget {
        id: template.name.clone(),
        kind: ConfigurationReviewTargetKind::PromptTemplate,
        project_id: Some(project?.to_string()),
        scope: ConfigurationReviewTargetScope::Project,
    })
}

impl Templates {
    pub fn new(hub: &Entity<Hub>, workbench: Client, cx: &mut Context<Self>) -> Self {
        cx.subscribe(hub, |this, _, event: &HubEvent, cx| match event {
            HubEvent::WorkbenchConnected => this.reload(cx),
            HubEvent::WorkbenchNotice { event_type, .. }
                if matches!(
                    event_type.as_str(),
                    "promptTemplates.changed" | "configuration.decided"
                ) =>
            {
                this.reload(cx)
            }
            _ => {}
        })
        .detach();
        Self {
            workbench,
            lists: HashMap::new(),
            error: None,
            reads: HashMap::new(),
        }
    }

    /// The project's, the user's and the built-in templates; `None` until they arrive.
    pub fn list(&self, project: Option<&str>) -> Option<&PromptTemplateListResult> {
        self.lists.get(&project.map(str::to_string))
    }

    #[cfg(test)]
    pub fn set(&mut self, templates: Vec<PromptTemplate>, cx: &mut Context<Self>) {
        let list = PromptTemplateListResult {
            templates,
            diagnostics: Vec::new(),
        };
        self.lists.insert(None, list);
        cx.notify();
    }

    /// Why the last read failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Reads what every project asked for so far offers.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let projects: Vec<Project> = self.reads.keys().cloned().collect();
        for project in projects {
            self.load(project.as_deref(), cx);
        }
    }

    /// Reads the templates; the files may have changed outside Nerve.
    pub fn load(&mut self, project: Option<&str>, cx: &mut Context<Self>) {
        let project = project.map(str::to_string);
        let read = self.reads.entry(project.clone()).or_default();
        *read += 1;
        let read = *read;
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let params = PromptTemplateListParams {
                project_id: project.clone(),
            };
            let result = workbench.request::<PromptTemplateList>(&params).await;
            let _ = this.update(cx, |this, cx| {
                if this.reads.get(&project) != Some(&read) {
                    return;
                }
                let error = match result {
                    Ok(list) => {
                        let changed = this.lists.get(&project) != Some(&list);
                        this.lists.insert(project, list);
                        if !changed && this.error.is_none() {
                            return;
                        }
                        None
                    }
                    Err(error) => {
                        tracing::warn!("promptTemplate.list: {error}");
                        Some(message(error))
                    }
                };
                this.error = error;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save(
        &mut self,
        params: PromptTemplateSaveParams,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench.request::<PromptTemplateSave>(&params).await;
            let _ = this.update(cx, |this, cx| this.reload(cx));
            result.map(drop).map_err(message)
        })
    }

    /// Deletes a template's file; a built-in one has none.
    pub fn delete(
        &mut self,
        template: &PromptTemplate,
        project: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(scope) = layer(template.source) else {
            return Task::ready(Ok(()));
        };
        let params = PromptTemplateDeleteParams {
            project_id: project.map(str::to_string),
            scope,
            name: template.name.clone(),
        };
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench.request::<PromptTemplateDelete>(&params).await;
            let _ = this.update(cx, |this, cx| this.reload(cx));
            result.map(drop).map_err(message)
        })
    }

    /// Undoes [`Self::delete`], without approving what was not approved.
    pub fn restore(
        &mut self,
        template: &PromptTemplate,
        project: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(scope) = layer(template.source) else {
            return Task::ready(Ok(()));
        };
        let params = PromptTemplateSaveParams {
            project_id: project.map(str::to_string),
            original: None,
            scope,
            name: template.name.clone(),
            text: template.text.clone(),
            unreviewed: (template.state != PromptTemplateState::Active).then_some(true),
        };
        self.save(params, cx)
    }

    /// Whether a file with this command exists in `scope`.
    pub fn exists(&self, name: &str, scope: Layer, project: Option<&str>) -> bool {
        self.list(project).is_some_and(|list| {
            (list.templates.iter()).any(|t| t.name == name && layer(t.source) == Some(scope))
        })
    }

    /// Whether the dialog can open for it: a built-in one that the user customized
    /// already is edited through the copy.
    pub fn editable(&self, template: &PromptTemplate, project: Option<&str>) -> bool {
        template.source != PromptTemplateSource::Builtin
            || !self.exists(&template.name, Layer::User, project)
    }
}

/// The name of `project`, as the dialog and Settings show it.
pub fn project_name(hub: &Entity<Hub>, project: Option<&str>, cx: &App) -> Option<String> {
    let project = hub.read(cx).project(project?, cx)?;
    Some(project.name.clone())
}
