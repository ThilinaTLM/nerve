//! Mirrors the downloads of speech and dictation models (their runtime downloads with
//! them) in the Activity inbox.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use nerve_compat::number;
use nerve_contracts::{ActivityProgress, PackInstallStatus, PackKind, PackState};

use super::Packs;
use crate::ServiceError;
use crate::activity::{Activities, ActivityActions, ActivityHandle, ActivityStart, Progress};

type Handles = Arc<Mutex<HashMap<String, ActivityHandle>>>;

struct DownloadActions {
    packs: Packs,
    pack_id: String,
    title: String,
    handles: Handles,
}

#[async_trait]
impl ActivityActions for DownloadActions {
    fn can_cancel(&self) -> bool {
        true
    }

    fn can_retry(&self) -> bool {
        true
    }

    async fn cancel(&self) -> Result<bool, ServiceError> {
        self.packs.cancel(&self.pack_id)?;
        Ok(true)
    }

    async fn retry(&self) -> Result<String, ServiceError> {
        self.packs.install(&self.pack_id)?;
        let handles = self.handles.lock().unwrap_or_else(PoisonError::into_inner);
        handles
            .get(&self.pack_id)
            .map(|handle| handle.id().to_owned())
            .ok_or_else(|| ServiceError::internal(format!("{} did not start.", self.title)))
    }
}

pub struct PackActivity {
    activities: Activities,
    handles: Handles,
}

fn megabytes(bytes: u64) -> String {
    let value = number::math_round(bytes as f64 / 1_000_000.0);
    format!("{} MB", number::to_js_string(value))
}

impl PackActivity {
    pub fn new(activities: Activities) -> Self {
        Self {
            activities,
            handles: Handles::default(),
        }
    }

    pub fn report(&self, packs: &Packs, pack: &PackState) {
        if pack.kind == PackKind::Runtime {
            return;
        }
        let mut handles = self.handles.lock().unwrap_or_else(PoisonError::into_inner);
        if pack.status == PackInstallStatus::Downloading {
            let handle = match handles.get(&pack.id) {
                Some(handle) => handle.clone(),
                None => {
                    // The Settings page that owns the model.
                    let page = if pack.kind == PackKind::TranscriptionModel {
                        "dictation"
                    } else {
                        "read-aloud"
                    };
                    let started = self.activities.start(
                        ActivityStart {
                            kind: "packs.install".to_owned(),
                            title: format!("Download {}", pack.title),
                            settings_page: Some(page.to_owned()),
                            ..Default::default()
                        },
                        Arc::new(DownloadActions {
                            packs: packs.clone(),
                            pack_id: pack.id.clone(),
                            title: pack.title.clone(),
                            handles: self.handles.clone(),
                        }),
                    );
                    // Fails only once the server is stopping.
                    let Ok(handle) = started else {
                        return;
                    };
                    handles.insert(pack.id.clone(), handle.clone());
                    handle
                }
            };
            let total = pack.total_download_bytes;
            let received = pack.received_bytes.unwrap_or(0).min(total);
            handle.progress(Progress {
                message: Some(format!("{} of {}", megabytes(received), megabytes(total))),
                progress: (total > 0).then_some(ActivityProgress {
                    completed: received as f64,
                    total: total as f64,
                }),
                ..Default::default()
            });
            return;
        }
        let Some(handle) = handles.remove(&pack.id) else {
            return;
        };
        match pack.status {
            PackInstallStatus::Installed => handle.succeed(),
            PackInstallStatus::Failed => handle.fail(
                pack.error
                    .clone()
                    .unwrap_or_else(|| "The download failed.".to_owned()),
            ),
            _ => handle.cancelled(),
        }
    }
}
