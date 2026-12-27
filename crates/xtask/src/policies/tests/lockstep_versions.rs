use super::*;

#[test]
fn every_released_manifest_has_the_workspace_version() {
    let good = format!(r#"{{ "version": "{VERSION}" }}"#);
    assert!(violation("packages/launcher/package.json", &good).is_none());
    assert!(
        violation(
            "packages/launcher/package.json",
            r#"{ "version": "0.0.1" }"#
        )
        .is_some()
    );
    assert!(violation("crates/nerve-storage/migrator/dist/package.json", "{}").is_none());
    let manifest = "[package]\nname = \"a\"\nversion.workspace = true\n";
    assert!(violation("crates/a/Cargo.toml", manifest).is_none());
    assert!(violation("crates/a/Cargo.toml", "[package]\nversion = \"1\"\n").is_some());
}
