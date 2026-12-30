use super::*;

/// Badges whose every host has the address `ip`.
fn badges(ip: &'static str) -> Badges {
    let guard = UrlGuard::new(Arc::new(move |_| {
        Box::pin(async move { Ok(vec![ip.to_string()]) })
    }));
    Badges::new(guard, NetworkSettings::from_env(|_| None))
}

#[tokio::test]
async fn only_public_badge_addresses_are_asked_for() {
    let refused = async |ip, address| badges(ip).get(address).await.unwrap_err();
    let other = refused("93.184.215.14", "https://x.test/photo.png").await;
    assert_eq!(other.code, "NOT_A_BADGE");
    for (ip, address) in [
        ("127.0.0.1", "https://intranet.test/badge.svg"),
        ("169.254.169.254", "https://meta.test/badge.svg"),
        ("93.184.215.14", "https://192.168.1.1/badge.svg"),
        ("93.184.215.14", "https://localhost/badge.svg"),
    ] {
        let error = refused(ip, address).await;
        assert!(
            error.message.contains("blocked by host policy"),
            "{address}: {}",
            error.message
        );
    }
}

#[tokio::test]
async fn a_redirect_must_stay_public_and_on_https() {
    let badges = badges("127.0.0.1");
    assert!(badges.check("http://x.test/a.svg").await.is_err());
    assert!(badges.check("https://x.test/a.svg").await.is_err());
}

#[test]
fn only_pictures_count() {
    assert_eq!(
        picture_type("image/SVG+xml; charset=utf-8"),
        Some("image/svg+xml")
    );
    assert_eq!(picture_type("text/html"), None);
}
