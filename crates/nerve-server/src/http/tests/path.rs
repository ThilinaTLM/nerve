use super::*;

fn normal(path: &str) -> String {
    normalize(&path.parse().unwrap()).unwrap().to_string()
}

#[test]
fn resolves_dot_segments_before_routing() {
    assert_eq!(normal("/api/../health?x=%2e"), "/health?x=%2e");
    assert_eq!(normal("/assets/%2e%2E/%2e./secret"), "/secret");
    assert_eq!(normal("//api/health"), "//api/health");
}

#[test]
fn hides_capability_ids() {
    let token = "a".repeat(64);
    assert_eq!(
        loggable(&format!("/ext-frame/{token}/index.html")),
        "/ext-frame/:token/index.html"
    );
    assert_eq!(
        loggable("/html-preview/abc/document"),
        "/html-preview/:id/document"
    );
    assert_eq!(
        loggable("/api/filesystem/html-preview/abc"),
        "/api/filesystem/html-preview/:id"
    );
}
