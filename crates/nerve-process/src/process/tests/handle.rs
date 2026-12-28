//! Unix only: these run shell scripts.
#![cfg(unix)]

use std::time::Duration;

use super::*;

fn shell(script: &str) -> SpawnSpec {
    SpawnSpec {
        command: "sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        ..SpawnSpec::default()
    }
}

/// Reads everything and returns (stdout, stderr, closed).
async fn finish(mut process: ManagedProcess) -> (Vec<u8>, String, ProcessClosed) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    while let Some(chunk) = process.output.recv().await {
        match chunk.stream {
            OutputStream::Stdout => stdout.extend(chunk.data),
            OutputStream::Stderr => stderr.extend(chunk.data),
        }
    }
    let closed = process.closed().await;
    (
        stdout,
        String::from_utf8_lossy(&stderr).into_owned(),
        closed,
    )
}

#[cfg(unix)]
#[tokio::test]
async fn delivers_both_streams_and_the_exit_code() {
    let process = spawn(shell("printf out; printf err >&2; exit 3")).expect("spawn");
    let (stdout, stderr, closed) = finish(process).await;
    assert_eq!(stdout, b"out");
    assert_eq!(stderr, "err");
    assert_eq!(closed.exit.exit_code, Some(3));
    assert_eq!(closed.exit.reason, ExitReason::Exited);
    assert!(!closed.output_detached);
}

#[cfg(unix)]
#[tokio::test]
async fn a_slow_reader_still_gets_every_byte() {
    let mut spec = shell("head -c 3000000 /dev/zero");
    spec.policy.output = Some(crate::process::RequestedOutputPolicy {
        queue_bytes: Some(4096.0),
        batch_bytes: Some(1024.0),
        ..Default::default()
    });
    let process = spawn(spec).expect("spawn");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (stdout, _, closed) = finish(process).await;
    assert_eq!(stdout.len(), 3_000_000);
    assert_eq!(closed.stats.total_omitted(), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn appends_the_omission_notice() {
    let mut spec = shell("printf 0123456789");
    spec.policy.output = Some(crate::process::RequestedOutputPolicy {
        total_bytes: Some(4.0),
        overflow: Some("truncate".to_string()),
        ..Default::default()
    });
    let (stdout, stderr, _) = finish(spawn(spec).expect("spawn")).await;
    assert_eq!(stdout, b"0123");
    assert_eq!(
        stderr,
        "\n[6 output bytes omitted by native process policy]\n"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn detaches_from_a_descendant_that_holds_the_pipes() {
    for descendant in ["sleep 5", "while :; do echo tick; sleep 0.01; done"] {
        let mut spec = shell(&format!("({descendant}) & echo root done"));
        spec.detach_output_after_exit = true;
        let process = spawn(spec).expect("spawn");
        let target = process.target();
        let (stdout, stderr, closed) =
            tokio::time::timeout(Duration::from_secs(4), finish(process))
                .await
                .expect("closes while the descendant lives");
        assert!(closed.output_detached);
        assert!(String::from_utf8_lossy(&stdout).contains("root done"));
        assert_eq!(stderr, format!("\n{DETACH_NOTICE}\n"));
        // The root is gone, so the group is signalled directly.
        let group = format!("-{}", target.pid);
        let killed = std::process::Command::new("kill")
            .args(["-KILL", "--", &group])
            .status()
            .expect("kill");
        assert!(killed.success(), "the descendant was still alive");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn detaches_from_a_flood_that_keeps_the_queue_full() {
    let mut spec = shell("yes & sleep 0.1");
    spec.detach_output_after_exit = true;
    spec.policy.output = Some(crate::process::RequestedOutputPolicy {
        queue_bytes: Some(65536.0),
        batch_bytes: Some(16384.0),
        ..Default::default()
    });
    let mut process = spawn(spec).expect("spawn");
    let read = async {
        // Slower than the writer, so output is always queued.
        while process.output.recv().await.is_some() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        process.closed().await
    };
    let closed = tokio::time::timeout(Duration::from_secs(10), read).await;
    let group = format!("-{}", process.target().pid);
    let _ = std::process::Command::new("kill")
        .args(["-KILL", "--", &group])
        .status();
    assert!(
        closed
            .expect("closes while the flood goes on")
            .output_detached
    );
}

#[cfg(unix)]
#[tokio::test]
async fn terminate_and_wall_time_stop_the_tree() {
    let process = spawn(shell("sleep 30 & wait")).expect("spawn");
    assert!(process.terminate("SIGKILL").attempted);
    let (_, _, closed) = finish(process).await;
    assert_eq!(closed.exit.signal.as_deref(), Some("SIGKILL"));

    let mut spec = shell("sleep 30 & wait");
    spec.policy.wall_time_ms = Some(100.0);
    let (_, _, closed) = finish(spawn(spec).expect("spawn")).await;
    assert_eq!(closed.exit.reason, ExitReason::Timeout);
}

#[tokio::test]
async fn low_priority_reaches_what_the_command_starts() {
    async fn nice(low_priority: bool) -> i32 {
        let mut spec = shell("sh -c 'ps -o nice= -p $$'");
        spec.policy.low_priority = low_priority;
        let (stdout, _, closed) = finish(spawn(spec).expect("spawn")).await;
        assert_eq!(closed.exit.exit_code, Some(0));
        String::from_utf8(stdout).unwrap().trim().parse().unwrap()
    }
    let normal = nice(false).await;
    assert_eq!(nice(true).await, (normal + 10).min(19));
}
