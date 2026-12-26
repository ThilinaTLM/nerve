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
        "Remote daemon URL must use http:// or https://."
    );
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
