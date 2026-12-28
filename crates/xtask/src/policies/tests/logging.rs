use super::*;

#[test]
fn only_tracing_is_used() {
    let file = "crates/nerve-app/src/a.rs";
    assert_eq!(violations(file, "    log::warn!(\"x\");").len(), 1);
    assert!(
        violations(
            file,
            "tracing::warn!(\"x\"); client_log::layer(); log::Level::Info"
        )
        .is_empty()
    );
    let manifest = "crates/nerve-app/Cargo.toml";
    assert_eq!(violations(manifest, "env_logger = \"0.11\"").len(), 1);
    assert!(violations(manifest, "tracing.workspace = true").is_empty());
}
