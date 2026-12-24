use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn answering(answers: &'static [&'static str]) -> UrlGuard {
    UrlGuard::new(Arc::new(move |_| -> Lookup {
        let answer = answers.iter().map(|a| (*a).to_owned()).collect();
        Box::pin(std::future::ready(Ok(answer)))
    }))
}

/// A guard that must not look anything up.
fn no_dns() -> UrlGuard {
    UrlGuard::new(Arc::new(|host| -> Lookup {
        panic!("DNS must not be used for {host}")
    }))
}

fn code<T: std::fmt::Debug>(result: Result<T, GuardError>) -> &'static str {
    result.unwrap_err().code().unwrap()
}

const DENIED: &str = "WEB_FETCH_PRIVATE_NETWORK_DENIED";

#[tokio::test]
async fn allows_public_destinations_and_rejects_other_urls() {
    let guard = answering(&["93.184.216.34"]);
    let url = guard
        .check("https://Example.com/path", false)
        .await
        .unwrap();
    assert_eq!(url.host_str(), Some("example.com"));
    for (raw, expected) in [
        ("nonsense", "WEB_FETCH_INVALID_URL"),
        ("ftp://example.com", "WEB_FETCH_UNSUPPORTED_PROTOCOL"),
        (
            "https://user@example.com",
            "WEB_FETCH_URL_CREDENTIALS_DENIED",
        ),
        (
            "https://:pw@example.com",
            "WEB_FETCH_URL_CREDENTIALS_DENIED",
        ),
    ] {
        assert_eq!(code(guard.check(raw, false).await), expected, "{raw}");
    }
}

#[tokio::test]
async fn blocks_local_names_private_answers_and_literals() {
    for raw in [
        "http://localhost:3000",
        "http://a.localhost./",
        "http://metadata.google.internal",
        "http://169.254.169.254/latest/meta-data",
        "http://2130706433/",
        "http://[::1]/",
        "http://[64:ff9b::7f00:1]/",
        "http://[2002:a00:1::]/",
    ] {
        assert_eq!(code(no_dns().check(raw, false).await), DENIED, "{raw}");
    }
    let private = answering(&["93.184.216.34", "10.0.0.8"]);
    let error = private
        .check("https://public.example/x", false)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        GuardError::PrivateNetwork { details } if details["origin"] == "https://public.example"
    ));
    let none = answering(&[]);
    assert_eq!(code(none.check("http://a.example", false).await), DENIED);
    no_dns()
        .check("http://[2606:4700:4700::1111]/", false)
        .await
        .unwrap();
    no_dns().check("http://127.0.0.1:3747", true).await.unwrap();
}

#[tokio::test]
async fn refuses_a_name_that_turns_private_before_the_connection() {
    let calls = Arc::new(AtomicUsize::new(0));
    let guard = UrlGuard::new(Arc::new(move |_| -> Lookup {
        let answer = match calls.fetch_add(1, Ordering::Relaxed) {
            0 => "93.184.216.34",
            _ => "127.0.0.1",
        };
        Box::pin(std::future::ready(Ok(vec![answer.to_owned()])))
    }));
    guard.check("http://rebind.example/", false).await.unwrap();
    assert_eq!(code(guard.resolve("rebind.example").await), DENIED);
}

#[test]
fn classifies_special_ranges() {
    for address in [
        "0.0.0.0",
        "0.1.2.3",
        "10.1.2.3",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.1.1",
        "172.16.0.1",
        "192.0.2.1",
        "192.168.1.1",
        "198.51.100.1",
        "203.0.113.1",
        "::",
        "::1",
        "::10.0.0.1",
        "::7f00:1",
        "::ffff:127.0.0.1",
        "::ffff:7f00:1",
        "64:ff9b::7f00:1",
        "64:ff9b::10.0.0.1",
        "64:ff9b:1::1",
        "64:ff9b:1:abcd::1",
        "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        "2001:db8::1",
        "2002:7f00:1::1",
        "2002:c0a8:101::",
        "3fff::1",
        "fc00::1",
        "fd12::1",
        "fe80::1%eth0",
        "febf::1",
        "ff02::1",
        "not an address",
        "010.0.0.1",
    ] {
        assert!(is_non_public_address(address), "{address}");
    }
    for address in [
        "1.1.1.1",
        "64:ff9b::808:808",
        "2002:808:808::1",
        "::ffff:8.8.8.8",
        "2606:4700:4700::1111",
    ] {
        assert!(!is_non_public_address(address), "{address}");
    }
}
