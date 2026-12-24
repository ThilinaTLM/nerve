//! The composition root: builds the services once storage is ready and returns
//! the full router.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::middleware::from_fn_with_state;

use crate::access::service::AccessService;
use crate::daemon::{Stop, Storage};
use crate::http::auth::{self, ApiGate};
use crate::http::static_files::StaticFiles;
use crate::http::{boot, routes};
use crate::lifecycle::startup::Controls;

pub struct Shell {
    home: PathBuf,
    gate: ApiGate,
    access: Option<Arc<AccessService>>,
    files: Arc<StaticFiles>,
    controls: OnceLock<Arc<dyn Controls>>,
    storage: OnceLock<nerve_storage::db::Db>,
}

impl Shell {
    pub fn new(
        home: PathBuf,
        gate: ApiGate,
        access: Option<Arc<AccessService>>,
        files: Arc<StaticFiles>,
    ) -> Self {
        Shell {
            home,
            gate,
            access,
            files,
            controls: OnceLock::new(),
            storage: OnceLock::new(),
        }
    }

    pub fn set_controls(&self, controls: Arc<dyn Controls>) {
        let _ = self.controls.set(controls);
    }

    pub async fn mount(&self, storage: Storage, _stop: Stop) -> anyhow::Result<Router> {
        let controls = self
            .controls
            .get()
            .ok_or_else(|| anyhow::anyhow!("the lifecycle controls are missing"))?;
        let _ = self.storage.set(storage.db);
        tracing::info!(home = %self.home.display(), "storage is ready");
        let mut router = boot::lifecycle_routes(controls.clone());
        if let Some(access) = &self.access {
            router = router.merge(routes::access::router(access.clone()));
        }
        Ok(router
            .fallback_service(boot::static_router(self.files.clone(), self.access.clone()))
            .layer(from_fn_with_state(self.gate.clone(), auth::require)))
    }

    pub async fn shutdown(&self) {
        if let Some(db) = self.storage.get() {
            db.close();
        }
    }
}
