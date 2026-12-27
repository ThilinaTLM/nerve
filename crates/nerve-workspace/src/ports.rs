//! What this crate calls in other crates.

use std::path::PathBuf;

use async_trait::async_trait;
use nerve_contracts::{Project, SystemNoticeTaskResultTask, TaskOutcome};
use serde_json::Value;

use crate::ServiceError;

/// Client notices, in call order and best effort. Services never subscribe to them.
pub trait Notices: Send + Sync {
    fn publish(&self, kind: &str, data: Value);
    /// Not replayed and dropped under pressure: live launch output.
    fn publish_ephemeral(&self, kind: &str, data: Value);
}

/// Performance counters; they do nothing unless diagnostics are enabled.
pub trait Counters: Send + Sync {
    fn count(&self, name: &str, amount: u64);
    fn duration(&self, name: &str, milliseconds: f64);
}

pub struct NoCounters;

impl Counters for NoCounters {
    fn count(&self, _name: &str, _amount: u64) {}
    fn duration(&self, _name: &str, _milliseconds: f64) {}
}

/// Registered projects.
pub trait Projects: Send + Sync {
    fn get(&self, id: &str) -> Option<Project>;
    fn list(&self) -> Vec<Project>;
}

/// The result of work a conversation started, delivered as a `task_result` notice that
/// wakes the conversation when it is idle.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskNotice {
    pub producer: String,
    pub task: SystemNoticeTaskResultTask,
    pub outcome: TaskOutcome,
    pub text: String,
}

#[async_trait]
pub trait ConversationNotices: Send + Sync {
    async fn enqueue_task_result(
        &self,
        conversation_id: &str,
        notice: TaskNotice,
    ) -> Result<(), ServiceError>;
}

/// The capture files of a finished or running process.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputFiles {
    pub combined: Option<PathBuf>,
    pub stdout: Option<PathBuf>,
    pub stderr: Option<PathBuf>,
}

/// Model-facing projections of process output (`nerve-tools`).
#[async_trait]
pub trait OutputProjection: Send + Sync {
    async fn project_output(
        &self,
        files: &OutputFiles,
        status: &str,
        exit_code: Option<i64>,
    ) -> Result<String, ServiceError>;

    async fn project_output_page(
        &self,
        files: &OutputFiles,
        status: &str,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<String, ServiceError>;
}
