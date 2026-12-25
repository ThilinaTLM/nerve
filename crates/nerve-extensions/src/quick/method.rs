//! What a method is: it validates its arguments, names what it must be checked as and
//! then runs.

use super::error::{HostErrorCode, SdkError};
use super::registry::Registry;
use crate::runtime::ports::RunPorts;
use crate::script::MethodRisk;
use async_trait::async_trait;
use futures::future::BoxFuture;
use nerve_contracts::QuickScriptHostCallEdit;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, OnceLock};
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
    /// Filled by `run` with what the call's record shows beside its outcome.
    pub edit: EditDetail,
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
            edit: EditDetail::default(),
        }
    }
}

/// The change a call made to files, for its record.
pub type EditDetail = Arc<OnceLock<QuickScriptHostCallEdit>>;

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
#[derive(Clone)]
pub struct RunHost {
    pub cwd: PathBuf,
    /// The conversation's folder; artifacts go to its `quick-script` folder.
    pub conversation_dir: Option<PathBuf>,
    /// State of the extension namespaces; absent namespaces are usable.
    pub availability: BTreeMap<String, Availability>,
    /// What the runtime's own namespaces act through.
    pub ports: RunPorts,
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
                    "Artifacts are not available in this context.",
                )
            })
    }

    /// Replaces the media type an artifact is listed with, and answers the one it has.
    pub(crate) fn set_media_type(&self, handle: &str, media_type: Option<&str>) -> String {
        let mut report = self.report.lock().unwrap();
        let entry = report.artifacts.iter_mut().find(|a| a.handle == handle);
        match (entry, media_type) {
            (Some(entry), Some(media_type)) => {
                entry.media_type = media_type.to_owned();
                entry.media_type.clone()
            }
            (Some(entry), None) => entry.media_type.clone(),
            (None, media_type) => media_type.unwrap_or_default().to_owned(),
        }
    }

    /// Writes a plain file name into the artifact folder and lists it in the result.
    pub async fn write_artifact(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, SdkError> {
        let dir = self.artifact_dir()?;
        crate::runtime::artifacts::write_private(&dir, name, bytes)
            .await
            .map_err(|error| SdkError::new(HostErrorCode::BadRequest, error.to_string()))?;
        let path = dir.join(name);
        self.report_artifact(name, path.clone(), bytes);
        Ok(path)
    }

    /// Lists an artifact the run wrote or changed in the result.
    pub(crate) fn report_artifact(&self, name: &str, path: PathBuf, bytes: &[u8]) {
        let handle = format!("artifact:{name}");
        let media_type = crate::runtime::artifacts::media_type_for(name);
        let size = matches!(media_type, "image/png" | "image/jpeg")
            .then(|| nerve_media::image::image_info(bytes).ok())
            .flatten()
            .map(|info| (u64::from(info.width), u64::from(info.height)));
        let artifact = ArtifactReport {
            handle: handle.clone(),
            path,
            bytes: bytes.len() as u64,
            media_type: media_type.to_string(),
            size,
        };
        let mut report = self.report.lock().unwrap();
        match report.artifacts.iter_mut().find(|a| a.handle == handle) {
            Some(known) => *known = artifact,
            None => report.artifacts.push(artifact),
        }
    }
}
