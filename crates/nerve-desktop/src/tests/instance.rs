use futures::StreamExt as _;

use super::*;

#[test]
fn a_second_launch_hands_its_folders_to_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let Claim::First {
        instance,
        mut requests,
        ..
    } = claim_in(dir.path(), &home, "", &[]).unwrap()
    else {
        panic!("the first claim must win");
    };
    let folders = [PathBuf::from("/work/a")];
    assert!(matches!(
        claim_in(dir.path(), &home, "", &folders).unwrap(),
        Claim::Handed
    ));
    assert_eq!(
        futures::executor::block_on(requests.next()),
        Some(folders.to_vec())
    );
    // Another profile of the same home is its own instance.
    assert!(matches!(
        claim_in(dir.path(), &home, "qa", &[]).unwrap(),
        Claim::First { .. }
    ));
    drop(instance);
    #[cfg(unix)]
    assert!(matches!(
        claim_in(dir.path(), &home, "", &[]).unwrap(),
        Claim::First { .. }
    ));
    // The listener's thread keeps its named pipe until the process ends, as when the app
    // quits, so here only the lock can be seen to be free.
    #[cfg(windows)]
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "lock")
        {
            let lock = File::options().write(true).open(&path).unwrap();
            assert!(lock.try_lock().is_ok(), "{}", path.display());
        }
    }
}

/// A stopped first process still has its socket open: the second launch must
/// give up with a message instead of waiting for it.
#[test]
fn a_first_process_that_never_answers_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let _silent = ListenerOptions::new()
        .name(socket_name(dir.path(), "silent").unwrap())
        .create_sync()
        .unwrap();
    let error = hand_over(dir.path(), "silent", &[]).unwrap_err();
    assert!(error.to_string().contains("does not answer"), "{error}");
}

/// `sun_path` holds 104 bytes on macOS with the final NUL.
#[cfg(unix)]
#[test]
fn the_socket_path_fits_macos_for_any_user_name() {
    // `$TMPDIR` of a user there, 49 bytes.
    let temp = Path::new("/var/folders/3k/0vq1x2y93_d1l5n7j8k9m0q1w2e3r4/T/");
    assert_eq!(temp.as_os_str().len(), 49);
    let dir = temp.join(temp_folder(&"long".repeat(64), true));
    let socket = dir.join(socket_file("nerve-gpui-0123456789abcdef", true));
    assert!(socket.as_os_str().len() <= 103, "{}", socket.display());
}
