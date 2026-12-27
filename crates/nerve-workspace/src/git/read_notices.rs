//! Bell notices for repositories the Git workspace cannot read: one per failing
//! repository, removed once it reads again or disappears.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use nerve_contracts::{ActivityScope, GitProjectReadError};

use super::activity::{GitNotice, GitNoticePort};
use super::read_errors::is_transient_read_error;

type ProjectName = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct GitReadNotices {
    notices: Arc<dyn GitNoticePort>,
    project_name: ProjectName,
    /// By project: notice id to the text last reported.
    shown: Mutex<HashMap<String, Vec<(String, String)>>>,
}

impl GitReadNotices {
    pub fn new(
        notices: Arc<dyn GitNoticePort>,
        project_name: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            notices,
            project_name: Box::new(project_name),
            shown: Mutex::default(),
        }
    }

    /// The project's complete current read errors.
    pub fn report(&self, project_id: &str, errors: &[GitProjectReadError]) {
        let project_name = (self.project_name)(project_id);
        let mut all = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = all.remove(project_id).unwrap_or_default();
        let mut next: Vec<(String, String)> = Vec::new();
        for error in errors {
            if is_transient_read_error(&error.category) {
                continue;
            }
            let id = format!("activity_git_read_{project_id}_{}", error.repo);
            let name = if error.repo == "." {
                project_name.clone().unwrap_or_else(|| "repository".into())
            } else {
                error
                    .repo
                    .split(['\\', '/'])
                    .rfind(|part| !part.is_empty())
                    .unwrap_or(&error.repo)
                    .to_owned()
            };
            let title = format!("Couldn't read {name}");
            let text = format!("{title}\0{}", error.message);
            let unchanged = shown.iter().any(|(old, was)| *old == id && *was == text);
            next.retain(|(other, _)| *other != id);
            next.push((id.clone(), text));
            if unchanged {
                continue;
            }
            self.notices.report_notice(GitNotice {
                id,
                kind: "git.read-error",
                title,
                message: error.message.clone(),
                scope: ActivityScope {
                    project_id: Some(project_id.to_owned()),
                    project_name: project_name.clone(),
                    repository_path: Some(error.repo.clone()),
                },
            });
        }
        for (id, _) in &shown {
            if !next.iter().any(|(kept, _)| kept == id) {
                self.notices.remove_notice(id);
            }
        }
        if !next.is_empty() {
            all.insert(project_id.to_owned(), next);
        }
    }
}

#[cfg(test)]
#[path = "tests/read_notices.rs"]
mod tests;
