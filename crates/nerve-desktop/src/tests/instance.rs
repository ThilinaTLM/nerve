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
    assert!(matches!(
        claim_in(dir.path(), &home, "", &[]).unwrap(),
        Claim::First { .. }
    ));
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
