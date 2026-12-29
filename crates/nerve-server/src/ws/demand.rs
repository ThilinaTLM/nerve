//! What a workbench connection asked to hear about. Project notices follow the
//! socket's filesystem monitor, pull request, issue and Git workspace demand.

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;

#[derive(Default)]
struct Sets {
    projects: HashSet<String>,
    pull_requests: HashSet<(String, String)>,
    issues: HashSet<(String, String)>,
    workspaces: HashSet<String>,
}

#[derive(Default)]
pub struct Demand(Mutex<Sets>);

impl Demand {
    fn sets(&self) -> MutexGuard<'_, Sets> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads the demand a client's frame declares; anything else is ignored.
    pub fn receive(&self, frame: &str) {
        if !frame.contains("\"request\"") {
            return;
        }
        let Ok(message) = serde_json::from_str::<Value>(frame) else {
            return;
        };
        if message["kind"] != "request" {
            return;
        }
        let params = &message["data"]["params"];
        let Some(project) = params["projectId"].as_str() else {
            return;
        };
        let method = message["data"]["method"].as_str().unwrap_or_default();
        let mut sets = self.sets();
        match method {
            "filesystem.project.monitor.sync" => {
                sets.projects.insert(project.to_owned());
            }
            "filesystem.project.monitor.clear" => {
                sets.projects.remove(project);
            }
            "git.workspace.watch.clear" => {
                sets.workspaces.remove(project);
            }
            "git.workspace.watch.sync" => {
                // A sync that releases all demand is as good as a clear.
                let detail = params["detail"].as_array().is_some_and(|d| !d.is_empty());
                let hint = !matches!(&params["hint"], Value::Null | Value::Bool(false));
                if params["visible"] == false && !detail && !hint {
                    sets.workspaces.remove(project);
                } else {
                    sets.workspaces.insert(project.to_owned());
                }
            }
            _ => {}
        }
        if let Some(repo) = params["repo"].as_str() {
            let key = (project.to_owned(), repo.to_owned());
            match method {
                "github.pr.watch.sync" => sets.pull_requests.insert(key),
                "github.pr.watch.clear" => sets.pull_requests.remove(&key),
                "github.issue.watch.sync" => sets.issues.insert(key),
                "github.issue.watch.clear" => sets.issues.remove(&key),
                _ => false,
            };
        }
    }

    /// Whether the connection is told this notice.
    pub fn accepts(&self, event_type: &str, data: &Value) -> bool {
        let project = data["projectId"].as_str();
        match event_type {
            "filesystem.project.changed" => {
                project.is_some_and(|id| self.sets().projects.contains(id))
            }
            "git.workspace.changed" => {
                project.is_some_and(|id| self.sets().workspaces.contains(id))
            }
            "github.pr.changed" | "github.issue.changed" => project
                .zip(data["repo"].as_str())
                .is_some_and(|(id, repo)| {
                    let key = (id.to_owned(), repo.to_owned());
                    let sets = self.sets();
                    if event_type == "github.pr.changed" {
                        sets.pull_requests.contains(&key)
                    } else {
                        sets.issues.contains(&key)
                    }
                }),
            // Repository invalidations feed the server's workspace store only.
            _ => !event_type.starts_with("git.repository."),
        }
    }
}

#[cfg(test)]
#[path = "tests/demand.rs"]
mod tests;
