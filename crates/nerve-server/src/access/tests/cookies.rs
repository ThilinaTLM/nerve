use axum::http::HeaderValue;

use super::*;

fn headers(cookie: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, HeaderValue::from_static(cookie));
    headers
}

#[test]
fn reads_what_it_writes() {
    let cookie = session("nd_a b;c", "Thu, 01 Jan 2030 00:00:00 GMT", true);
    assert!(cookie.starts_with("__Host-nerve_session=nd_a%20b%3Bc; "));
    assert!(cookie.ends_with("; Secure"));
    let parsed = parse(&headers("a=1; nerve_session=nd_a%20b%3Bc; flag")).unwrap();
    assert_eq!(get(&parsed, SESSION), Some("nd_a b;c"));
    assert_eq!(get(&parsed, "flag"), Some(""));
}

#[test]
fn a_malformed_escape_fails() {
    assert_eq!(parse(&headers("x=%2")), Err(MalformedCookie));
    assert_eq!(parse(&headers("x=%zz")), Err(MalformedCookie));
}

#[test]
fn writes_http_dates() {
    assert_eq!(
        http_date(1_767_225_600_000).as_deref(),
        Some("Thu, 01 Jan 2026 00:00:00 GMT")
    );
}

#[test]
fn device_cookies_expire_with_the_device_and_are_secure_over_https() {
    let expires = http_date(1_893_456_000_000).unwrap();
    assert!(expires.starts_with("Tue, 01 Jan 2030"), "{expires}");
    let plain = session("nd_x", &expires, false);
    assert!(plain.starts_with("nerve_session="), "{plain}");
    assert!(plain.contains(&expires) && !plain.contains("Secure"));
    let secure = session("nd_x", &expires, true);
    assert!(secure.starts_with("__Host-nerve_session="), "{secure}");
    assert!(secure.contains("; Secure"));
}
