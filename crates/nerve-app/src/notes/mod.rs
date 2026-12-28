//! The scratch notes model: each visited project's notes, their drafts and
//! saves. Text is saved while typing pauses; a change from another client
//! never replaces a draft, and is never replaced by one, without the user
//! choosing. The rules are in [`entry`].

mod entry;

use std::collections::HashMap;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{Context, Entity, Task};
use nerve_client::contracts::operations::{
    ScratchNoteCreate, ScratchNoteDelete, ScratchNoteList, ScratchNoteUpdate,
};
use nerve_client::{Client, ClientError};
use serde_json::{Value, json};

pub use self::entry::{Conflict, Entry, Note, Notes};
use crate::hub::{Hub, HubEvent};
use crate::project_index::ProjectIndex;

/// How long typing has to pause before the text is saved, as on the web.
const SAVE_DELAY: Duration = Duration::from_millis(700);

/// What the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load<'a> {
    Loading,
    Failed(&'a str),
    Ready(&'a Notes),
}

#[derive(Default)]
struct ProjectNotes {
    notes: Notes,
    loaded: bool,
    error: Option<String>,
    /// Bumped by every read and by changes made here, so that only an answer
    /// that knows about them applies.
    generation: u64,
    /// Pending saves by note id; dropping one cancels it.
    timers: HashMap<String, Task<()>>,
}

pub struct NotesModel {
    workbench: Client,
    /// The project the panel shows: the hub's selected one.
    project: Option<String>,
    projects: HashMap<String, ProjectNotes>,
    /// The panel is on screen; notes are first read then.
    visible: bool,
    creating: bool,
    /// Resolved when no save is on its way ([`Self::flush`]).
    waiting: Vec<oneshot::Sender<()>>,
}

fn message(error: &ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message.clone(),
        ClientError::NotConnected | ClientError::Disconnected | ClientError::Timeout => {
            "Your text stays here and is saved when Nerve is reachable.".into()
        }
        other => other.to_string(),
    }
}

impl NotesModel {
    pub fn new(
        hub: &Entity<Hub>,
        index: &Entity<ProjectIndex>,
        workbench: Client,
        cx: &mut Context<Self>,
    ) -> Self {
        // Cmd+Q asks first; the Dock's Quit and logging out on macOS do not.
        cx.on_app_quit(Self::save_before_exit).detach();
        cx.observe(index, |this, index, cx| {
            let selected = index.read(cx).selected().map(str::to_string);
            if this.project != selected {
                this.save_all(cx);
                this.project = selected;
                this.load_shown(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(hub, |this, _, event, cx| match event {
            // Changes may have been missed, and failed saves can go on.
            HubEvent::WorkbenchConnected => {
                for project in this.projects.keys().cloned().collect::<Vec<_>>() {
                    this.reload(&project, true, cx);
                }
                this.load_shown(cx);
            }
            HubEvent::WorkbenchNotice { event_type, data } if event_type == CHANGED => {
                if let Some(project) = data["projectId"].as_str()
                    && this.projects.contains_key(project)
                {
                    this.reload(project, false, cx);
                }
            }
            _ => {}
        })
        .detach();
        Self {
            workbench,
            project: index.read(cx).selected().map(str::to_string),
            projects: HashMap::new(),
            visible: false,
            creating: false,
            waiting: Vec::new(),
        }
    }

    // ---------- reading ----------

    pub fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }

    /// The selected project's notes. A failed read shows only while there is
    /// nothing else to show.
    pub fn shown(&self) -> Load<'_> {
        match self.project.as_ref().and_then(|p| self.projects.get(p)) {
            Some(state) if state.loaded => Load::Ready(&state.notes),
            Some(ProjectNotes {
                error: Some(error), ..
            }) => Load::Failed(error),
            _ => Load::Loading,
        }
    }

    pub fn is_creating(&self) -> bool {
        self.creating
    }

    /// Notes of any project with text that is not stored.
    pub fn unsaved_count(&self) -> usize {
        (self.projects.values())
            .flat_map(|p| p.notes.entries())
            .filter(|e| e.is_unsaved())
            .count()
    }

    // ---------- reading from the daemon ----------

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            self.load_shown(cx);
        } else {
            self.save_all(cx);
        }
    }

    /// Reads the selected project's notes unless they are known or on their way.
    fn load_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.project.clone()
            && self.visible
            && !self.projects.contains_key(&project)
        {
            self.reload(&project, false, cx);
        }
    }

    /// The Retry button after a failed read.
    pub fn retry_load(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.project.clone() {
            self.reload(&project, false, cx);
        }
    }

    /// Reads a project's notes; the newest read wins. `save_after` then saves
    /// the drafts that have no conflict with what was read.
    fn reload(&mut self, project: &str, save_after: bool, cx: &mut Context<Self>) {
        let state = self.projects.entry(project.to_string()).or_default();
        state.generation += 1;
        let generation = state.generation;
        if state.error.take().is_some() {
            cx.notify();
        }
        let (client, project) = (self.workbench.clone(), project.to_string());
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<ScratchNoteList>(json!({ "projectId": project }))
                .await
                .and_then(|value| decode::<Vec<Note>>(value, "notes"));
            let _ = this.update(cx, |this, cx| {
                this.apply_list(&project, generation, result, cx);
                if save_after {
                    this.save_project(&project, cx);
                }
            });
        })
        .detach();
    }

    fn apply_list(
        &mut self,
        project: &str,
        generation: u64,
        result: Result<Vec<Note>, ClientError>,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.projects.get_mut(project) else {
            return;
        };
        if state.generation != generation {
            return;
        }
        let changed = match result {
            Ok(notes) => {
                let before = state.notes.clone();
                state.notes.read(notes);
                !std::mem::replace(&mut state.loaded, true) || state.notes != before
            }
            Err(error) => {
                tracing::debug!("scratchNote.list: {error}");
                state.error = Some(match error {
                    ClientError::Protocol { message, .. } => message,
                    _ => "Nerve is not reachable.".into(),
                });
                !state.loaded
            }
        };
        if changed {
            cx.notify();
        }
    }

    // ---------- editing ----------

    fn entry(&mut self, project: &str, id: &str) -> Option<&mut Entry> {
        self.projects.get_mut(project)?.notes.get_mut(id)
    }

    /// The text of a note changed on screen: saved once typing pauses.
    pub fn edit(&mut self, project: &str, id: &str, text: &str, cx: &mut Context<Self>) {
        let Some(state) = self.projects.get_mut(project) else {
            return;
        };
        let Some(entry) = state.notes.get_mut(id) else {
            return;
        };
        if entry.text() == text {
            return;
        }
        let notices = (entry.conflict(), entry.error().is_some());
        let wants_save = entry.edit(text);
        if notices != (entry.conflict(), entry.error().is_some()) {
            cx.notify();
        }
        if !wants_save {
            state.timers.remove(id);
            return;
        }
        let key = (project.to_string(), id.to_string());
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |this, cx| this.save(&key.0, &key.1, cx));
        });
        state.timers.insert(id.to_string(), timer);
    }

    /// Saves a note's draft now, if it has one and no conflict.
    pub fn save(&mut self, project: &str, id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.projects.get_mut(project) else {
            return;
        };
        // Dropping the timer that called this would cancel nothing: it is done.
        if let Some(timer) = state.timers.remove(id) {
            timer.detach();
        }
        let Some(text) = state.notes.get_mut(id).and_then(Entry::begin_save) else {
            return;
        };
        cx.notify();
        let client = self.workbench.clone();
        let (project, id) = (project.to_string(), id.to_string());
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<ScratchNoteUpdate>(json!({
                    "projectId": project, "noteId": id, "content": text,
                }))
                .await
                .and_then(|value| decode::<Note>(value, "note"));
            let _ = this.update(cx, |this, cx| this.save_ended(&project, &id, result, cx));
        })
        .detach();
    }

    fn save_ended(
        &mut self,
        project: &str,
        id: &str,
        result: Result<Note, ClientError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(note) => {
                if self.entry(project, id).is_some_and(|e| e.saved(note)) {
                    self.save(project, id, cx);
                }
            }
            Err(error) => {
                if let Some(entry) = self.entry(project, id) {
                    entry.save_failed(message(&error));
                }
                // Refused by the daemon: the note may be gone.
                if matches!(error, ClientError::Protocol { .. }) {
                    self.reload(project, false, cx);
                }
            }
        }
        if !self.is_saving() {
            self.waiting.clear();
        }
        cx.notify();
    }

    fn save_project(&mut self, project: &str, cx: &mut Context<Self>) {
        let Some(state) = self.projects.get(project) else {
            return;
        };
        let unsaved: Vec<String> = (state.notes.entries().iter())
            .filter(|e| e.is_unsaved())
            .map(|e| e.id().to_string())
            .collect();
        for id in unsaved {
            self.save(project, &id, cx);
        }
    }

    /// Saves every draft now: leaving the panel, the project or the window.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        for project in self.projects.keys().cloned().collect::<Vec<_>>() {
            self.save_project(&project, cx);
        }
    }

    fn is_saving(&self) -> bool {
        (self.projects.values())
            .flat_map(|p| p.notes.entries())
            .any(Entry::is_saving)
    }

    /// Saves every draft and resolves once the daemon has answered. What is
    /// still unsaved then ([`Self::unsaved_count`]) failed or has a conflict.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.save_all(cx);
        if !self.is_saving() {
            return Task::ready(());
        }
        let (done, waiting) = oneshot::channel();
        self.waiting.push(done);
        cx.background_executor().spawn(async move {
            // Dropping the sender is the signal.
            let _ = waiting.await;
        })
    }

    /// Sends every draft without a conflict as the app exits. The future
    /// carries the requests themselves: nothing else of the app runs then.
    fn save_before_exit(&mut self, _: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let mut drafts = Vec::new();
        for (project, state) in &mut self.projects {
            let unsaved: Vec<String> = (state.notes.entries().iter())
                .filter(|e| e.is_unsaved())
                .map(|e| e.id().to_string())
                .collect();
            for id in unsaved {
                if let Some(text) = state.notes.get_mut(&id).and_then(Entry::begin_save) {
                    drafts.push(json!({ "projectId": project, "noteId": id, "content": text }));
                }
            }
        }
        let client = self.workbench.clone();
        async move {
            let requests = drafts
                .into_iter()
                .map(|draft| client.request_json::<ScratchNoteUpdate>(draft));
            futures::future::join_all(requests).await;
        }
    }

    /// Drops every draft: the user quits without them.
    pub fn discard_unsaved(&mut self, cx: &mut Context<Self>) {
        for state in self.projects.values_mut() {
            state.timers.clear();
            for id in (state.notes.entries().iter())
                .filter(|e| e.is_unsaved())
                .map(|e| e.id().to_string())
                .collect::<Vec<_>>()
            {
                if let Some(entry) = state.notes.get_mut(&id) {
                    entry.use_theirs();
                }
            }
        }
        cx.notify();
    }

    // ---------- conflicts ----------

    pub fn keep_mine(&mut self, project: &str, id: &str, cx: &mut Context<Self>) {
        if let Some(entry) = self.entry(project, id) {
            entry.keep_mine();
            self.save(project, id, cx);
            cx.notify();
        }
    }

    pub fn use_theirs(&mut self, project: &str, id: &str, cx: &mut Context<Self>) {
        if let Some(entry) = self.entry(project, id) {
            entry.use_theirs();
            cx.notify();
        }
    }

    /// Drops a note that another client deleted.
    pub fn discard(&mut self, project: &str, id: &str, cx: &mut Context<Self>) {
        if let Some(state) = self.projects.get_mut(project) {
            state.notes.remove(id);
            state.timers.remove(id);
            cx.notify();
        }
    }

    // ---------- adding and deleting ----------

    /// Creates a note in the selected project and resolves with its id.
    pub fn create(
        &mut self,
        content: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        let Some(project) = self.project.clone() else {
            return Task::ready(Err("No project is selected.".into()));
        };
        if self.creating {
            return Task::ready(Err("A note is being added.".into()));
        }
        self.creating = true;
        cx.notify();
        let client = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<ScratchNoteCreate>(
                    json!({ "projectId": project, "content": content }),
                )
                .await
                .and_then(|value| decode::<Note>(value, "note"));
            this.update(cx, |this, cx| {
                this.creating = false;
                cx.notify();
                let note = result.map_err(|e| failure(&e))?;
                let id = note.id.clone();
                this.projects
                    .entry(project.clone())
                    .or_default()
                    .notes
                    .insert(note);
                // A list read before this one does not know the note.
                this.reload(&project, false, cx);
                Ok(id)
            })
            .unwrap_or_else(|_| Err("The window closed.".into()))
        })
    }

    /// Saves the draft of a note deleted elsewhere as a new note.
    pub fn save_as_new(
        &mut self,
        project: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        let Some(text) = self.entry(project, id).map(|e| e.text().to_string()) else {
            return Task::ready(Err("The note is gone.".into()));
        };
        let create = self.create(text, cx);
        let (project, id) = (project.to_string(), id.to_string());
        cx.spawn(async move |this, cx| {
            let created = create.await?;
            let _ = this.update(cx, |this, cx| this.discard(&project, &id, cx));
            Ok(created)
        })
    }

    pub fn delete(
        &mut self,
        project: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(entry) = self.entry(project, id).filter(|e| !e.deleting) else {
            return Task::ready(Ok(()));
        };
        entry.deleting = true;
        cx.notify();
        let client = self.workbench.clone();
        let (project, id) = (project.to_string(), id.to_string());
        cx.spawn(async move |this, cx| {
            let result = client
                .request_json::<ScratchNoteDelete>(json!({ "projectId": project, "noteId": id }))
                .await;
            this.update(cx, |this, cx| match result {
                Ok(_) => {
                    this.discard(&project, &id, cx);
                    this.reload(&project, false, cx);
                    Ok(())
                }
                Err(error) => {
                    if let Some(entry) = this.entry(&project, &id) {
                        entry.deleting = false;
                    }
                    // It may be gone already.
                    this.reload(&project, true, cx);
                    cx.notify();
                    Err(failure(&error))
                }
            })
            .unwrap_or(Ok(()))
        })
    }
}

/// The event of any change to a project's notes; it reaches every client of
/// the workbench channel.
const CHANGED: &str = "scratchNote.changed";

fn failure(error: &ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message.clone(),
        _ => "Nerve is not reachable.".into(),
    }
}

fn decode<T: serde::de::DeserializeOwned>(mut value: Value, field: &str) -> Result<T, ClientError> {
    serde_json::from_value(value[field].take()).map_err(|e| ClientError::Decode(e.to_string()))
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
