//! The panels that extensions of the selected project bring: which there are, and one
//! view for each. What a panel shows is on the server, so views of other projects are
//! dropped.

pub mod session;

use gpui::{App, AppContext as _, Context, Entity};
use nerve_client::Client;
use nerve_client::contracts::operations::ExtensionsPanelsList;
use nerve_client::contracts::{ExtensionPanel, ExtensionsPanelsListParams};

use crate::composer::state::ComposerState;
use crate::hub::{Hub, HubEvent};
use crate::panels::extension::{ExtensionPanelHandle, ExtensionPanelView};
use crate::project_index::ProjectIndex;

pub struct ExtensionPanels {
    workbench: Client,
    /// The models a panel can offer.
    models: Option<Entity<ComposerState>>,
    project: Option<String>,
    views: Vec<(ExtensionPanel, Entity<ExtensionPanelView>)>,
    /// Only the newest read of the list applies.
    generation: u64,
}

impl ExtensionPanels {
    pub fn new(
        hub: &Entity<Hub>,
        index: &Entity<ProjectIndex>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(index, |this, index, cx| {
            let selected = index.read(cx).selected().map(str::to_string);
            if this.project != selected {
                this.project = selected;
                this.apply(Vec::new(), cx);
                this.load(cx);
            }
        })
        .detach();
        cx.subscribe(hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => {
                this.refresh(cx);
                this.load(cx);
            }
            HubEvent::WorkbenchNotice { event_type, data } => match event_type.as_str() {
                "extensions.changed" => {
                    // The code of a panel that stays may be another one.
                    this.refresh(cx);
                    this.load(cx);
                }
                "extensions.panels.changed" => {
                    if data["projectId"].as_str() != this.project.as_deref() {
                        return;
                    }
                    let found = this.views.iter().find(|(panel, _)| {
                        data["extensionId"] == panel.extension_id.as_str()
                            && data["panelId"] == panel.id.as_str()
                    });
                    if let (Some((_, view)), Some(revision)) = (found, data["revision"].as_u64()) {
                        view.update(cx, |view, cx| view.changed(revision, cx));
                    }
                }
                _ => {}
            },
            _ => {}
        })
        .detach();
        Self {
            workbench,
            models: None,
            project: index.read(cx).selected().map(str::to_string),
            views: Vec::new(),
            generation: 0,
        }
    }

    /// The workspace has the models, and exists later than this.
    pub fn set_models(&mut self, models: Entity<ComposerState>) {
        self.models = Some(models);
    }

    pub fn handles(&self) -> Vec<ExtensionPanelHandle> {
        self.views
            .iter()
            .map(|(panel, view)| ExtensionPanelHandle::new(panel, view.clone()))
            .collect()
    }

    fn refresh(&self, cx: &mut App) {
        for (_, view) in &self.views {
            view.update(cx, |view, cx| view.refresh(cx));
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let (client, generation) = (self.workbench.clone(), self.generation);
        cx.spawn(async move |this, cx| {
            let params = ExtensionsPanelsListParams { project_id };
            match client.request::<ExtensionsPanelsList>(&params).await {
                Ok(listed) => {
                    let _ = this.update(cx, |this, cx| {
                        if this.generation == generation {
                            this.apply(listed.panels, cx);
                        }
                    });
                }
                // An older server, or no connection: what is shown stays.
                Err(error) => tracing::debug!("extensions.panels.list: {error}"),
            }
        })
        .detach();
    }

    fn apply(&mut self, panels: Vec<ExtensionPanel>, cx: &mut Context<Self>) {
        if panels.iter().eq(self.views.iter().map(|(panel, _)| panel)) {
            return;
        }
        let project = self.project.clone().unwrap_or_default();
        let mut before = std::mem::take(&mut self.views);
        for panel in panels {
            let kept = before
                .iter()
                .position(|(old, _)| old.extension_id == panel.extension_id && old.id == panel.id);
            let view = match kept {
                Some(at) => {
                    let (_, view) = before.swap_remove(at);
                    view.update(cx, |view, cx| view.set_title(&panel.title, cx));
                    view
                }
                None => {
                    let (client, models) = (self.workbench.clone(), self.models.clone());
                    cx.new(|_| ExtensionPanelView::new(&project, &panel, client, models))
                }
            };
            self.views.push((panel, view));
        }
        cx.notify();
    }
}
