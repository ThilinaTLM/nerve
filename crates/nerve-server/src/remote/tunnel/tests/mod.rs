use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::tailscale::Node;
use super::*;

const HOST: &str = "pc.tail1234.ts.net";
const TARGET: &str = "http://127.0.0.1:47391";

/// A `tailscale` that keeps one Serve entry, and the host around the tunnel.
#[derive(Default)]
struct Fake {
    /// The HTTPS port served and its proxy target.
    served: StdMutex<Option<(u64, String)>>,
    /// What `serve status` reports instead of `served`.
    status_override: StdMutex<Option<Value>>,
    funnel: AtomicBool,
    stopped: AtomicBool,
    not_installed: AtomicBool,
    serve_problem: StdMutex<Option<RemoteAccessProblem>>,
    off_problem: StdMutex<Option<RemoteAccessProblem>>,
    open_fails: AtomicBool,
    save_fails: AtomicBool,
    /// The port a listener gets; the saved one otherwise, or 47391.
    listener_port: StdMutex<Option<u16>>,
    /// `serve` and `off` commands.
    calls: StdMutex<Vec<String>>,
    events: StdMutex<Vec<String>>,
    statuses: StdMutex<Vec<RemoteAccessState>>,
    origin: StdMutex<Option<String>>,
    saved: StdMutex<Option<u16>>,
    checks: AtomicUsize,
    /// What the certificate requests answer, in turn; then `true`.
    warm: StdMutex<Vec<tokio::sync::oneshot::Receiver<bool>>>,
}

fn held<T: Clone>(value: &StdMutex<T>) -> T {
    value.lock().unwrap().clone()
}

impl Fake {
    fn serving(&self, port: u64, target: &str) {
        *self.served.lock().unwrap() = Some((port, target.to_owned()));
    }
}

#[async_trait]
impl Tailscale for Arc<Fake> {
    async fn status(&self) -> Result<Node, String> {
        Ok(Node {
            running: !self.stopped.load(Ordering::SeqCst),
            dns_name: Some(HOST.into()),
            cert_domains: vec![HOST.into()],
        })
    }
    async fn serve_status(&self) -> Result<Value, String> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        if let Some(status) = held(&self.status_override) {
            return Ok(status);
        }
        Ok(match held(&self.served) {
            None => json!({}),
            Some((port, target)) => {
                let key = format!("{HOST}:{port}");
                let funnel = self.funnel.load(Ordering::SeqCst);
                json!({ "TCP": { port.to_string(): { "HTTPS": true } },
                    "Web": { key.clone(): { "Handlers": { "/": { "Proxy": target } } } },
                    "AllowFunnel": { key: funnel } })
            }
        })
    }
    async fn serve(&self, port: u64, target: &str) -> Result<(), RemoteAccessProblem> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("serve {port} {target}"));
        if let Some(problem) = held(&self.serve_problem) {
            return Err(problem);
        }
        self.serving(port, target);
        Ok(())
    }
    async fn serve_off(&self, port: u64) -> Result<(), RemoteAccessProblem> {
        self.calls.lock().unwrap().push(format!("off {port}"));
        if let Some(problem) = held(&self.off_problem) {
            return Err(problem);
        }
        *self.served.lock().unwrap() = None;
        Ok(())
    }
}

struct Listener(u16, Arc<Fake>);

impl TunnelListener for Listener {
    fn port(&self) -> u16 {
        self.0
    }
    fn close(&self) {
        self.1.events.lock().unwrap().push("close".into());
    }
}

struct Host(Arc<Fake>);

#[async_trait]
impl TunnelHost for Host {
    async fn tailscale(&self) -> Option<Arc<dyn Tailscale>> {
        let installed = !self.0.not_installed.load(Ordering::SeqCst);
        installed.then(|| Arc::new(self.0.clone()) as Arc<dyn Tailscale>)
    }
    async fn open_listener(&self, port: Option<u16>) -> std::io::Result<Box<dyn TunnelListener>> {
        if self.0.open_fails.load(Ordering::SeqCst) {
            return Err(std::io::ErrorKind::AddrInUse.into());
        }
        let wanted = port.map_or_else(|| "any".into(), |port| port.to_string());
        self.0.events.lock().unwrap().push(format!("open {wanted}"));
        let port = held(&self.0.listener_port).or(port).unwrap_or(47391);
        Ok(Box::new(Listener(port, self.0.clone())))
    }
    async fn save_listener_port(&self, port: u16) -> Result<(), String> {
        if self.0.save_fails.load(Ordering::SeqCst) {
            return Err("disk full".into());
        }
        *self.0.saved.lock().unwrap() = Some(port);
        Ok(())
    }
    async fn warm_up(&self, _: &str) -> bool {
        let next = {
            let mut warm = self.0.warm.lock().unwrap();
            (!warm.is_empty()).then(|| warm.remove(0))
        };
        match next {
            Some(answer) => answer.await.unwrap_or(false),
            None => true,
        }
    }
    fn set_origin(&self, origin: Option<String>) {
        *self.0.origin.lock().unwrap() = origin;
    }
    fn publish(&self, status: &RemoteAccessState) {
        self.0.statuses.lock().unwrap().push(status.clone());
    }
}

const ON: Wanted = Wanted {
    enabled: true,
    https_port: 443,
    listener_port: None,
};
const OFF: Wanted = Wanted {
    enabled: false,
    ..ON
};

fn harness() -> (Arc<Fake>, TunnelService) {
    let fake = Arc::new(Fake::default());
    let tunnel = TunnelService::new(Arc::new(Host(fake.clone())));
    (fake, tunnel)
}

fn drifting() -> (Arc<Fake>, TunnelService) {
    let fake = Arc::new(Fake::default());
    let host = Arc::new(Host(fake.clone()));
    let tunnel = TunnelService::checking_every(host, Duration::from_millis(5));
    (fake, tunnel)
}

async fn until(tunnel: &TunnelService, wanted: impl Fn(&RemoteAccessState) -> bool) {
    for _ in 0..500 {
        if wanted(&tunnel.status()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the tunnel stayed at {:?}", tunnel.status());
}

async fn ready(tunnel: &TunnelService) {
    until(tunnel, |s| matches!(s, RemoteAccessState::Ready { .. })).await;
}

fn is_problem(status: &RemoteAccessState) -> bool {
    matches!(status, RemoteAccessState::Problem { .. })
}

fn problem(problem: RemoteAccessProblem) -> RemoteAccessState {
    RemoteAccessState::Problem { problem }
}

fn command_failed(detail: &str) -> RemoteAccessProblem {
    RemoteAccessProblem::CommandFailed {
        detail: detail.into(),
    }
}

fn url(port: &str) -> String {
    format!("https://{HOST}{port}")
}

#[tokio::test]
async fn adds_the_serve_entry_saves_the_port_and_becomes_ready() {
    let (fake, tunnel) = harness();
    tunnel.apply(ON).await;
    ready(&tunnel).await;
    assert_eq!(held(&fake.calls), [format!("serve 443 {TARGET}")]);
    assert_eq!(held(&fake.saved), Some(47391));
    assert_eq!(held(&fake.origin), Some(url("")));
    assert_eq!(
        held(&fake.statuses),
        [
            RemoteAccessState::Starting,
            RemoteAccessState::Certificate { address: url("") },
            RemoteAccessState::Ready { address: url("") },
        ]
    );
}

#[tokio::test]
async fn reuses_its_own_entry_after_a_restart() {
    let (fake, tunnel) = harness();
    fake.serving(8443, "http://127.0.0.1:5000");
    tunnel
        .apply(Wanted {
            enabled: true,
            https_port: 8443,
            listener_port: Some(5000),
        })
        .await;
    assert!(held(&fake.calls).is_empty());
    assert_eq!(held(&fake.events), ["open 5000"]);
    assert_eq!(held(&fake.origin), Some(url(":8443")));
}

#[tokio::test]
async fn never_touches_someone_elses_entry_on_the_port() {
    let (fake, tunnel) = harness();
    *fake.status_override.lock().unwrap() =
        Some(json!({ "TCP": { "443": { "TCPForward": "127.0.0.1:22" } } }));
    tunnel.apply(ON).await;
    assert!(held(&fake.calls).is_empty());
    assert_eq!(held(&fake.events), ["open any", "close"]);
    assert_eq!(
        tunnel.status(),
        problem(RemoteAccessProblem::PortInUse { https_port: 443 })
    );
    assert_eq!(held(&fake.origin), None);
}

#[tokio::test]
async fn surfaces_the_approval_link_when_serve_is_not_enabled() {
    let (fake, tunnel) = harness();
    let refused = RemoteAccessProblem::ServeNotEnabled {
        approval_url: Some("https://login.tailscale.com/f/serve?node=abc".into()),
    };
    *fake.serve_problem.lock().unwrap() = Some(refused.clone());
    tunnel.apply(ON).await;
    assert_eq!(tunnel.status(), problem(refused));
}

#[tokio::test]
async fn reports_a_missing_cli_and_a_stopped_daemon() {
    let (fake, tunnel) = harness();
    fake.not_installed.store(true, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert_eq!(tunnel.status(), problem(RemoteAccessProblem::NotInstalled));

    let (fake, tunnel) = harness();
    fake.stopped.store(true, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert_eq!(tunnel.status(), problem(RemoteAccessProblem::NotRunning));
}

#[tokio::test]
async fn off_removes_only_our_own_entry_and_closes_the_listener() {
    let (fake, tunnel) = harness();
    tunnel.apply(ON).await;
    tunnel.apply(OFF).await;
    assert_eq!(
        held(&fake.calls),
        [format!("serve 443 {TARGET}"), "off 443".into()]
    );
    assert_eq!(held(&fake.events).last().unwrap(), "close");
    assert_eq!(held(&fake.origin), None);
    assert_eq!(tunnel.status(), RemoteAccessState::Off);
}

#[tokio::test]
async fn a_clean_shutdown_removes_the_entry() {
    let (fake, tunnel) = harness();
    tunnel.apply(ON).await;
    tunnel.close().await;
    assert_eq!(
        held(&fake.calls),
        [format!("serve 443 {TARGET}"), "off 443".into()]
    );
    assert_eq!(held(&fake.served), None);
    assert_eq!(held(&fake.events).last().unwrap(), "close");
    assert_eq!(held(&fake.origin), None);
}

#[tokio::test]
async fn replaces_its_own_stale_entry_after_a_port_fallback() {
    let (fake, tunnel) = harness();
    fake.serving(443, "http://127.0.0.1:5000");
    *fake.listener_port.lock().unwrap() = Some(5001);
    tunnel
        .apply(Wanted {
            listener_port: Some(5000),
            ..ON
        })
        .await;
    assert_eq!(
        held(&fake.calls),
        ["off 443", "serve 443 http://127.0.0.1:5001"]
    );
    assert_eq!(held(&fake.saved), Some(5001));
    assert!(!is_problem(&tunnel.status()));
}

#[tokio::test]
async fn reports_a_failed_removal_on_off_instead_of_off() {
    let (fake, tunnel) = harness();
    *fake.off_problem.lock().unwrap() = Some(command_failed("boom"));
    tunnel.apply(ON).await;
    tunnel.apply(OFF).await;
    assert_eq!(tunnel.status(), problem(command_failed("boom")));
    assert_eq!(held(&fake.origin), None);
}

#[tokio::test]
async fn moves_to_another_https_port_by_removing_the_old_entry_first() {
    let (fake, tunnel) = harness();
    tunnel.apply(ON).await;
    tunnel
        .apply(Wanted {
            https_port: 8443,
            ..ON
        })
        .await;
    assert_eq!(
        held(&fake.calls),
        [
            format!("serve 443 {TARGET}"),
            "off 443".into(),
            format!("serve 8443 {TARGET}"),
        ]
    );
    assert_eq!(held(&fake.origin), Some(url(":8443")));
}

#[tokio::test]
async fn never_publishes_ready_after_off_or_a_port_change_during_warm_up() {
    for next in [
        OFF,
        Wanted {
            https_port: 8443,
            ..ON
        },
    ] {
        let (fake, tunnel) = harness();
        let (release, first) = tokio::sync::oneshot::channel();
        let (_never, second) = tokio::sync::oneshot::channel();
        fake.warm.lock().unwrap().extend([first, second]);
        tunnel.apply(ON).await;
        tokio::task::yield_now().await;
        tunnel.apply(next).await;
        release.send(true).unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        let statuses = held(&fake.statuses);
        assert!(
            !statuses
                .iter()
                .any(|status| matches!(status, RemoteAccessState::Ready { .. }))
        );
    }
}

#[tokio::test]
async fn ignores_the_same_settings_while_ready() {
    let (fake, tunnel) = harness();
    tunnel.apply(ON).await;
    ready(&tunnel).await;
    let before = held(&fake.events).len();
    tunnel.apply(ON).await;
    assert_eq!(held(&fake.events).len(), before);
}

#[tokio::test]
async fn retries_the_same_settings_once_the_problem_is_gone() {
    let (fake, tunnel) = harness();
    fake.stopped.store(true, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert!(is_problem(&tunnel.status()));
    fake.stopped.store(false, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert!(!is_problem(&tunnel.status()));
}

#[tokio::test]
async fn a_late_certificate_timeout_is_a_problem_and_the_tunnel_stays_up() {
    let (fake, tunnel) = harness();
    let (answer, warm) = tokio::sync::oneshot::channel();
    answer.send(false).unwrap();
    fake.warm.lock().unwrap().push(warm);
    tunnel.apply(ON).await;
    until(&tunnel, is_problem).await;
    assert_eq!(
        tunnel.status(),
        problem(command_failed("Tailscale could not get a certificate"))
    );
    assert_eq!(held(&fake.origin), Some(url("")));
}

#[tokio::test]
async fn refuses_and_cleans_up_when_funnel_is_on_at_start() {
    let (fake, tunnel) = harness();
    fake.serving(443, TARGET);
    fake.funnel.store(true, Ordering::SeqCst);
    tunnel
        .apply(Wanted {
            listener_port: Some(47391),
            ..ON
        })
        .await;
    assert_eq!(
        tunnel.status(),
        problem(RemoteAccessProblem::FunnelEnabled { https_port: 443 })
    );
    assert_eq!(held(&fake.origin), None);
    assert_eq!(held(&fake.served), None);
}

#[tokio::test]
async fn a_failure_to_open_or_save_is_a_problem_with_the_listener_closed() {
    let (fake, tunnel) = harness();
    fake.open_fails.store(true, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert!(is_problem(&tunnel.status()));

    let (fake, tunnel) = harness();
    fake.save_fails.store(true, Ordering::SeqCst);
    tunnel.apply(ON).await;
    assert!(is_problem(&tunnel.status()));
    assert_eq!(held(&fake.events).last().unwrap(), "close");
    assert_eq!(held(&fake.origin), None);
}

#[tokio::test]
async fn closes_when_funnel_appears_on_our_target() {
    let (fake, tunnel) = drifting();
    tunnel.apply(ON).await;
    fake.funnel.store(true, Ordering::SeqCst);
    until(&tunnel, is_problem).await;
    assert_eq!(
        tunnel.status(),
        problem(RemoteAccessProblem::FunnelEnabled { https_port: 443 })
    );
    assert_eq!(held(&fake.origin), None);
    assert_eq!(held(&fake.events).last().unwrap(), "close");
    assert_eq!(held(&fake.served), None);
}

#[tokio::test]
async fn an_entry_someone_else_changed_is_left_alone() {
    let (fake, tunnel) = drifting();
    tunnel.apply(ON).await;
    fake.serving(443, "http://127.0.0.1:9");
    until(&tunnel, is_problem).await;
    assert_eq!(tunnel.status(), problem(RemoteAccessProblem::EntryChanged));
    assert_eq!(held(&fake.origin), None);
    tunnel.close().await;
    assert_eq!(held(&fake.calls), [format!("serve 443 {TARGET}")]);
}

#[tokio::test]
async fn stops_checking_once_turned_off() {
    let (fake, tunnel) = drifting();
    tunnel.apply(ON).await;
    tunnel.apply(OFF).await;
    let seen = fake.checks.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(fake.checks.load(Ordering::SeqCst), seen);
}
