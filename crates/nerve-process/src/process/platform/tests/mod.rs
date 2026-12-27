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

/// `Start-Process` hands none of the pipes on, like a redirected background server.
#[cfg(windows)]
#[tokio::test]
async fn a_background_process_outlives_the_command_that_started_it() {
    use crate::process::{Containment, InspectionEvidence, ManagedTarget, SpawnSpec, spawn};

    let script = "(Start-Process ping -ArgumentList '-n','60','127.0.0.1' \
                  -WindowStyle Hidden -PassThru).Id";
    let mut command = spawn(SpawnSpec {
        command: "powershell.exe".to_string(),
        args: ["-NoProfile", "-NonInteractive", "-Command", script]
            .map(String::from)
            .to_vec(),
        ..SpawnSpec::default()
    })
    .expect("spawn");
    let mut stdout = Vec::new();
    while let Some(chunk) = command.output.recv().await {
        stdout.extend(chunk.data);
    }
    assert!(!command.closed().await.output_detached);
    drop(command);
    let pid: u32 = String::from_utf8_lossy(&stdout)
        .trim()
        .parse()
        .expect("a PID");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let target = ManagedTarget {
        pid,
        process_group_id: None,
        containment: Containment::JobObject,
        identity: super::identity(pid).expect("an identity"),
    };
    let evidence = super::inspect(&target).evidence;
    super::terminate(&target, "SIGKILL");
    assert_eq!(evidence, InspectionEvidence::AliveVerified);
}

/// powershell → cmd → powershell, and the innermost one says who it is.
#[cfg(windows)]
#[tokio::test]
async fn a_grandchild_is_listed_in_the_job() {
    use crate::process::{OutputStream, SpawnSpec, spawn};

    let script = "cmd /d /c powershell -NoProfile -NonInteractive -Command \
                  '$PID; Start-Sleep 60'";
    let mut command = spawn(SpawnSpec {
        command: "powershell.exe".to_string(),
        args: ["-NoProfile", "-NonInteractive", "-Command", script]
            .map(String::from)
            .to_vec(),
        ..SpawnSpec::default()
    })
    .expect("spawn");
    let mut stdout = Vec::new();
    while !stdout.contains(&b'\n') {
        let chunk = command.output.recv().await.expect("a PID");
        // PowerShell reports its progress on stderr.
        if chunk.stream == OutputStream::Stdout {
            stdout.extend(chunk.data);
        }
    }
    let grandchild: u32 = String::from_utf8_lossy(&stdout)
        .trim()
        .parse()
        .expect("a PID");
    let listed = command.process_ids().expect("the job's processes");
    command.terminate("SIGKILL");
    assert!(listed.contains(&command.pid()), "{listed:?}");
    assert!(listed.contains(&grandchild), "{grandchild} in {listed:?}");
}
