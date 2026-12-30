//! The composition root: builds the services once storage is ready and returns
//! the full router.

use crate::shutdown::Steps;
use crate::ws::hub::Hub;
use nerve_config::home::HomeSettings;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::middleware::from_fn_with_state;
use nerve_contracts::Device;
use nerve_protocol::ports::NoticeSink;
use nerve_storage::paths::{HomePaths, user_home};
use serde_json::json;
use tokio_util::task::TaskTracker;

use crate::access::service::{AccessNotifier, AccessService};
use crate::daemon::{Stop, Storage};
use crate::diagnostics::crash;
use crate::diagnostics::logging;
use crate::diagnostics::startup::Parts;
use crate::http::auth::{self, ApiGate};
use crate::http::routes::status::{ClientConfig, NoDesktopTools};
use crate::http::static_files::StaticFiles;
use crate::http::{boot, detach, routes};
use crate::iroh::IrohService;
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
    network: Arc<Network>,
    /// Changes that outlive their client.
    changes: TaskTracker,
    environment: Environment,
    controls: OnceLock<Arc<dyn Controls>>,
    storage: OnceLock<nerve_storage::db::Db>,
    tunnel: Arc<OnceLock<TunnelService>>,
    iroh: Arc<OnceLock<IrohService>>,
    services: OnceLock<Services>,
}

impl Shell {
    pub fn new(
        home: PathBuf,
        gate: ApiGate,
        access: Option<Arc<AccessService>>,
        files: Arc<StaticFiles>,
        network: Arc<Network>,
        environment: Environment,
    ) -> Self {
        Shell {
            home,
            gate,
            access,
            files,
            network,
            changes: TaskTracker::new(),
            environment,
            controls: OnceLock::new(),
            storage: OnceLock::new(),
            tunnel: Arc::default(),
            iroh: Arc::default(),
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
        logging::FILE.open(&self.home);
        // The documents as the migration left them.
        let saved = crate::config::saved_settings(&self.home).await?;
        let retention = saved.logging.retention_days;
        if let Err(error) = crash::prune(&self.home, retention) {
            tracing::warn!(%error, "crash report retention failed");
        }
        if let Err(error) = nerve_log::prune(&self.home, retention) {
            tracing::warn!(%error, "log retention failed");
        }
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
            containment: environment.containment.clone(),
            network: self.network.clone(),
            tunnel: self.tunnel.clone(),
            iroh: self.iroh.clone(),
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

    /// The access service, unless the home has no usable token.
    pub fn access(&self) -> Option<Arc<AccessService>> {
        self.access.clone()
    }

    /// Settings saves apply iroh access.
    pub fn bind_iroh(&self, iroh: IrohService) {
        let _ = self.iroh.set(iroh.clone());
        if let Some(services) = self.services.get() {
            services.effects.bind_iroh(iroh);
        }
    }

    pub async fn shutdown(&self, steps: &Steps) {
        if let Some(services) = self.services.get() {
            services.shutdown(steps).await;
        }
        self.changes.close();
        steps.run("changes", self.changes.wait()).await;
        if let Some(db) = self.storage.get() {
            steps.run("database", async { db.close() }).await;
        }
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
