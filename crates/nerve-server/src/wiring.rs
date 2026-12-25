//! The composition root: builds the services once storage is ready and returns
//! the full router.

use crate::ws::hub::Hub;
use nerve_config::home::HomeSettings;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::routing::any;
use tokio_util::task::TaskTracker;

use crate::access::service::AccessService;
use crate::daemon::{Stop, Storage};
use crate::diagnostics::crash;
use crate::diagnostics::layer::LogSink;
use crate::diagnostics::log_store::LogStore;
use crate::http::auth::{self, ApiGate};
use crate::http::static_files::StaticFiles;
use crate::http::{boot, detach, routes};
use crate::lifecycle::startup::Controls;
use crate::network::Network;
use crate::services::{Environment, Services};
use crate::ws::upgrade;

/// `logging.retentionDays`, until area 04 reads the saved setting.
const RETENTION_DAYS: u64 = 14;

pub struct Shell {
    home: PathBuf,
    gate: ApiGate,
    access: Option<Arc<AccessService>>,
    files: Arc<StaticFiles>,
    /// `None` with application logging off.
    logs: Option<LogSink>,
    network: Arc<Network>,
    /// Changes that outlive their client.
    changes: TaskTracker,
    environment: Environment,
    controls: OnceLock<Arc<dyn Controls>>,
    storage: OnceLock<nerve_storage::db::Db>,
    services: OnceLock<Services>,
}

impl Shell {
    pub fn new(
        home: PathBuf,
        gate: ApiGate,
        access: Option<Arc<AccessService>>,
        files: Arc<StaticFiles>,
        logs: Option<LogSink>,
        network: Arc<Network>,
        environment: Environment,
    ) -> Self {
        Shell {
            home,
            gate,
            access,
            files,
            logs,
            network,
            changes: TaskTracker::new(),
            environment,
            controls: OnceLock::new(),
            storage: OnceLock::new(),
            services: OnceLock::new(),
        }
    }

    pub fn set_controls(&self, controls: Arc<dyn Controls>) {
        let _ = self.controls.set(controls);
    }

    pub async fn mount(&self, storage: Storage, stop: Stop) -> anyhow::Result<Router> {
        let controls = self
            .controls
            .get()
            .ok_or_else(|| anyhow::anyhow!("the lifecycle controls are missing"))?;
        let _ = self.storage.set(storage.db.clone());
        tracing::info!(home = %self.home.display(), "storage is ready");
        let mut router = boot::lifecycle_routes(controls.clone());
        if let Some(access) = &self.access {
            router = router.merge(routes::access::router(access.clone()));
        }
        if let Err(error) = crash::prune(&self.home, RETENTION_DAYS) {
            tracing::warn!(%error, "crash report retention failed");
        }
        router = match &self.logs {
            Some(sink) => {
                let store = LogStore::open(self.home.join("logs")).await?;
                let _ = sink.set(store.clone());
                router.merge(routes::logs::router(store))
            }
            None => router
                .route("/api/logs", any(StatusCode::NOT_FOUND))
                .route("/api/logs/{*rest}", any(StatusCode::NOT_FOUND)),
        };
        let (services, channels) = Services::start(
            &self.environment,
            storage.db,
            self.gate.clone(),
            self.changes.clone(),
            stop.token(),
            self.access.clone(),
        )
        .await?;
        let accounts = services.accounts.clone();
        let _ = self.services.set(services);
        Ok(router
            .merge(routes::auth::router(accounts))
            .merge(upgrade::router(channels))
            .merge(routes::mobile::router(self.network.mobile_https()))
            .fallback_service(boot::static_router(self.files.clone(), self.access.clone()))
            .layer(from_fn_with_state(self.changes.clone(), detach::mutations))
            .layer(from_fn_with_state(self.gate.clone(), auth::require)))
    }

    /// Who hears of the tunnel and where its settings are, once storage is ready.
    pub fn tunnel_context(&self) -> Option<(HomeSettings, Arc<Hub>)> {
        let services = self.services.get()?;
        Some((services.settings.clone(), services.hub.clone()))
    }

    pub async fn shutdown(&self) {
        if let Some(services) = self.services.get() {
            services.shutdown().await;
        }
        self.changes.close();
        self.changes.wait().await;
        if let Some(store) = self.logs.as_ref().and_then(|sink| sink.get()) {
            store.flush().await;
        }
        if let Some(db) = self.storage.get() {
            db.close();
        }
    }
}
