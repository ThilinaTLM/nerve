//! Search in the text of files, or for files and folders by name: the query, its
//! options and what it found, kept while the panel is hidden. The daemon does the
//! searching (`filesystem.project.content.search` and `….entries.search`).
//!
//! A search can take the daemon ten seconds and cannot be cancelled, so only
//! one runs at a time: a newer query waits for it, and then the newest one is
//! sent. A response to anything but the current query is dropped.

pub mod file_query;
pub mod highlight;
pub mod results;

use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, Task};
use nerve_client::contracts::FilesystemProjectContentSearchParams;
use nerve_client::contracts::operations::{
    FilesystemProjectContentSearch, FilesystemProjectEntriesSearch,
};
use nerve_client::{Client, ClientError};

use self::results::{Found, parse_globs};
use crate::model::assign;
use crate::project_index::ProjectIndex;

const DEBOUNCE: Duration = Duration::from_millis(300);
const MAX_RESULTS: u64 = 1_000;

/// What the query is compared with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The lines of text files.
    #[default]
    Text,
    /// The names of files, also binary ones, and folders.
    Names,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub scope: Scope,
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include_ignored: bool,
    /// Patterns as typed, separated by commas.
    pub include: String,
    pub exclude: String,
}

impl Query {
    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The options that are on, in words.
    pub fn options(&self) -> Option<String> {
        let mut parts = Vec::new();
        let (include, exclude) = (self.include.trim(), self.exclude.trim());
        if !include.is_empty() {
            parts.push(format!("Only {include}"));
        }
        if !exclude.is_empty() {
            parts.push(format!("Without {exclude}"));
        }
        for (on, name) in [
            (self.case_sensitive, "Match case"),
            (self.whole_word, "Whole word"),
            (self.regex, "Regular expression"),
            (self.include_ignored, "Ignored files included"),
        ] {
            if on {
                parts.push(name.to_string());
            }
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    /// Nothing to wait for: no query, or its results are in.
    #[default]
    Idle,
    /// The results shown, if any, are of an earlier query.
    Searching,
    /// The text is not a valid pattern.
    InvalidPattern(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Request {
    project: String,
    query: Query,
}

impl Request {
    fn params(&self) -> FilesystemProjectContentSearchParams {
        let on = |option: bool| option.then_some(true);
        FilesystemProjectContentSearchParams {
            project_id: self.project.clone(),
            query: self.query.text.clone(),
            regex: on(self.query.regex),
            case_sensitive: on(self.query.case_sensitive),
            whole_word: on(self.query.whole_word),
            include_ignored: on(self.query.include_ignored),
            include: Some(parse_globs(&self.query.include)).filter(|g| !g.is_empty()),
            exclude: Some(parse_globs(&self.query.exclude)).filter(|g| !g.is_empty()),
            max_results: Some(MAX_RESULTS),
        }
    }
}

pub struct SearchModel {
    workbench: Client,
    project: Option<String>,
    query: Query,
    status: Status,
    results: Option<Found>,
    /// What the daemon is searching for.
    running: Option<Request>,
    /// Search again once the daemon has answered.
    waiting: bool,
    /// The panel is on screen.
    visible: bool,
    /// The project changed while the panel was hidden.
    stale: bool,
    debounce: Option<Task<()>>,
}

impl SearchModel {
    pub fn new(index: &Entity<ProjectIndex>, workbench: Client, cx: &mut Context<Self>) -> Self {
        cx.observe(index, |this, index, cx| {
            let project = index.read(cx).selected().map(str::to_string);
            this.follow(project, cx);
        })
        .detach();
        Self {
            workbench,
            project: index.read(cx).selected().map(str::to_string),
            query: Query::default(),
            status: Status::default(),
            results: None,
            running: None,
            waiting: false,
            visible: false,
            stale: false,
            debounce: None,
        }
    }

    pub fn has_project(&self) -> bool {
        self.project.is_some()
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn results(&self) -> Option<&Found> {
        self.results.as_ref()
    }

    /// Changes the query and searches once the user pauses.
    pub fn edit(&mut self, change: impl FnOnce(&mut Query), cx: &mut Context<Self>) {
        let mut query = self.query.clone();
        change(&mut query);
        if query.scope != self.query.scope {
            self.results = None;
        }
        if !assign(&mut self.query, query) {
            return;
        }
        self.debounce = None;
        if self.current().is_some() {
            self.status = Status::Searching;
            self.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                this.update(cx, |this, cx| this.send(cx)).ok();
            }));
        } else {
            self.reset();
        }
        cx.notify();
    }

    /// Searches now, also for what was just searched.
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        if self.current().is_some() {
            self.status = Status::Searching;
            self.send(cx);
            cx.notify();
        }
    }

    /// The panel came on screen or left it. Another project's files are
    /// searched only once someone looks.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible && self.stale {
            self.submit(cx);
        }
    }

    fn follow(&mut self, project: Option<String>, cx: &mut Context<Self>) {
        if !assign(&mut self.project, project) {
            return;
        }
        self.debounce = None;
        self.reset();
        if self.visible {
            self.submit(cx);
        } else {
            self.stale = true;
        }
        cx.notify();
    }

    fn reset(&mut self) {
        self.results = None;
        self.status = Status::Idle;
    }

    /// The search the query asks for.
    fn current(&self) -> Option<Request> {
        let project = self.project.clone()?;
        (!self.query.is_blank()).then(|| Request {
            project,
            query: self.query.clone(),
        })
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.begin() else {
            return;
        };
        let client = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let params = request.params();
            let outcome = cx
                .background_spawn(async move {
                    match request.query.scope {
                        Scope::Text => client
                            .request::<FilesystemProjectContentSearch>(&params)
                            .await
                            .map(Found::from),
                        Scope::Names => client
                            .request::<FilesystemProjectEntriesSearch>(&params)
                            .await
                            .map(Found::from),
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.finish(outcome) {
                    this.send(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The request to send now; none while the daemon is still searching.
    fn begin(&mut self) -> Option<Request> {
        self.stale = false;
        let request = self.current()?;
        if let Some(running) = &self.running {
            self.waiting = *running != request;
            return None;
        }
        self.running = Some(request.clone());
        Some(request)
    }

    /// Takes the answer to the running search; true when a newer query waited
    /// for it.
    fn finish(&mut self, outcome: Result<Found, ClientError>) -> bool {
        let answered = self.running.take();
        let waited = std::mem::take(&mut self.waiting);
        if answered.is_none() || answered != self.current() {
            return waited;
        }
        self.debounce = None;
        (self.results, self.status) = match outcome {
            Ok(results) => (Some(results), Status::Idle),
            Err(error) => (None, failure(&error)),
        };
        false
    }
}

/// An invalid pattern is the user's to correct; anything else is a failure.
fn failure(error: &ClientError) -> Status {
    let ClientError::Protocol {
        message, details, ..
    } = error
    else {
        return Status::Failed(error.to_string());
    };
    if details.get("code").and_then(|code| code.as_str()) != Some("INVALID_SEARCH_PATTERN") {
        return Status::Failed(message.clone());
    }
    Status::InvalidPattern(match details.get("column").and_then(|c| c.as_u64()) {
        Some(column) => format!("{message} (column {column})"),
        None => message.clone(),
    })
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
