use std::os::unix::fs::PermissionsExt;

use super::*;

fn script(path: &Path, body: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Another process writes the file: a child that a parallel test starts would inherit an
    // open write handle of this one, and running the script then fails with "Text file busy".
    let written = std::process::Command::new("/bin/sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\""])
        .arg(path)
        .arg(format!("#!/bin/sh\n{body}\n"))
        .status()
        .unwrap();
    assert!(written.success());
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nerve-executable-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

#[test]
fn path_wins_over_version_managers_and_newer_versions_win() {
    let root = root("order");
    let tool = "nerve-test-tool";
    let env = |path: &str| Environment::from([("PATH".to_owned(), path.to_owned())]);
    for version in ["v9.0.0", "v10.1.0"] {
        let bin = root.join(".nvm/versions/node").join(version).join("bin");
        script(&bin.join(tool), "", 0o755);
    }
    script(&root.join("path/nerve-test-tool"), "", 0o644);
    let locator = Locator {
        env: env(&root.join("path").to_string_lossy()),
        home: Some(root.clone()),
        cwd: root.clone(),
        ..Locator::default()
    };
    // The file on PATH is not executable, so the newest version is next.
    assert_eq!(
        locate(tool, &locator),
        Some(root.join(".nvm/versions/node/v10.1.0/bin").join(tool))
    );
    script(&root.join("path/nerve-test-tool"), "", 0o755);
    assert_eq!(locate(tool, &locator), Some(root.join("path").join(tool)));
    assert_eq!(
        locate("./path/nerve-test-tool", &locator),
        Some(root.join("path").join(tool))
    );
    assert_eq!(locate("nerve-no-such-tool", &locator), None);
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn runs_with_its_folder_on_path_and_stops_at_the_time_limit() {
    let root = root("run");
    script(
        &root.join("tool"),
        "echo \"$PATH\"; echo no >&2; exit 3",
        0o755,
    );
    let done = run(&root.join("tool"), &[], Run::default()).await;
    assert_eq!(done.error, None);
    assert_eq!(done.stdout, format!("{}\n", root.display()));
    assert_eq!((done.stderr.as_str(), done.status), ("no\n", Some(3)));

    script(&root.join("slow"), "exec sleep 30", 0o755);
    let slow = run(
        &root.join("slow"),
        &[],
        Run {
            env: Environment::from([("PATH".to_owned(), "/usr/bin:/bin".to_owned())]),
            timeout: Some(Duration::from_millis(100)),
            ..Run::default()
        },
    )
    .await;
    assert!(slow.timed_out && slow.status.is_none());
    std::fs::remove_dir_all(&root).unwrap();
}
