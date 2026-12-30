use super::*;

#[test]
fn a_connect_url_is_reduced_to_its_origin() {
    let url = normalize_remote_url("HTTPS://Host.example:443/path?q=1").unwrap();
    assert_eq!(url, "https://host.example");
    assert_eq!(
        normalize_remote_url("http://10.0.0.2:3748/").unwrap(),
        "http://10.0.0.2:3748"
    );
    assert_eq!(
        normalize_remote_url("ftp://host").unwrap_err().to_string(),
        "Remote daemon URL must use https://, http:// or iroh://."
    );
}

#[test]
fn an_iroh_link_is_reduced_to_its_address() {
    let address = SecretKey::generate().address().to_string();
    let link = format!("{address}/#pair=ABCD-EFGH");
    assert_eq!(normalize_remote_url(&link).unwrap(), address);
    assert!(normalize_remote_url("iroh://host").is_err());
}

struct NoStore;

impl CredentialStore for NoStore {
    fn load(&self, _: &str) -> Option<String> {
        None
    }
    fn save(&self, _: &str, _: &str) {}
    fn forget(&self, _: &str) {}
}

/// Requests with large bodies pass over iroh both ways, and a server that does
/// not know the app reads as a refused credential.
#[test]
fn requests_travel_over_iroh_until_the_app_is_removed() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    const SIZE: usize = 3 << 20;

    let admitted = Arc::new(AtomicBool::new(true));
    let (listener, port) = Link::block_on(async {
        let bound = nerve_iroh::Listener::local(SecretKey::generate()).await;
        let (listener, port) = bound.unwrap();
        let (serving, admitted) = (listener.clone(), admitted.clone());
        tokio::spawn(async move {
            let admits = move |_: &str| admitted.load(Ordering::SeqCst);
            let echo = |mut stream: nerve_iroh::Stream, _| {
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    while !head.ends_with(b"\r\n\r\n") {
                        head.push(stream.read_u8().await.unwrap());
                    }
                    let head = String::from_utf8(head).unwrap().to_lowercase();
                    let mut body = vec![0; if head.starts_with("post") { SIZE } else { 0 }];
                    stream.read_exact(&mut body).await.unwrap();
                    let reply =
                        format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
                    stream.write_all(reply.as_bytes()).await.unwrap();
                    stream.write_all(&body).await.unwrap();
                    let _ = stream.read_u8().await;
                });
            };
            serving.serve(admits, echo).await;
        });
        (listener, port)
    });

    let link = Link::local(listener.address(), port, SecretKey::generate());
    let link = Arc::new(link);
    let sent: Vec<u8> = (0..SIZE).map(|i| (i % 251) as u8).collect();
    let mut reply = agent_over(link.clone(), REQUEST_TIMEOUT)
        .post(format!("{IROH_HOST}/api/echo"))
        .send(sent.as_slice())
        .unwrap();
    let body = reply.body_mut().with_config().limit(SIZE as u64 + 1);
    assert!(body.read_to_vec().unwrap() == sent);

    let origin = listener.address().to_string();
    let server = RemoteServer::new(origin, Some(link), "nd_x".into(), Arc::new(NoStore));
    let target = DaemonTarget::Server(Arc::new(server));
    assert_eq!(health(&target).unwrap(), 200);
    admitted.store(false, Ordering::SeqCst);
    assert_eq!(health(&target).unwrap(), 401);
}

#[test]
fn a_rate_limited_refusal_says_when_to_retry() {
    let body = json!({ "error": { "code": "RATE_LIMITED", "message": "Too many attempts." } });
    assert_eq!(
        refusal(429, &body, Some("30")),
        "Too many attempts. Try again in 30 seconds."
    );
    assert_eq!(
        refusal(500, &Value::Null, None),
        "Request failed with status 500."
    );
}
