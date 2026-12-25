use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::tailscale::Node;
use super::*;

#[derive(Default)]
struct Fake {
    /// What `serve status` reports: the proxy target on port 443.
    served: StdMutex<Option<String>>,
    log: StdMutex<Vec<String>>,
    closed: Arc<AtomicBool>,
}

impl Fake {
    fn note(&self, line: impl Into<String>) {
        self.log.lock().unwrap().push(line.into());
    }
}

#[async_trait]
impl Tailscale for Fake {
    async fn status(&self) -> Result<Node, String> {
        Ok(Node {
            running: true,
            dns_name: Some("pc.ts.net".into()),
            cert_domains: vec!["pc.ts.net".into()],
        })
    }
    async fn serve_status(&self) -> Result<Value, String> {
        Ok(match self.served.lock().unwrap().as_ref() {
            None => json!({}),
            Some(target) => json!({ "TCP": { "443": {} },
                "Web": { "pc.ts.net:443": { "Handlers": { "/": { "Proxy": target } } } } }),
        })
    }
    async fn serve(&self, _: u64, target: &str) -> Result<(), TunnelProblem> {
        *self.served.lock().unwrap() = Some(target.to_owned());
        self.note("serve");
        Ok(())
    }
    async fn serve_off(&self, _: u64) -> Result<(), TunnelProblem> {
        *self.served.lock().unwrap() = None;
        self.note("off");
        Ok(())
    }
}

struct Listener(Arc<AtomicBool>);

impl TunnelListener for Listener {
    fn port(&self) -> u16 {
        4000
    }
    fn close(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct Host(Arc<Fake>);

#[async_trait]
impl TunnelHost for Host {
    async fn tailscale(&self) -> Option<Arc<dyn Tailscale>> {
        Some(self.0.clone())
    }
    async fn open_listener(&self, _: Option<u16>) -> std::io::Result<Box<dyn TunnelListener>> {
        Ok(Box::new(Listener(self.0.closed.clone())))
    }
    async fn save_listener_port(&self, port: u16) -> Result<(), String> {
        self.0.note(format!("save {port}"));
        Ok(())
    }
    async fn warm_up(&self, _: &str) -> bool {
        true
    }
    fn set_origin(&self, _: Option<String>) {}
    fn publish(&self, _: &TunnelStatus) {}
}

const ON: Wanted = Wanted {
    enabled: true,
    https_port: 443,
    listener_port: None,
};

async fn until(tunnel: &TunnelService, wanted: impl Fn(&TunnelStatus) -> bool) {
    for _ in 0..500 {
        if wanted(&tunnel.status()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the tunnel stayed at {:?}", tunnel.status());
}

#[tokio::test]
async fn off_removes_our_entry_and_closes_the_listener() {
    let fake = Arc::new(Fake::default());
    let tunnel = TunnelService::new(Arc::new(Host(fake.clone())));
    tunnel.apply(ON).await;
    until(&tunnel, |s| matches!(s, TunnelStatus::Ready { .. })).await;
    tunnel
        .apply(Wanted {
            enabled: false,
            ..ON
        })
        .await;
    assert_eq!(tunnel.status(), TunnelStatus::Off);
    assert!(fake.closed.load(Ordering::SeqCst));
    assert_eq!(*fake.log.lock().unwrap(), ["save 4000", "serve", "off"]);
}

#[tokio::test]
async fn an_entry_someone_else_changed_is_left_alone() {
    let fake = Arc::new(Fake::default());
    let tunnel =
        TunnelService::checking_every(Arc::new(Host(fake.clone())), Duration::from_millis(5));
    tunnel.apply(ON).await;
    *fake.served.lock().unwrap() = Some("http://127.0.0.1:9".into());
    until(&tunnel, |status| {
        matches!(
            status,
            TunnelStatus::Problem {
                problem: TunnelProblem::EntryChanged
            }
        )
    })
    .await;
    tunnel.close().await;
    assert!(fake.closed.load(Ordering::SeqCst));
    assert!(!fake.log.lock().unwrap().contains(&"off".to_owned()));
}
