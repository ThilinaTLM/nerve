//! The daemon process: claim the home, listen, prepare storage, mount.

use std::ffi::OsString;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use std::time::Instant;

use anyhow::Context;
use futures::FutureExt;
use futures::future::BoxFuture;
use nerve_compat::date::Parsed;
use nerve_contracts::{DaemonCrashReportKind, ServerLifecycleFailure};
use nerve_storage::db::Db;
use nerve_storage::home::{Home, HomeClass, classify_failure};
use nerve_storage::lease::{DaemonFile, DaemonLease, MobileHttps as MobileHttpsFile, StaleLease};
use nerve_storage::lock::HomeLock;
use nerve_storage::migrator::Migrator;
use nerve_storage::paths::HomePaths;
use nerve_storage::secrets::SecretStore;
use nerve_storage::{StorageError, token};
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use crate::access::clock;
use crate::access::service::AccessService;
use crate::assets::Assets;
use crate::config::Bootstrap;
use crate::diagnostics::crash::{self, Crash};
use crate::diagnostics::startup::Parts;
use crate::http::app::Front;
use crate::http::auth::ApiGate;
use crate::http::client::{ClientResolution, PeerMatcher};
use crate::http::host::HostAllowlist;
use crate::http::routes::mobile::MobileHttps;
use crate::http::static_files::StaticFiles;
use crate::http::{boot, listener};
use crate::iroh::{self, IrohService};
use crate::lifecycle::startup::{Phases, Progress, Startup};
use crate::lifecycle::{Lifecycle, VERSION};
use crate::network::Network;
use crate::services::Environment;
use crate::shutdown::Steps;
use crate::tls;
use crate::tunnel::{self, TunnelService, host::ServerTunnel};
use crate::wiring;

const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
const SHUTDOWN_CAP: Duration = Duration::from_secs(2);

/// What `main` read before the runtime started.
pub struct Options {
    pub home: PathBuf,
    pub bootstrap: Bootstrap,
    pub assets: Assets,
    /// `NERVE_NODE`.
    pub node: Option<OsString>,
    /// The supervisor ends stdin to ask for a shutdown.
    pub stop_on_stdin_close: bool,
    /// How processes are contained, set up before the runtime started.
    pub containment: serde_json::Value,
}

/// Cancelled once: by a signal, the supervisor, or a fatal error.
#[derive(Clone, Default)]
pub struct Stop {
    token: CancellationToken,
    fatal: Arc<OnceLock<String>>,
}

impl Stop {
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }

    pub fn request(&self) {
        self.token.cancel();
    }

    /// A task whose panic would leave the server half alive: it ends the daemon.
    pub fn spawn_critical(
        &self,
        name: &'static str,
        task: impl Future<Output = ()> + Send + 'static,
    ) -> tokio::task::JoinHandle<()> {
        let stop = self.clone();
        tokio::spawn(async move {
            if AssertUnwindSafe(task).catch_unwind().await.is_err() {
                stop.fatal(format!("the {name} task panicked"));
            }
        })
    }

    pub fn fatal(&self, message: String) {
        tracing::error!("{message}");
        let _ = self.fatal.set(message);
        self.token.cancel();
    }
}

pub struct Storage {
    pub db: Db,
    pub secrets: SecretStore,
    /// A new home, or a first start that did not finish.
    pub unfinished: bool,
}

struct Server {
    home: PathBuf,
    assets: Assets,
    node: PathBuf,
    /// Why the home has no usable token.
    token_failure: Option<ServerLifecycleFailure>,
    /// The startup lock of the first storage phase; retries take it again.
    lock: Mutex<Option<HomeLock>>,
    front: Arc<Front>,
    wiring: wiring::Shell,
    stop: Stop,
    network: Arc<Network>,
    /// Bound host, HTTP port and HTTPS port, with mobile HTTPS on.
    mobile: Option<(String, u16, u16)>,
    https: Mutex<Option<tokio::task::JoinHandle<()>>>,
    tunnel: OnceLock<TunnelService>,
    iroh: OnceLock<IrohService>,
    containment: serde_json::Value,
    /// How long opening storage took.
    storage_ms: AtomicU64,
    port: u16,
    /// `daemon.json`, published again once mobile HTTPS listens.
    lease: Arc<DaemonLease>,
    daemon_file: DaemonFile,
}

impl Server {
    /// Loads or makes the certificates and announces their hosts, before the
    /// routes that serve them exist.
    /// Brings the tunnel in line with the saved settings, without delaying the
    /// startup: the CLI can take seconds.
    fn start_tunnel(&self) {
        let Some((settings, hub)) = self.wiring.tunnel_context() else {
            return;
        };
        let wanted = match tunnel::host::wanted(&settings) {
            Ok(wanted) => wanted,
            Err(error) => {
                tracing::warn!(%error, "cannot read the tunnel settings");
                return;
            }
        };
        let service = TunnelService::new(Arc::new(ServerTunnel {
            front: self.front.clone(),
            network: self.network.clone(),
            hub,
            settings,
            stop: self.stop.token(),
        }));
        if self.tunnel.set(service.clone()).is_ok() {
            self.wiring.bind_tunnel(service.clone());
            tokio::spawn(async move { service.apply(wanted).await });
        }
    }

    /// Like the tunnel, without delaying the startup.
    fn start_iroh(&self) {
        let context = self.wiring.tunnel_context().zip(self.wiring.access());
        let Some(((settings, hub), access)) = context else {
            return;
        };
        let service = IrohService::new(iroh::Parts {
            key: HomePaths::new(&self.home).secrets.join("iroh-key"),
            front: self.front.clone(),
            network: self.network.clone(),
            access,
            hub,
            settings,
            stop: self.stop.token(),
        });
        if self.iroh.set(service.clone()).is_ok() {
            self.wiring.bind_iroh(service.clone());
            tokio::spawn(async move { service.apply().await });
        }
    }

    /// One line per start in `logs/startup.jsonl`, with the log off too, so
    /// that a slow start shows. Failures change nothing.
    async fn record_startup(&self, tls_ms: u64, mount_ms: u64, parts: &Parts) {
        let now = nerve_compat::date::to_iso_string(now_ms()).unwrap_or_default();
        let record = serde_json::json!({
            "ts": now,
            "type": "nerve.startup",
            "source": "daemon",
            "pid": std::process::id(),
            "resourceContainment": self.containment,
            "port": self.port,
            "listeningDurationMs": millis(*crash::PROCESS_START),
            "storageDurationMs": self.storage_ms.load(Ordering::Acquire),
            "mobileTlsDurationMs": tls_ms,
            "appMountDurationMs": mount_ms,
            "appMountParts": parts.to_json(),
        });
        let path = self.home.join("logs").join("startup.jsonl");
        let _ = nerve_storage::files::append_json_lines(&path, &[record], Some(0o600)).await;
    }

    async fn prepare_https(
        &self,
    ) -> anyhow::Result<Option<(Arc<rustls::ServerConfig>, Arc<MobileHttps>)>> {
        let Some((bound, http_port, https_port)) = self.mobile.clone() else {
            return Ok(None);
        };
        let home = self.home.clone();
        let host = bound.clone();
        let material = tokio::task::spawn_blocking(move || {
            let hosts = tls::share::certificate_hosts(&host, &tls::share::interfaces());
            tls::lan::ensure(&home, &hosts)
        })
        .await??;
        let https = Arc::new(MobileHttps {
            http_port,
            https_port,
            primary_host: material.primary_host().to_owned(),
            hosts: material.hosts.clone(),
            ca_cert_pem: material.ca_cert_pem.clone(),
        });
        self.network.set_mobile_https(&bound, https.clone());
        Ok(Some((material.server_config()?, https)))
    }

    async fn listen_https(
        &self,
        config: Arc<rustls::ServerConfig>,
        https: &MobileHttps,
    ) -> anyhow::Result<()> {
        let host = &self.daemon_file.host;
        let socket = listener::bind(host, https.https_port)
            .await
            .with_context(|| format!("cannot listen on {host}:{}", https.https_port))?;
        let serve = listener::serve(
            socket,
            self.front.clone(),
            false,
            Some(TlsAcceptor::from(config)),
            self.stop.token(),
        );
        let serving = self.stop.spawn_critical("HTTPS listener", serve);
        *self.https.lock().unwrap_or_else(|e| e.into_inner()) = Some(serving);
        let mut daemon_file = self.daemon_file.clone();
        daemon_file.mobile_https = Some(MobileHttpsFile {
            port: f64::from(https.https_port),
            url: https.app_url(&https.primary_host),
            ca_cert_url: https.ca_cert_url(&https.primary_host),
        });
        self.lease.publish(daemon_file)?;
        tracing::info!(url = %https.app_url(&https.primary_host), "mobile HTTPS is listening");
        Ok(())
    }

    async fn take_lock(&self) -> Result<HomeLock, StorageError> {
        let held = self.lock.lock().unwrap_or_else(|e| e.into_inner()).take();
        match held {
            Some(lock) => Ok(lock),
            None => HomeLock::acquire(&self.home, LOCK_TIMEOUT, &self.stop.token).await,
        }
    }

    fn migrator(&self) -> Migrator {
        Migrator {
            node: self.node.clone(),
            script: self.assets.migrator(),
        }
    }

    fn failure(&self, error: &StorageError) -> ServerLifecycleFailure {
        lifecycle_failure(error, &self.home)
    }

    async fn prepare(
        &self,
        discard: Vec<String>,
        progress: Progress,
    ) -> Result<Storage, StorageError> {
        let lock = self.take_lock().await?;
        let home = Home::new(&lock);
        let migrator = self.migrator();
        let cancel = &self.stop.token;
        if !discard.is_empty() {
            home.discard_failed(&discard, &migrator, cancel).await?;
        }
        let report = move |step: nerve_storage::migrator::MigrationProgress| {
            progress(nerve_contracts::ServerLifecycleProgress {
                label: step.label.unwrap_or(step.description),
                step: step.step,
                done: step.done,
                total: step.total,
            });
        };
        let prepared = home
            .prepare(HomeClass::Standard, &migrator, report, cancel)
            .await?;
        let secrets = SecretStore::new(&self.home);
        secrets
            .initialize_or_validate(prepared.unfinished)
            .await
            .map_err(|error| StorageError::Migration(error.to_string()))?;
        let stop = self.stop.clone();
        let db = Db::open(
            HomePaths::new(&self.home).sqlite,
            Arc::new(move |message: &str| stop.fatal(format!("database failure: {message}"))),
        )
        .map_err(|error| StorageError::Migration(error.to_string()))?;
        Ok(Storage {
            db,
            secrets,
            unfinished: prepared.unfinished,
        })
    }
}

fn lifecycle_failure(error: &StorageError, home: &std::path::Path) -> ServerLifecycleFailure {
    let classified = classify_failure(error, home);
    // Both types are the wire shape.
    serde_json::to_value(&classified)
        .and_then(serde_json::from_value)
        .unwrap_or(ServerLifecycleFailure {
            code: classified.code,
            message: classified.message,
            step: None,
            phase: None,
            report_path: None,
            retryable: false,
            discardable: None,
            rollback_available: None,
        })
}

impl Phases for Server {
    type Storage = Storage;

    fn storage(
        &self,
        discard: Vec<String>,
        progress: Progress,
    ) -> BoxFuture<'_, Result<Storage, ServerLifecycleFailure>> {
        Box::pin(async move {
            if let Some(failure) = &self.token_failure {
                return Err(failure.clone());
            }
            // The lock is released when it goes out of scope, also on failure:
            // offline tools may run while the daemon sits failed.
            let started = Instant::now();
            let prepared = self.prepare(discard, progress).await;
            self.storage_ms.store(millis(started), Ordering::Release);
            prepared.map_err(|error| {
                let failure = self.failure(&error);
                tracing::error!("storage startup failed: {error}");
                crash::write(
                    &self.home,
                    Crash::new(
                        DaemonCrashReportKind::StartupError,
                        format!("Storage startup failed: {}", failure.code),
                    )
                    .error(&error),
                );
                failure
            })
        })
    }

    fn mount(&self, storage: Storage) -> BoxFuture<'_, anyhow::Result<()>> {
        Box::pin(async move {
            let started = Instant::now();
            let https = self.prepare_https().await?;
            let tls_ms = millis(started);
            let started = Instant::now();
            let mut parts = Parts::default();
            let router = self
                .wiring
                .mount(storage, self.stop.clone(), &mut parts)
                .await?;
            self.front.serve_full(router);
            if let Some((config, https)) = https {
                self.listen_https(config, &https).await?;
            }
            self.start_tunnel();
            self.start_iroh();
            self.record_startup(tls_ms, millis(started), &parts).await;
            Ok(())
        })
    }

    fn rollback(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let lock = self.take_lock().await.map_err(|e| e.to_string())?;
            Home::new(&lock)
                .rollback(&self.migrator(), &self.stop.token)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn fatal(&self, error: anyhow::Error) {
        self.stop.fatal(format!("startup failed: {error:#}"));
    }
}

fn millis(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

/// Runs until asked to stop. `Err` is a fatal path.
pub async fn run(options: Options) -> anyhow::Result<Ended> {
    let Options {
        home,
        bootstrap,
        assets,
        node,
        stop_on_stdin_close,
        containment,
    } = options;
    let stop = Stop::default();
    let started_at = nerve_compat::date::to_iso_string(now_ms()).unwrap_or_default();
    let daemon_id = crate::diagnostics::ids::create("daemon");

    if let Some(parent) = home.parent() {
        nerve_storage::files::ensure_dir(parent, 0o700)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let lock = HomeLock::acquire(&home, LOCK_TIMEOUT, &stop.token).await?;
    let (token, token_failure) = match token::ensure_local_token(&home).await {
        Ok(token) => (Some(token), None),
        Err(
            error @ (StorageError::HomeUnsupported { .. }
            | StorageError::TokenMissing
            | StorageError::TokenEmpty(_)),
        ) => {
            let mut failure = lifecycle_failure(&error, &home);
            failure.code = error.code().to_owned();
            failure.retryable = false;
            (None, Some(failure))
        }
        Err(error) => return Err(error.into()),
    };
    let (lease, stale) = DaemonLease::claim(&home)?;
    for previous in &stale {
        report_unclean_exit(&home, previous);
        tracing::warn!(
            last_heartbeat_at = previous.last_heartbeat_at.as_deref(),
            "the previous daemon did not exit cleanly"
        );
    }

    // Created before storage opens: devices authenticate during an upgrade too.
    let access = match &token {
        Some(token) => {
            let public = bootstrap.public_url.clone();
            Some(AccessService::open(&home, token.clone(), public, clock::system()).await?)
        }
        None => None,
    };
    let gate = match &access {
        Some(access) => ApiGate::Gate(access.gate()),
        None => ApiGate::LoopbackOnly,
    };
    let socket = listener::bind(&bootstrap.host, bootstrap.port)
        .await
        .with_context(|| format!("cannot listen on {}:{}", bootstrap.host, bootstrap.port))?;
    let port = socket.local_addr()?.port();
    let address = format!("{}:{port}", bootstrap.host);
    let files = Arc::new(StaticFiles::new(assets.web(), address.clone()));
    let network = Arc::new(Network::default());
    if let Some(url) = &bootstrap.public_url {
        network.set_public_url(url);
    }
    let allowlist = HostAllowlist::new(&bootstrap.host, &bootstrap.allowed_hosts, network.clone());

    let lifecycle = Arc::new(Lifecycle::new(started_at.clone()));
    let node = node
        .filter(|value| !value.is_empty())
        .map_or_else(|| PathBuf::from("node"), PathBuf::from);
    // The front needs the boot router, which needs the sequence, which needs the
    // front to attach the full one.
    let boot_slot: Arc<OnceLock<axum::Router>> = Arc::default();
    let slot = boot_slot.clone();
    let resolved = network.clone();
    let public_url = bootstrap.public_url.clone();
    let trusted_peers = PeerMatcher::new(&bootstrap.trust_proxy_peers)?;
    let front = Front::new(
        allowlist,
        move || ClientResolution {
            public_url: public_url.clone(),
            trusted_peers: trusted_peers.clone(),
            tunnel_origin: resolved.tunnel_origin(),
        },
        axum::Router::new().fallback_service(tower::service_fn(move |request| {
            let router = slot.get().cloned();
            async move {
                use tower::ServiceExt;
                match router {
                    Some(router) => router.oneshot(request).await,
                    None => Ok(axum::response::IntoResponse::into_response(
                        axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    )),
                }
            }
        })),
    );
    let (wiring_assets, wiring_node, wiring_id) = (assets.clone(), node.clone(), daemon_id.clone());
    let daemon_file = DaemonFile {
        daemon_id,
        pid: f64::from(std::process::id()),
        host: bootstrap.host.clone(),
        port: f64::from(port),
        url: format!("http://{address}"),
        mobile_https: None,
        started_at: started_at.clone(),
        last_heartbeat_at: None,
        crash_reported_at: None,
        crash_report_path: None,
        argv: None,
        data_dir: home.display().to_string(),
        version: VERSION.to_owned(),
    };
    let lease = Arc::new(lease);
    let server = Server {
        home: home.clone(),
        assets,
        node,
        token_failure,
        lock: Mutex::new(Some(lock)),
        front: front.clone(),
        wiring: wiring::Shell::new(
            home.clone(),
            gate.clone(),
            access.clone(),
            files.clone(),
            network.clone(),
            Environment {
                home: home.clone(),
                assets: wiring_assets,
                node: wiring_node,
                daemon_id: wiring_id,
                oauth_refresh: bootstrap.oauth_refresh,
                started_at: started_at.clone(),
                address: address.clone(),
                containment: containment.clone(),
                limits: bootstrap.limits,
                commands: bootstrap.commands,
            },
        ),
        stop: stop.clone(),
        network,
        containment,
        storage_ms: AtomicU64::new(0),
        port,
        mobile: bootstrap
            .mobile_https
            .map(|https_port| (bootstrap.host.clone(), port, https_port)),
        https: Mutex::new(None),
        tunnel: OnceLock::new(),
        iroh: OnceLock::new(),
        lease: lease.clone(),
        daemon_file: daemon_file.clone(),
    };
    let startup = Startup::new(lifecycle, server);
    startup.phases().wiring.set_controls(startup.clone());
    let _ = boot_slot.set(boot::router(startup.clone(), gate, access.clone(), files));

    let serve = listener::serve(socket, front.clone(), false, None, stop.token());
    let serving = stop.spawn_critical("listener", serve);
    lease.publish(daemon_file.clone())?;
    watch_stop_requests(stop.clone(), stop_on_stdin_close)?;
    if let Some(code) = access
        .as_ref()
        .and_then(|access| access.first_run_code(bootstrap.allow_remote))
    {
        let link = code.links.first().map_or(
            "the Nerve web UI and choose \u{201c}Pair this device\u{201d}",
            |link| link.url.as_str(),
        );
        println!(
            "[nerve] Pairing code: {} (valid 10 minutes). Open {link}. More: `npx @nervekit/server@{VERSION} pair`.",
            code.code
        );
    }

    let starting = stop.spawn_critical("startup", {
        let startup = startup.clone();
        async move { startup.start().await }
    });
    stop.token.cancelled().await;

    // A blocked runtime cannot defeat the cap.
    let failed = stop.fatal.get().is_some();
    let steps = Steps::default();
    std::thread::spawn({
        let (stop, lease, steps) = (stop.clone(), lease.clone(), steps.clone());
        move || {
            std::thread::sleep(SHUTDOWN_CAP);
            release_at_cap(&stop, &lease, &steps);
            std::process::exit(i32::from(failed));
        }
    });
    let _ = steps.run("startup", starting).await;
    let _ = steps.run("listener", serving).await;
    let https = startup
        .phases()
        .https
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(https) = https {
        let _ = steps.run("HTTPS listener", https).await;
    }
    if let Some(tunnel) = startup.phases().tunnel.get() {
        steps.run("tunnel", tunnel.close()).await;
    }
    if let Some(iroh) = startup.phases().iroh.get() {
        steps.run("iroh", iroh.close()).await;
    }
    startup.phases().wiring.shutdown(&steps).await;
    if let Some(access) = &access
        && let Err(error) = steps.run("devices", access.devices.flush()).await
    {
        tracing::warn!(%error, "could not write devices.json");
    }
    let Some(message) = stop.fatal.get() else {
        lease.close()?;
        return Ok(Ended::Stopped);
    };
    let crash = Crash::new(
        DaemonCrashReportKind::UncaughtException,
        "Daemon crashed: uncaughtException",
    )
    .error(message);
    // `daemon.json` stays, so the supervisor finds the report.
    if let Some(path) = crash::write(&home, crash) {
        lease.mark_crash_reported(&path.display().to_string())?;
    }
    Ok(Ended::Crashed)
}

/// A stop that was asked for and outlasted the cap is no crash: without a lease
/// the next start reports none. After a fatal error the lease stays.
fn release_at_cap(stop: &Stop, lease: &DaemonLease, steps: &Steps) {
    if stop.fatal.get().is_some() {
        return;
    }
    tracing::warn!(
        step = steps.current(),
        "the stop took too long; ending the process"
    );
    if let Err(error) = lease.close() {
        tracing::warn!(%error, "could not remove daemon.json");
    }
}

pub enum Ended {
    Stopped,
    /// A fatal error, already reported.
    Crashed,
}

fn report_unclean_exit(home: &std::path::Path, stale: &StaleLease) {
    let time = |text: Option<&str>| match nerve_compat::date::parse(text?)? {
        Parsed::Utc(ms) | Parsed::Local(ms) => Some(ms),
    };
    let started = time(stale.previous["startedAt"].as_str());
    let seen = time(stale.last_heartbeat_at.as_deref());
    let mut crash = Crash::new(
        DaemonCrashReportKind::PreviousUncleanExit,
        "Previous daemon process exited without graceful shutdown or crash report",
    );
    crash.pid = stale.previous["pid"].as_f64().map(|pid| pid as u64);
    crash.uptime = started
        .zip(seen)
        .map(|(started, seen)| Duration::from_millis(seen.saturating_sub(started).max(0) as u64));
    crash.context = Some(serde_json::Map::from_iter([(
        "previousRuntime".to_owned(),
        stale.previous.clone(),
    )]));
    crash::write(home, crash);
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// SIGINT, SIGTERM, SIGHUP, the Windows console's Ctrl+C, Ctrl+Break, close, logoff and
/// shutdown and, when asked for, the end of stdin. Windows ends the process about five
/// seconds after a close; [`SHUTDOWN_CAP`] is within that.
fn watch_stop_requests(stop: Stop, stdin: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut kinds = vec![SignalKind::interrupt(), SignalKind::terminate()];
        // Under `nohup` a closed terminal must not stop the server.
        if !crate::env::is_ignored(libc::SIGHUP) {
            kinds.push(SignalKind::hangup());
        }
        for kind in kinds {
            let mut signals = signal(kind)?;
            let stop = stop.clone();
            tokio::spawn(async move {
                signals.recv().await;
                stop.request();
            });
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
        let mut interrupt = ctrl_c()?;
        let mut terminate = ctrl_break()?;
        let mut close = ctrl_close()?;
        let mut logoff = ctrl_logoff()?;
        let mut shutdown = ctrl_shutdown()?;
        let stop = stop.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = interrupt.recv() => {}
                _ = terminate.recv() => {}
                _ = close.recv() => {}
                _ = logoff.recv() => {}
                _ = shutdown.recv() => {}
            }
            stop.request();
        });
    }
    if stdin {
        // A blocking read cannot be cancelled, so it gets its own thread.
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            stop.request();
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/daemon.rs"]
mod tests;
