//! `GET /api/client-config`: where the server is and how it is doing.

use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use nerve_contracts::{ExternalEditorStatuses, ExternalTerminalStatus, IrohStatus, TunnelStatus};
use serde_json::{Value, json};

use crate::http::error::json_response;
use crate::iroh::IrohService;
use crate::lifecycle::VERSION;
use crate::network::Network;
use crate::tunnel::TunnelService;

/// The programs `project.openEditor` and `project.openTerminal` can start
/// (the file and git services).
pub trait DesktopTools: Send + Sync {
    fn editors(&self) -> ExternalEditorStatuses;
    fn terminal(&self) -> ExternalTerminalStatus;
}

/// Until the file and git services say what they found, nothing can be opened.
pub struct NoDesktopTools;

impl DesktopTools for NoDesktopTools {
    fn editors(&self) -> ExternalEditorStatuses {
        let none = json!({ "available": false });
        serde_json::from_value(json!({ "vscode": none, "zed": none }))
            .unwrap_or_else(|_| unreachable!("an unavailable editor is a valid status"))
    }

    fn terminal(&self) -> ExternalTerminalStatus {
        ExternalTerminalStatus {
            available: false,
            source: None,
            executable: None,
            error: None,
        }
    }
}

pub struct ClientConfig {
    pub daemon_id: String,
    pub started_at: String,
    /// The bound `host:port`.
    pub address: String,
    pub home: String,
    pub user_home: String,
    pub sqlite: String,
    pub containment: Value,
    pub network: Arc<Network>,
    /// Bound once the tunnel starts, after the routes exist.
    pub tunnel: Arc<OnceLock<TunnelService>>,
    pub iroh: Arc<OnceLock<IrohService>>,
    pub desktop: Arc<dyn DesktopTools>,
}

impl ClientConfig {
    fn status(&self) -> Value {
        let tunnel = self.tunnel.get();
        let tunnel = tunnel.map_or(TunnelStatus::Off, TunnelService::status);
        let mut status = json!({
            "daemonId": self.daemon_id,
            "version": VERSION,
            "startedAt": self.started_at,
            "dataDir": self.home,
            "tunnel": tunnel,
            "iroh": self.iroh.get().map_or(IrohStatus::Off, IrohService::status),
            "storage": {
                "home": self.home,
                "userHome": self.user_home,
                "sqlitePath": self.sqlite,
                "indexHealthy": true,
            },
            "runtime": {
                "python": { "available": false, "source": "unavailable" },
                "editors": self.desktop.editors(),
                "terminal": self.desktop.terminal(),
            },
            "resourceContainment": self.containment,
        });
        if let Some(https) = self.network.mobile_https() {
            status["mobileHttps"] = json!({
                "port": https.https_port,
                "url": https.app_url(&https.primary_host),
                "caCertUrl": https.ca_cert_url(&https.primary_host),
            });
        }
        status
    }
}

pub fn router(config: ClientConfig) -> Router {
    Router::new()
        .route("/api/client-config", get(client_config))
        .with_state(Arc::new(config))
}

async fn client_config(State(config): State<Arc<ClientConfig>>) -> Response {
    let url = format!("http://{}", config.address);
    let body = json!({
        "url": url,
        "wsUrl": format!("ws://{}/ws", config.address),
        "status": config.status(),
    });
    json_response(StatusCode::OK, &body)
}
