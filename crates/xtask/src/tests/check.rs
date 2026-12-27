use super::*;

#[test]
fn reports_backend_crates_in_the_browser_tree() {
    let tree = "nerve-web v1.0.0 (/repo)\nnerve-client v1.0.0\nrusqlite v0.44.0\n\
                nerve-storage v1.0.0\nnerve-storage v1.0.0 (*)\nserde v1.0.0\n";
    assert_eq!(backend_crates(tree), ["nerve-storage", "rusqlite"]);
}

/// `cargo test` and Clippy without packages cover the default members only, in CI too.
#[test]
fn every_crate_is_a_default_member_or_a_client() {
    let root = crate::run::repository_root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let defaults = manifest.split("default-members = [").nth(1).unwrap();
    let defaults = defaults.split(']').next().unwrap();
    for entry in std::fs::read_dir(root.join("crates")).unwrap() {
        let entry = entry.unwrap();
        if !entry.path().join("Cargo.toml").is_file() {
            continue;
        }
        let name = entry.file_name().into_string().unwrap();
        assert_ne!(
            defaults.contains(&format!("\"crates/{name}\"")),
            CLIENT_PACKAGES.contains(&name.as_str()),
            "{name} belongs in either `default-members` or `CLIENT_PACKAGES`"
        );
    }
}
