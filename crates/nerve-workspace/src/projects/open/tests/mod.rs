use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launch_targets_stay_inside_the_project() {
    let parent = tempfile::tempdir().unwrap();
    let parent = parent.path().canonicalize().unwrap();
    let (root, outside) = (parent.join("project"), parent.join("outside"));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(root.join("src/main.ts"), "").unwrap();
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("escape")).unwrap();

    let target = |path: Option<&'static str>| launch_target(root.clone(), path);
    assert_eq!(target(None).await.unwrap(), root);
    assert_eq!(
        target(Some("src/main.ts")).await.unwrap(),
        root.join("src/main.ts")
    );
    for path in ["../outside", "/tmp/file", "src//file", "missing"] {
        assert!(target(Some(path)).await.is_err(), "{path}");
    }
    let error = target(Some("escape")).await.unwrap_err();
    assert!(error.message.contains("escapes the project root"));
}
