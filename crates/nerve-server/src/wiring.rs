//! The composition root: builds the services once storage is ready and returns
//! the full router.

use crate::shutdown::Steps;
use crate::ws::hub::Hub;
use nerve_config::home::HomeSettings;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use axum::Router;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::routing::any;
use nerve_contracts::Device;
use nerve_core::store::conversations;
use nerve_protocol::ports::NoticeSink;
use nerve_storage::db::DbError;
use nerve_storage::paths::{HomePaths, user_home};
use serde_json::{Value, json};
use tokio_util::task::TaskTracker;

use crate::access::service::{AccessNotifier, AccessService};
use crate::daemon::{Stop, Storage};
use crate::diagnostics::crash;
use crate::diagnostics::layer::LogSink;
use crate::diagnostics::log_store::LogStore;
use crate::diagnostics::performance::{self, Counts};
use crate::diagnostics::startup::Parts;
use crate::http::auth::{self, ApiGate};
use crate::http::routes::status::{ClientConfig, NoDesktopTools};
use crate::http::static_files::StaticFiles;
use crate::http::{boot, detach, routes};
use crate::lifecycle::startup::Controls;
use crate::network::Network;
use crate::services::{Environment, Services};
use crate::tunnel::TunnelService;
use crate::ws::upgrade;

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
    tunnel: Arc<OnceLock<TunnelService>>,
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
            tunnel: Arc::default(),
            services: OnceLock::new(),
        }
    }

    pub fn set_controls(&self, controls: Arc<dyn Controls>) {
        let _ = self.controls.set(controls);
    }

    pub async fn mount(
        &self,
        storage: Storage,
        stop: Stop,
        parts: &mut Parts,
    ) -> anyhow::Result<Router> {
        let controls = self
            .controls
            .get()
            .ok_or_else(|| anyhow::anyhow!("the lifecycle controls are missing"))?;
        let db = storage.db.clone();
        let _ = self.storage.set(db.clone());
        tracing::info!(home = %self.home.display(), "storage is ready");
        let mut router = boot::lifecycle_routes(controls.clone());
        if let Some(access) = &self.access {
            router = router.merge(routes::access::router(access.clone()));
        }
        // The documents as the migration left them.
        let logging = crate::config::saved_settings(&self.home).await?.logging;
        let retention = logging.retention_days as u64;
        if let Err(error) = crash::prune(&self.home, retention) {
            tracing::warn!(%error, "crash report retention failed");
        }
        router = match &self.logs {
            Some(sink) => {
                let store = LogStore::open(self.home.join("logs"), retention)
                    .await?
                    .with_level(logging.level);
                let _ = sink.set(store.clone());
                router.merge(routes::logs::router(store))
            }
            None => router
                .route("/api/logs", any(logs_off))
                .route("/api/logs/{*rest}", any(logs_off)),
        };
        parts.end("logs");
        let (services, channels) = Services::start(
            &self.environment,
            storage,
            self.gate.clone(),
            self.changes.clone(),
            stop.token(),
            self.access.clone(),
            parts,
        )
        .await?;
        if let Some(access) = &self.access {
            // Without this, pairing codes carry no links and devices change unannounced.
            let notices = Arc::new(DeviceNotices(services.hub.clone()));
            access.bind(notices, self.network.clone());
        }
        let settings_health = services.settings_health(&self.home);
        let accounts = services.accounts.clone();
        let records = routes::records::router(db.clone(), services.engine.clone());
        let client_config = routes::status::router(ClientConfig {
            desktop: services.desktop_tools(),
            ..self.client_config()
        });
        if self.environment.performance {
            let counts = Arc::new(StateCounts {
                db,
                engine: services.engine.clone(),
                launches: services.launches(),
            });
            performance::start(&self.home, counts, stop.token());
        }
        router = router.merge(services.workbench_routes());
        let _ = self.services.set(services);
        Ok(router
            .merge(records)
            .merge(routes::upgrade_reports::router(self.home.clone()))
            .merge(client_config)
            .merge(routes::auth::router(accounts))
            .merge(routes::settings_health::router(settings_health))
            .merge(upgrade::router(channels))
            .merge(routes::mobile::router(self.network.mobile_https()))
            .fallback_service(boot::static_router(self.files.clone(), self.access.clone()))
            .layer(from_fn_with_state(self.changes.clone(), detach::mutations))
            .layer(from_fn_with_state(self.gate.clone(), auth::require)))
    }

    fn client_config(&self) -> ClientConfig {
        let environment = &self.environment;
        let paths = HomePaths::new(&self.home);
        ClientConfig {
            daemon_id: environment.daemon_id.clone(),
            started_at: environment.started_at.clone(),
            address: environment.address.clone(),
            home: paths.home.display().to_string(),
            user_home: user_home().display().to_string(),
            sqlite: paths.sqlite.display().to_string(),
            application_logs: self.logs.is_some(),
            containment: environment.containment.clone(),
            network: self.network.clone(),
            tunnel: self.tunnel.clone(),
            desktop: Arc::new(NoDesktopTools),
        }
    }

    /// Who hears of the tunnel and where its settings are, once storage is ready.
    pub fn tunnel_context(&self) -> Option<(HomeSettings, Arc<Hub>)> {
        let services = self.services.get()?;
        Some((services.settings.clone(), services.hub.clone()))
    }

    /// Settings saves apply the tunnel.
    pub fn bind_tunnel(&self, tunnel: TunnelService) {
        let _ = self.tunnel.set(tunnel.clone());
        if let Some(services) = self.services.get() {
            services.effects.bind_tunnel(tunnel);
        }
    }

    pub async fn shutdown(&self, steps: &Steps) {
        if let Some(services) = self.services.get() {
            services.shutdown(steps).await;
        }
        self.changes.close();
        steps.run("changes", self.changes.wait()).await;
        if let Some(store) = self.logs.as_ref().and_then(|sink| sink.get()) {
            steps.run("logs", store.flush()).await;
        }
        if let Some(db) = self.storage.get() {
            steps.run("database", async { db.close() }).await;
        }
    }
}

/// What performance samples count.
struct StateCounts {
    db: nerve_storage::db::Db,
    engine: nerve_core::Engine,
    launches: nerve_workspace::launches::Launches,
}

#[async_trait]
impl Counts for StateCounts {
    async fn counts(&self) -> Value {
        let projects = self.engine.list_projects().await.map(|p| p.len());
        let conversations = self.db.call(|session| {
            let found = conversations::identities(session.conn());
            Ok::<_, DbError>(found.map(|found| found.len()).unwrap_or_default())
        });
        json!({
            "projects": projects.unwrap_or_default(),
            "conversations": conversations.await.unwrap_or_default(),
            "launches": self.launches.list(None, None).len(),
        })
    }
}

/// Tells open pages when the paired devices change.
struct DeviceNotices(Arc<Hub>);

impl AccessNotifier for DeviceNotices {
    fn device_paired(&self, device: &Device) {
        let data = json!({ "device": device });
        self.0.publish("access.device_paired", data);
    }

    fn device_revoked(&self, id: &str, reason: &'static str) {
        let data = json!({ "deviceId": id, "reason": reason });
        self.0.publish("access.device_revoked", data);
    }

    /// The access service holds the token itself.
    fn local_token_rotated(&self, _token: &str) {}
}

/// The reply of an unknown route, byte for byte the reference's.
async fn logs_off() -> impl axum::response::IntoResponse {
    let kind = "text/plain; charset=UTF-8";
    let headers = [(axum::http::header::CONTENT_TYPE, kind)];
    (StatusCode::NOT_FOUND, headers, "404 Not Found")
}
