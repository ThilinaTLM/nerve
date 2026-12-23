//! Whether the tab's project has a suggestion settings file waiting for a
//! decision, for the nav's badge: the configuration registry does not report
//! that file (the web's `suggestionFileWaits`).

use std::rc::Rc;

use gpui::{Context, Entity, Subscription};
use serde_json::json;

use super::model::{FileStatus, ProjectFile};
use crate::hub::{Hub, HubEvent};
use crate::settings::api::{Method, SettingsApi};

pub struct FileWatch {
    api: Rc<dyn SettingsApi>,
    project_id: Option<String>,
    waits: bool,
    generation: u64,
    _subscription: Subscription,
}

impl FileWatch {
    pub fn new(
        hub: &Entity<Hub>,
        api: Rc<dyn SettingsApi>,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(hub, |this, _, event, cx| match event {
            HubEvent::Connected | HubEvent::WorkbenchConnected => this.read(cx),
            HubEvent::WorkbenchNotice { event_type, .. }
                if event_type.starts_with("prompt_suggestions.")
                    || event_type == "configuration.decided" =>
            {
                this.read(cx)
            }
            _ => {}
        });
        let mut this = Self {
            api,
            project_id,
            waits: false,
            generation: 0,
            _subscription: subscription,
        };
        this.read(cx);
        this
    }

    pub fn waits(&self) -> bool {
        self.waits
    }

    /// Reads again; also called by the page after it decided the file.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        let Some(project) = &self.project_id else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let reply = self
            .api
            .call(Method::SuggestionStatuses, json!({ "projectId": project }));
        cx.spawn(async move |this, cx| {
            let Ok(value) = reply.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let waits = serde_json::from_value::<ProjectFile>(value["projectFile"].clone())
                    .is_ok_and(|file| file.status == FileStatus::NeedsReview);
                if this.waits != waits {
                    this.waits = waits;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
