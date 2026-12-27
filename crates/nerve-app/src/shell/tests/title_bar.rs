use super::*;

#[test]
fn recognises_dev_slots_and_typed_paths() {
    assert_eq!(
        dev_slot(std::path::Path::new("/r/nerve/local/slots/8/home")),
        Some(8)
    );
    assert_eq!(dev_slot(std::path::Path::new("/home/me/.nerve")), None);
    assert_eq!(
        typed_path("~/src", Some("/home/me")).as_deref(),
        Some("/home/me/src")
    );
    assert_eq!(typed_path("/tmp/x ", None).as_deref(), Some("/tmp/x"));
    assert_eq!(typed_path("nerve", Some("/home/me")), None);
    assert_eq!(
        typed_path(r"C:\src", None).as_deref(),
        Some(r"C:\src"),
        "a Windows server's paths"
    );
}
