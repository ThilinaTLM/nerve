use super::*;

#[test]
fn the_manifest_names_the_version_and_every_file() {
    let root = std::env::temp_dir().join(format!("xtask-manifest-{}", std::process::id()));
    let source = root.join("source");
    let out = root.join("out");
    fs::create_dir_all(source.join("lazy")).expect("folders");
    fs::write(source.join("main.js"), "1").expect("file");
    fs::write(source.join("lazy/chunk.js"), "2").expect("file");
    copy_tree(&source, &out.join("pi-sidecar")).expect("copy");
    fs::write(out.join("manifest.json"), "old").expect("file");
    write_manifest(&out).expect("manifest");
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("manifest.json")).expect("read"))
            .expect("json");
    assert_eq!(
        manifest,
        json!({ "version": VERSION, "files": ["pi-sidecar/lazy/chunk.js", "pi-sidecar/main.js"] })
    );
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn an_unchanged_folder_stays_in_place() {
    let root = std::env::temp_dir().join(format!("xtask-replace-{}", std::process::id()));
    let (new, old) = (root.join("new"), root.join("old"));
    for folder in [&new, &old] {
        fs::create_dir_all(folder).expect("folder");
        fs::write(folder.join("main.js"), "1").expect("file");
    }
    replace(&new, &old).expect("same");
    assert!(new.exists(), "nothing was moved");
    fs::write(new.join("main.js"), "2").expect("file");
    replace(&new, &old).expect("changed");
    assert_eq!(fs::read_to_string(old.join("main.js")).expect("read"), "2");
    assert!(!new.exists());
    fs::remove_dir_all(root).expect("cleanup");
}
