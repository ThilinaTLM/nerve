use super::*;

#[test]
fn serde_writers_are_refused_in_backend_sources() {
    let line = "let text = serde_json::to_string(&value)?;";
    assert_eq!(violations("crates/nerve-server/src/a.rs", line).len(), 1);
    assert!(violations("crates/nerve-server/src/tests/a.rs", line).is_empty());
    assert!(violations("crates/nerve-client/src/a.rs", line).is_empty());
    let allowed = format!("{ALLOW}: counts bytes\n{line}");
    assert!(violations("crates/nerve-server/src/a.rs", &allowed).is_empty());
}
