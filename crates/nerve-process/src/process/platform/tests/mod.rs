#[cfg(unix)]
#[tokio::test]
async fn preserves_status_and_output_when_identity_collection_loses_exit_race() {
    use tokio::io::AsyncReadExt;

    let mut child = tokio::process::Command::new("sh")
        .args(["-c", "printf completed; exit 7"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id().unwrap();
    // Force the race deterministically instead of depending on scheduling.
    assert_eq!(child.wait().await.unwrap().code(), Some(7));
    let identity = super::spawned_identity(&mut child, pid, Err("missing".into())).unwrap();
    assert_eq!(identity, format!("exited:{pid}"));
    assert_eq!(child.wait().await.unwrap().code(), Some(7));
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .await
        .unwrap();
    assert_eq!(output, "completed");

    let target = crate::process::ManagedTarget {
        pid,
        process_group_id: Some(pid),
        containment: crate::process::Containment::ProcessGroup,
        identity,
    };
    #[cfg(target_os = "linux")]
    let guard = super::ContainmentGuard(None);
    #[cfg(target_os = "macos")]
    let guard = super::ContainmentGuard;
    // An invalid signal would yield an error if the signaling path ran.
    let result = guard.terminate(&target, "invalid").unwrap();
    assert_eq!(
        result,
        crate::process::TerminationResult::not_attempted(
            crate::process::TerminationMethod::None,
            None,
        )
    );
}

#[cfg(unix)]
#[tokio::test]
async fn identity_failure_for_a_live_child_remains_an_error() {
    let mut child = tokio::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let pid = child.id().unwrap();
    assert_eq!(
        super::spawned_identity(&mut child, pid, Ok("stable".into())),
        Ok("stable".into())
    );
    assert_eq!(
        super::spawned_identity(&mut child, pid, Err("denied".into())),
        Err("denied".into())
    );
    child.kill().await.unwrap();
}

#[cfg(unix)]
#[test]
fn translates_supported_posix_signals() {
    assert_eq!(super::posix_signal("SIGTERM"), Ok(libc::SIGTERM));
    assert!(super::posix_signal("SIGUSR1").is_err());
}
