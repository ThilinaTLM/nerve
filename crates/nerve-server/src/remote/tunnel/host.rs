//! The tunnel over this server: its listener, its settings and who hears of it.

use nerve_compat::json::WholeNumber as _;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nerve_config::home::HomeSettings;
use nerve_contracts::{RemoteAccessMethod, RemoteAccessState};
use tokio_util::sync::CancellationToken;

use super::tailscale::{Cli, Tailscale, locate};
use super::{TunnelHost, TunnelListener, TunnelService, Wanted};
use crate::http::app::Front;
use crate::http::listener;
use crate::network::Network;
use crate::remote::{Board, Transport, network};

/// The first certificate took about 35 s on a real tailnet; allow headroom.
const WARM_UP: Duration = Duration::from_secs(120);
const WARM_UP_ATTEMPT: Duration = Duration::from_secs(30);

/// The tunnel as one way of remote access.
pub struct TailscaleAccess {
    service: TunnelService,
    settings: HomeSettings,
}

impl TailscaleAccess {
    pub fn new(tunnel: ServerTunnel) -> Self {
        TailscaleAccess {
            settings: tunnel.settings.clone(),
            service: TunnelService::new(Arc::new(tunnel)),
        }
    }

    fn wanted(&self, enabled: bool) -> anyhow::Result<Wanted> {
        let network = network(&self.settings)?;
        let tailscale = &network["remoteAccess"]["tailscale"];
        Ok(Wanted {
            enabled,
            https_port: tailscale["httpsPort"].whole_u64().unwrap_or(443),
            listener_port: tailscale["listenerPort"]
                .whole_u64()
                .and_then(|port| u16::try_from(port).ok()),
        })
    }
}

#[async_trait]
impl Transport for TailscaleAccess {
    fn method(&self) -> RemoteAccessMethod {
        RemoteAccessMethod::Tailscale
    }

    async fn apply(&self, on: bool) {
        match self.wanted(on) {
            Ok(wanted) => self.service.apply(wanted).await,
            Err(error) => tracing::warn!(%error, "cannot read the Tailscale settings"),
        }
    }

    async fn close(&self) {
        self.service.close().await;
    }
}

pub struct ServerTunnel {
    pub front: Arc<Front>,
    pub network: Arc<Network>,
    pub board: Arc<Board>,
    pub settings: HomeSettings,
    pub stop: CancellationToken,
}

struct Listening {
    port: u16,
    stop: CancellationToken,
}

impl TunnelListener for Listening {
    fn port(&self) -> u16 {
        self.port
    }

    fn close(&self) {
        self.stop.cancel();
    }
}

#[async_trait]
impl TunnelHost for ServerTunnel {
    async fn tailscale(&self) -> Option<Arc<dyn Tailscale>> {
        let path = std::env::var_os("PATH");
        let found = tokio::task::spawn_blocking(move || locate(path)).await;
        Some(Arc::new(Cli(found.ok().flatten()?)))
    }

    async fn open_listener(&self, port: Option<u16>) -> std::io::Result<Box<dyn TunnelListener>> {
        let socket = match listener::bind("127.0.0.1", port.unwrap_or(0)).await {
            Ok(socket) => socket,
            Err(_) if port.is_some() => listener::bind("127.0.0.1", 0).await?,
            Err(error) => return Err(error),
        };
        let port = socket.local_addr()?.port();
        let stop = self.stop.child_token();
        let front = self.front.clone();
        tokio::spawn(listener::serve(socket, front, true, stop.clone()));
        Ok(Box::new(Listening { port, stop }))
    }

    async fn save_listener_port(&self, port: u16) -> Result<(), String> {
        let current = self.settings.current().settings();
        let mut settings =
            serde_json::to_value(current.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        settings["application"]["network"]["remoteAccess"]["tailscale"]["listenerPort"] =
            port.into();
        let settings = serde_json::from_value(settings).map_err(|e| e.to_string())?;
        let saved = self.settings.save_settings(settings).await;
        saved.map(drop).map_err(|e| e.to_string())
    }

    /// Any HTTP answer proves that the certificate is issued.
    async fn warm_up(&self, url: &str) -> bool {
        let session = format!("{url}/api/access/session");
        let client = nerve_net::client::builder().map(|builder| builder.build());
        let Ok(Ok(client)) = client else { return false };
        let attempts = async {
            while client
                .get(&session)
                .timeout(WARM_UP_ATTEMPT)
                .send()
                .await
                .is_err()
            {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        };
        tokio::time::timeout(WARM_UP, attempts).await.is_ok()
    }

    fn set_origin(&self, origin: Option<String>) {
        self.network.set_tunnel_origin(origin);
    }

    fn publish(&self, status: &RemoteAccessState) {
        self.board
            .report(RemoteAccessMethod::Tailscale, status.clone());
    }
}
