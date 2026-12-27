//! What git reports to Activity. The activity inbox belongs to the workbench services; these
//! traits are the part git needs, so that tests can watch it.

use std::sync::Arc;

use nerve_contracts::{ActivityProgress, ActivityScope};
use nerve_git::cli::SafeFailure;

use crate::ServiceError;
use crate::activity::{Activities, ActivityActions, ActivityHandle, ActivityStart, Progress};

/// The producer's side of one git activity.
pub trait GitActivity: Send + Sync {
    fn id(&self) -> &str;
    fn progress(&self, patch: Progress);
    /// A line of git's progress output; its bar, or none, replaces the old one.
    fn progress_line(&self, phase: String, bar: Option<ActivityProgress>);
    fn succeed(&self);
    fn fail(&self, failure: &SafeFailure);
    fn cancelled(&self);
    fn interrupt(&self);
}

pub trait GitActivities: Send + Sync {
    fn start(
        &self,
        input: ActivityStart,
        actions: Arc<dyn ActivityActions>,
    ) -> Result<Arc<dyn GitActivity>, ServiceError>;
}

/// A bell notice about a repository; it stays until removed.
#[derive(Clone, Debug, PartialEq)]
pub struct GitNotice {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub message: String,
    pub scope: ActivityScope,
}

pub trait GitNoticePort: Send + Sync {
    fn report_notice(&self, notice: GitNotice);
    fn remove_notice(&self, id: &str);
}

impl GitActivity for ActivityHandle {
    fn id(&self) -> &str {
        ActivityHandle::id(self)
    }
    fn progress(&self, patch: Progress) {
        ActivityHandle::progress(self, patch);
    }
    fn progress_line(&self, phase: String, bar: Option<ActivityProgress>) {
        ActivityHandle::progress_line(self, phase, bar);
    }
    fn succeed(&self) {
        ActivityHandle::succeed(self);
    }
    fn fail(&self, failure: &SafeFailure) {
        ActivityHandle::fail_as(self, &failure.category, failure.message);
    }
    fn cancelled(&self) {
        ActivityHandle::cancelled(self);
    }
    fn interrupt(&self) {
        ActivityHandle::interrupt(self);
    }
}

impl GitActivities for Activities {
    fn start(
        &self,
        input: ActivityStart,
        actions: Arc<dyn ActivityActions>,
    ) -> Result<Arc<dyn GitActivity>, ServiceError> {
        Ok(Arc::new(Activities::start(self, input, actions)?))
    }
}
