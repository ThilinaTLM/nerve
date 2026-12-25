//! What a method is: it validates its arguments, names what it must be checked as and
//! then runs.

use super::error::{HostErrorCode, SdkError};
use super::registry::Registry;
use crate::script::MethodRisk;
use async_trait::async_trait;
use futures::future::BoxFuture;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// A check of one call as an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationCheck {
    /// `<namespace>.<path>`.
    pub operation: String,
    /// Normalized resources.
    pub targets: Vec<String>,
    pub risk: MethodRisk,
    /// Short label for the record (JQL, issue key, ...).
    pub summary: String,
}

/// A call checked as a direct tool (`web_fetch`, `read`/`write`/`edit` for files).
#[derive(Clone, Debug, PartialEq)]
pub struct DirectCheck {
    pub tool_name: String,
    pub args: Value,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NestedCheck {
    Operation(OperationCheck),
    Direct(DirectCheck),
}

impl NestedCheck {
    pub fn summary(&self) -> &str {
        match self {
            Self::Operation(check) => &check.summary,
            Self::Direct(check) => &check.summary,
        }
    }
}

pub struct PreparedCall {
    /// What the call is checked as; all must pass before it runs. Empty for calls
    /// with no external effect.
    pub checks: Vec<NestedCheck>,
    /// What a 403 refers to, e.g. `project APP`.
    pub resource: String,
    pub run: BoxFuture<'static, Result<Value, SdkError>>,
}

impl PreparedCall {
    /// A call with no checks.
    pub fn unchecked(
        resource: impl Into<String>,
        run: impl Future<Output = Result<Value, SdkError>> + Send + 'static,
    ) -> Self {
        Self {
            checks: Vec::new(),
            resource: resource.into(),
            run: Box::pin(run),
        }
    }
}

/// The implementation of one method.
#[async_trait]
pub trait Handler: Send + Sync {
    async fn prepare(&self, args: Vec<Value>, env: &Arc<RunEnv>) -> Result<PreparedCall, SdkError>;
}

/// Whether an extension's namespace can be used in this conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Availability {
    pub configured: bool,
    pub available: bool,
    pub reason: String,
    pub fix: String,
}

impl Availability {
    pub fn usable(&self) -> bool {
        self.configured && self.available
    }
}

/// A file the run wrote to the conversation artifact folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactReport {
    /// `artifact:<name>`.
    pub handle: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub media_type: String,
    /// Pixel size of PNG and JPEG artifacts, for previews.
    pub size: Option<(u64, u64)>,
}

/// What the run produced; appended to the tool result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Entities created: `SCRUM-6`, `comment 10023 on SCRUM-6`.
    pub created: Vec<String>,
    pub updated: Vec<String>,
    pub deleted: Vec<String>,
    /// Raw non-GET requests: `POST /rest/api/3/issue`.
    pub raw: Vec<String>,
    /// Free text extensions add.
    pub notes: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Report {
    pub artifacts: Vec<ArtifactReport>,
    pub changes: Changes,
}

/// What the conversation's run gives to method implementations.
pub struct RunHost {
    pub cwd: PathBuf,
    /// The conversation's folder; artifacts go to its `quick-script` folder.
    pub conversation_dir: Option<PathBuf>,
    /// State of the extension namespaces; absent namespaces are usable.
    pub availability: BTreeMap<String, Availability>,
}

/// One run of a script.
pub struct RunEnv {
    pub host: RunHost,
    pub registry: Arc<Registry>,
    /// Ends the run and every call in flight.
    pub cancel: CancellationToken,
    /// Characters of `sdk.*` text returned so far; discovery shares one budget per run.
    pub(crate) discovery_used: AtomicUsize,
    pub(crate) report: Mutex<Report>,
}

impl RunEnv {
    pub fn new(host: RunHost, registry: Arc<Registry>, cancel: CancellationToken) -> Arc<Self> {
        Arc::new(Self {
            host,
            registry,
            cancel,
            discovery_used: AtomicUsize::new(0),
            report: Mutex::default(),
        })
    }

    /// Records what the run changed.
    pub fn change(&self, record: impl FnOnce(&mut Changes)) {
        record(&mut self.report.lock().unwrap().changes);
    }

    pub fn artifact_dir(&self) -> Result<PathBuf, SdkError> {
        self.host
            .conversation_dir
            .as_ref()
            .map(|dir| dir.join("quick-script"))
            .ok_or_else(|| {
                SdkError::new(
                    HostErrorCode::BadRequest,
                    "Artifacts need a conversation folder.",
                )
            })
    }

    /// Writes a plain file name into the artifact folder and lists it in the result.
    pub async fn write_artifact(
        &self,
        name: &str,
        bytes: &[u8],
        media_type: &str,
    ) -> Result<PathBuf, SdkError> {
        let dir = self.artifact_dir()?;
        let failed =
            |error: std::io::Error| SdkError::new(HostErrorCode::BadRequest, error.to_string());
        tokio::fs::create_dir_all(&dir).await.map_err(failed)?;
        let path = dir.join(name);
        tokio::fs::write(&path, bytes).await.map_err(failed)?;
        let handle = format!("artifact:{name}");
        let mut report = self.report.lock().unwrap();
        report.artifacts.retain(|a| a.handle != handle);
        report.artifacts.push(ArtifactReport {
            handle,
            path: path.clone(),
            bytes: bytes.len() as u64,
            media_type: media_type.to_string(),
            size: None,
        });
        Ok(path)
    }
}
