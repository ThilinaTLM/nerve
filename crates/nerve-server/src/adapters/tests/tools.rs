//! The adapter's share of the reference's `tool-host.adapter.test.ts`: the configured shell and
//! background commands over the process host.

use super::*;
#[cfg(unix)]
use nerve_process::shell::{PrepareShell, prepare_shell};

#[tokio::test]
async fn an_unusable_configured_shell_is_reported_with_the_setting() {
    let root = tempfile::tempdir().unwrap();
    let missing = root
        .path()
        .join("no-such-shell")
        .to_string_lossy()
        .into_owned();
    let error = shell_path(Some(missing)).await.unwrap_err();
    assert_eq!(error.details.unwrap()["code"], "SHELL_UNAVAILABLE");
}

#[cfg(unix)]
#[tokio::test]
async fn a_started_command_reports_readiness_its_exit_and_is_reattached() {
    let root = tempfile::tempdir().unwrap();
    let prepared = prepare_shell(PrepareShell {
        command: "echo READY; sleep 2".into(),
        cwd: root.path().to_string_lossy().into_owned(),
        env: Default::default(),
        shell_path: None,
        login: false,
        project_environment: Some(false),
    })
    .unwrap();
    let commands = Commands::default();
    let command = commands
        .start(StartShell {
            prepared,
            artifact_dir: root.path().join("out"),
            timeout: None,
            on_output: None,
        })
        .await
        .unwrap();
    let ready = command
        .await_readiness(&Ready::Pattern("READY".into()), &CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(ready, Readiness::Ready { .. }));
    let exit = command.wait().await.unwrap();
    assert_eq!(exit.exit_code, Some(0));
    assert!(matches!(exit.status, ProcessEnd::Completed));
    assert!(commands.reattach("unknown").await.unwrap().is_none());
}
