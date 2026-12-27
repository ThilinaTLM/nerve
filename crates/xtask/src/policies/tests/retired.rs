use super::*;

#[test]
fn retired_folders_and_dependencies_are_refused() {
    assert!(!violations("packages/a/src/b.ts", "").is_empty());
    assert!(!violations("js/a.ts", "").is_empty());
    assert!(!violations("scripts/a.ts", "").is_empty());
    assert!(violations("packages/launcher/web.js", "").is_empty());
    assert!(violations("tools/a.ts", "").is_empty());
    let manifest = "[dependencies]\nnapi = \"3\"\nnapi-derive.workspace = true\n";
    assert_eq!(violations("crates/a/Cargo.toml", manifest).len(), 1);
    let manifest = "{\n  \"@nervekit/native\": \"workspace:*\"\n}";
    assert!(!violations("packages/launcher/package.json", manifest).is_empty());
    assert!(violations("packages/launcher/package.json", "{ \"napier\": \"1\" }").is_empty());
}
