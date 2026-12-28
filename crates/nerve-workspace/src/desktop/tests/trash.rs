use super::*;

fn command(os: &str, paths: &[&str]) -> Option<TrashCommand> {
    let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
    trash_command(os, &paths)
}

#[test]
fn platform_commands_carry_the_paths_without_shell_interpolation() {
    let linux = command("linux", &["/a b/c", "/d"]).expect("linux");
    assert_eq!(linux.args, ["trash", "--", "/a b/c", "/d"]);
    // macOS calls the system instead.
    assert!(command("macos", &["/a'b"]).is_none());
    let windows = command("windows", &["C:\\a b", "C:\\d"]).expect("windows");
    assert_eq!(
        windows.env.map(|(_, value)| value).as_deref(),
        Some(r#"["C:\\a b","C:\\d"]"#)
    );
    assert_eq!(windows.args.len(), 4);
    assert!(command("freebsd", &["/a"]).is_none());
}

#[cfg(unix)]
#[test]
fn home_trash_encodes_paths_and_avoids_name_collisions() {
    let root = tempfile::tempdir().expect("temp");
    let trash = root.path().join("Trash");
    let paths: Vec<String> = ["one", "two"]
        .iter()
        .map(|directory| {
            let directory = root.path().join(directory);
            fs::create_dir(&directory).expect("mkdir");
            let file = directory.join("é b.txt");
            fs::write(&file, directory.to_string_lossy().as_bytes()).expect("write");
            file.to_string_lossy().into_owned()
        })
        .collect();
    move_into_xdg(&paths, &trash, SystemTime::now()).expect("trash");
    assert!(!Path::new(&paths[0]).exists());
    let second = fs::read_to_string(trash.join("files/é b.txt.2")).expect("second");
    assert!(second.ends_with("two"));
    let info = fs::read_to_string(trash.join("info/é b.txt.2.trashinfo")).expect("info");
    assert!(info.starts_with("[Trash Info]\nPath=/"));
    assert!(info.contains("/two/%C3%A9%20b.txt\nDeletionDate=2"));

    // A failed move releases the reserved name.
    let missing = vec![root.path().join("gone").to_string_lossy().into_owned()];
    assert!(move_into_xdg(&missing, &trash, SystemTime::now()).is_err());
    assert!(!trash.join("info/gone.trashinfo").exists());
}

/// What the user trashes is the link, never what it points at.
#[cfg(any(target_os = "macos", windows))]
#[tokio::test]
async fn trashing_a_link_to_a_folder_leaves_the_folder() {
    let root = tempfile::tempdir().expect("temp");
    let root = nerve_compat::path::realpath(root.path()).expect("real");
    let (target, link) = (root.join("target"), root.join("link"));
    fs::create_dir(&target).expect("mkdir");
    fs::write(target.join("kept"), "x").expect("write");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    // A junction, which needs no privilege.
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([&link, &target])
            .status()
            .expect("mklink")
            .success()
    );
    move_to_trash(&[link.to_string_lossy().into_owned()])
        .await
        .expect("trash");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(target.join("kept").exists());
}
