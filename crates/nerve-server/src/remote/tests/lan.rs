use axum::routing::get;
use nerve_protocol::ports::NoticeSink;
use nerve_storage::paths::HomePaths;
use serde_json::Value;

use super::*;
use crate::http::client::ClientResolution;
use crate::http::host::HostAllowlist;

struct Silent;

impl NoticeSink for Silent {
    fn publish(&self, _: &str, _: Value) {}
    fn publish_to(&self, _: &[String], _: &str, _: Value) {}
}

async fn lan(home: &std::path::Path, port: u16) -> Lan {
    let settings = HomeSettings::new(HomePaths::new(home));
    settings.load(true).await.unwrap();
    let network = Arc::new(Network::default());
    let allowlist = HostAllowlist::new("127.0.0.1", "", network.clone());
    let router = Router::new().route("/app", get(|| async { "the app" }));
    let (lease, _) = DaemonLease::claim(home).unwrap();
    Lan::new(Parts {
        home: home.to_owned(),
        front: Front::new(allowlist, ClientResolution::default, router),
        network,
        board: Arc::new(Board::new(Arc::new(Silent))),
        settings,
        port: Some(port),
        always: None,
        lease: Arc::new(lease),
        daemon_file: DaemonFile {
            daemon_id: "daemon_test".into(),
            pid: 1.0,
            host: "127.0.0.1".into(),
            port: 1.0,
            url: "http://127.0.0.1:1".into(),
            mobile_https: None,
            started_at: String::new(),
            last_heartbeat_at: None,
            crash_reported_at: None,
            crash_report_path: None,
            argv: None,
            data_dir: String::new(),
            version: String::new(),
        },
        stop: CancellationToken::new(),
    })
}

async fn free_port() -> u16 {
    let socket = listener::bind(ANY, 0).await.unwrap();
    socket.local_addr().unwrap().port()
}

#[tokio::test]
async fn serves_the_app_over_https_only_and_stops_when_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port().await;
    let lan = lan(dir.path(), port).await;
    lan.apply(true).await;
    let https = lan.0.parts.network.lan_https().unwrap();

    let plain = reqwest::Client::builder().no_proxy().build().unwrap();
    let ask = async |path: &str| {
        let reply = plain.get(format!("http://127.0.0.1:{port}{path}")).send();
        let reply = reply.await.unwrap();
        (reply.status().as_u16(), reply.text().await.unwrap())
    };
    let (status, page) = ask("/mobile-setup").await;
    assert_eq!(status, 200);
    assert!(page.contains(&format!("http://127.0.0.1:{port}/nerve-local-ca.pem")));
    assert_eq!(ask("/nerve-local-ca.pem").await.1, https.ca_cert_pem);
    assert_eq!(ask("/app").await.0, 404);

    let ca = reqwest::Certificate::from_pem(https.ca_cert_pem.as_bytes()).unwrap();
    let secure = reqwest::Client::builder()
        .no_proxy()
        .tls_certs_only([ca])
        .build()
        .unwrap();
    let reply = secure.get(format!("https://127.0.0.1:{port}/app")).send();
    assert_eq!(reply.await.unwrap().text().await.unwrap(), "the app");

    lan.apply(false).await;
    assert!(lan.0.parts.network.lan_https().is_none());
    listener::bind(ANY, port).await.expect("the port is free");
}

#[tokio::test]
async fn a_port_in_use_is_reported_and_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let taken = listener::bind(ANY, 0).await.unwrap();
    let port = taken.local_addr().unwrap().port();
    let lan = lan(dir.path(), port).await;
    lan.apply(true).await;
    let problem = RemoteAccessProblem::PortInUse {
        https_port: i64::from(port),
    };
    assert_eq!(
        *lan.0.status.lock().unwrap(),
        RemoteAccessState::Problem { problem }
    );
    drop(taken);
    lan.apply(true).await;
    assert!(lan.0.parts.network.lan_https().is_some());
}
