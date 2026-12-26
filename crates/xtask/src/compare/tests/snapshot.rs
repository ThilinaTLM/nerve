use super::*;

#[test]
fn an_asset_digest_must_fit_its_file_and_rows_are_listed_per_conversation() {
    let home = std::env::temp_dir().join(format!("nerve-compare-rows-{}", std::process::id()));
    std::fs::create_dir_all(home.join("data")).unwrap();
    std::fs::write(home.join("data/a"), "a").unwrap();
    let right = "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb";
    let row = |conversation: &str, path: &str, digest: &str| json!({ "conversation_id": conversation, "logical_path": path, "digest": digest });
    let mut rows = [
        row("two", "a", "wrong"),
        row("one", "a", right),
        row("two", "missing", right),
    ];
    settle_rows("asset", &mut rows, &home);
    std::fs::remove_dir_all(&home).unwrap();
    assert_eq!(
        rows,
        [
            row("one", "a", "<digest of the file>"),
            row("two", "a", "wrong"),
            row("two", "missing", right),
        ]
    );
}
