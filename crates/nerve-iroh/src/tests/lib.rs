use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;

async fn echo(link: &Link) -> std::io::Result<String> {
    let mut stream = link.open().await.map_err(std::io::Error::other)?;
    stream.write_all(b"ping").await?;
    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await?;
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

#[test]
fn an_address_is_read_from_a_link() {
    let address = SecretKey::generate().address();
    let link = format!("{address}/#pair=ABCD-EFGH").replacen("iroh", "IROH", 1);
    assert_eq!(link.parse::<Address>().unwrap(), address);
    assert!("iroh://nonsense".parse::<Address>().is_err());
    assert!("https://host".parse::<Address>().is_err());
}

#[test]
fn a_stored_key_keeps_its_address() {
    let key = SecretKey::generate();
    let read = SecretKey::parse(&key.to_hex()).unwrap();
    assert_eq!(read.address(), key.address());
}

/// A stranger gets no stream through, an admitted app does over a new connection,
/// and one that was removed loses the connection it has.
#[tokio::test(flavor = "multi_thread")]
async fn only_admitted_keys_get_through() {
    let (listener, port) = Listener::local(SecretKey::generate()).await.unwrap();
    let key = SecretKey::generate();
    let expected = key.address().0.to_string();
    let admitted = Arc::new(AtomicBool::new(false));
    let serving = {
        let (listener, admitted) = (listener.clone(), admitted.clone());
        tokio::spawn(async move {
            let admits = move |peer: &str| peer == expected && admitted.load(Ordering::SeqCst);
            let accept = |mut stream: Stream, _| {
                tokio::spawn(async move {
                    let mut buffer = [0; 4];
                    while stream.read_exact(&mut buffer).await.is_ok() {
                        let _ = stream.write_all(&buffer).await;
                    }
                });
            };
            listener.serve(admits, accept).await;
        })
    };

    let link = Link::local(listener.address(), port, key);
    assert!(echo(&link).await.is_err());
    assert!(link.refused());

    admitted.store(true, Ordering::SeqCst);
    assert_eq!(echo(&link).await.unwrap(), "ping");
    assert!(!link.refused());

    admitted.store(false, Ordering::SeqCst);
    assert!(echo(&link).await.is_err());
    assert!(link.refused());

    listener.close().await;
    serving.await.unwrap();
}
