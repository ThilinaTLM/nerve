#![cfg(unix)]

use std::time::{Duration, Instant};

use nerve_process::shell::{PrepareShell, prepare_shell};
use tokio_util::sync::CancellationToken;

use super::readiness::detect_url;
use super::*;

fn prepared(command: &str, cwd: &Path) -> PreparedShell {
    prepare_shell(PrepareShell {
        command: command.to_string(),
        cwd: cwd.to_string_lossy().into_owned(),
        shell_path: Some("/bin/sh".to_string()),
        project_environment: Some(false),
        ..Default::default()
    })
    .unwrap()
}

async fn start(host: &ProcessHost, command: &str, dir: &Path) -> BackgroundCommand {
    host.start(StartCommand {
        prepared: prepared(command, dir),
        artifact_dir: dir.join("artifacts"),
        timeout: None,
        on_progress: None,
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn captures_both_streams_in_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let command = start(&host, "printf out; sleep 0.1; printf err >&2", dir.path()).await;
    let exit = command.wait().await.unwrap();
    assert_eq!(exit.status, CommandStatus::Completed);
    assert_eq!(exit.exit_code, Some(0));
    assert_eq!(
        std::fs::read_to_string(command.output_file()).unwrap(),
        "outerr"
    );
    assert!(host.reattach(command.process_ref()).is_none());
}

#[tokio::test]
async fn settles_while_a_background_child_holds_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let started = Instant::now();
    let command = start(&host, "sleep 5 & echo $!; echo done", dir.path()).await;
    assert_eq!(
        command.wait().await.unwrap().status,
        CommandStatus::Completed
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    let output = std::fs::read_to_string(command.output_file()).unwrap();
    assert!(output.contains("done"));
    assert!(output.contains("background processes still hold its output"));
    let child: i32 = output.lines().next().unwrap().parse().unwrap();
    let alive = std::process::Command::new("kill")
        .args(["-0", &child.to_string()])
        .status()
        .unwrap();
    assert!(alive.success(), "the background child stays alive");
    std::process::Command::new("kill")
        .args(["-9", &child.to_string()])
        .status()
        .unwrap();
}

#[tokio::test]
async fn cancel_stops_a_running_command() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let command = start(&host, "sleep 30", dir.path()).await;
    assert!(host.reattach(command.process_ref()).is_some());
    command.cancel().await.unwrap();
    assert_eq!(
        command.wait().await.unwrap().status,
        CommandStatus::Cancelled
    );
}

#[tokio::test]
async fn output_is_cut_at_the_capture_limit() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let command = start(&host, "head -c 17000000 /dev/zero", dir.path()).await;
    command.wait().await.unwrap();
    let output = std::fs::read(command.output_file()).unwrap();
    assert!(output.len() <= PROCESS_OUTPUT_LIMIT_BYTES);
    assert!(
        String::from_utf8_lossy(&output)
            .contains("[Nerve: process output truncated at capture limit]")
    );
}

#[tokio::test]
async fn readiness_matches_output_or_reports_exit_and_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let never = CancellationToken::new();
    let command = start(&host, "echo Listening; sleep 30", dir.path()).await;
    let pattern = |text: &str| Readiness::Pattern(text.to_string());
    let ready = host
        .await_readiness(&command, &pattern("Listen(?=ing)"), None, &never)
        .await
        .unwrap();
    assert_eq!(ready.status, ReadinessStatus::Ready);
    let timed_out = host
        .await_readiness(
            &command,
            &pattern("listening"),
            Some(Duration::from_millis(200)),
            &never,
        )
        .await
        .unwrap();
    assert_eq!(timed_out.status, ReadinessStatus::TimedOut);
    command.cancel().await.unwrap();
    let exited = host
        .await_readiness(&command, &pattern("never"), None, &never)
        .await
        .unwrap();
    assert_eq!(exited.status, ReadinessStatus::Exited);
}

#[test]
fn detected_urls_stop_at_escapes() {
    assert_eq!(
        detect_url("Local: \u{1b}[36mhttp://localhost:5173/\u{1b}[0m"),
        Some("http://localhost:5173/")
    );
    assert_eq!(detect_url("httpx https:// http://a b"), Some("http://a"));
    assert_eq!(detect_url("none"), None);
}

#[tokio::test]
async fn a_capped_capture_keeps_room_for_the_notice_and_the_diagnostic() {
    use nerve_process::process::{OutputChunk, OutputStream};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("combined");
    let file = tokio::fs::File::create(&path).await.unwrap();
    let mut capture = super::capture::Capture::new(file, true, None);
    let (send, output) = tokio::sync::mpsc::channel(2);
    for data in [b"PROBE\n".to_vec(), vec![b'x'; PROCESS_OUTPUT_LIMIT_BYTES]] {
        let stream = OutputStream::Stdout;
        send.send(OutputChunk { stream, data }).await.unwrap();
    }
    drop(send);
    capture.drain(output).await.unwrap();
    capture
        .finish(Some("diagnostic\n".to_owned()))
        .await
        .unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.starts_with("PROBE\n"));
    assert!(written.ends_with("capture limit]\ndiagnostic\n"));
    assert!(written.len() <= PROCESS_OUTPUT_LIMIT_BYTES);
}

#[tokio::test]
async fn a_capture_reports_write_errors() {
    use nerve_process::process::{OutputChunk, OutputStream};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("combined");
    std::fs::write(&path, "").unwrap();
    // Opened for reading, so every write fails.
    let file = tokio::fs::File::open(&path).await.unwrap();
    let mut capture = super::capture::Capture::new(file, false, None);
    let (send, output) = tokio::sync::mpsc::channel(1);
    send.send(OutputChunk {
        stream: OutputStream::Stdout,
        data: b"pending".to_vec(),
    })
    .await
    .unwrap();
    drop(send);
    let drained = capture.drain(output).await;
    assert!(drained.is_err() || capture.finish(None).await.is_err());
}

#[tokio::test]
async fn a_command_that_ignores_sigterm_is_killed_after_the_grace_period() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let command = start(&host, "trap '' TERM; echo ready; sleep 30", dir.path()).await;
    let never = CancellationToken::new();
    let ready = Readiness::Pattern("ready".to_string());
    host.await_readiness(&command, &ready, None, &never)
        .await
        .unwrap();
    let started = Instant::now();
    command.cancel().await.unwrap();
    assert!(started.elapsed() >= Duration::from_secs(4));
    assert_eq!(
        command.wait().await.unwrap().status,
        CommandStatus::Cancelled
    );
}

#[tokio::test]
async fn an_exit_code_and_a_timeout_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let host = ProcessHost::new();
    let failed = start(&host, "exit 23", dir.path()).await;
    let exit = failed.wait().await.unwrap();
    assert_eq!(
        (exit.status, exit.exit_code),
        (CommandStatus::Failed, Some(23))
    );
    let timed = host
        .start(StartCommand {
            prepared: prepared("sleep 30", dir.path()),
            artifact_dir: dir.path().join("timed"),
            timeout: Some(Duration::from_millis(200)),
            on_progress: None,
        })
        .await
        .unwrap();
    assert_eq!(timed.wait().await.unwrap().status, CommandStatus::TimedOut);
}

#[tokio::test]
async fn a_spawn_failure_names_the_folder_and_not_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing-directory");
    let prepared = prepared("PRIVATE_SUBMITTED_COMMAND", &missing);
    let failed = ProcessHost::new()
        .start(StartCommand {
            prepared,
            artifact_dir: dir.path().join("artifacts"),
            timeout: None,
            on_progress: None,
        })
        .await;
    let Err(error) = failed else {
        panic!("the spawn fails");
    };
    assert!(error.message.contains("missing-directory"));
    assert!(!error.message.contains("PRIVATE_SUBMITTED_COMMAND"));
}

