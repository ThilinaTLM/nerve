use super::*;

#[test]
fn any_web_page_may_be_a_client_but_not_frames_files_or_extensions() {
    for origin in ["http://127.0.0.1:3750", "https://pc.tail1.ts.net:8443"] {
        assert!(is_web_client_origin(origin), "{origin}");
    }
    for origin in [
        "",
        "null",
        "file://localhost",
        "chrome-extension://abc",
        "http://",
    ] {
        assert!(!is_web_client_origin(origin), "{origin}");
    }
}
