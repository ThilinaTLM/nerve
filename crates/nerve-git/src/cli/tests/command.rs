use std::sync::Mutex;

use super::*;
use crate::cli::{FailureCategory, safe_git_failure};
#[cfg(unix)]
use crate::git::test_support::Fixture;

#[cfg(unix)]
async fn run(
    cwd: &Path,
    args: &[&str],
    options: CommandOptions,
) -> Result<CommandOutput, GitError> {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    run_command(
        Program::Git,
        cwd,
        &args,
        &options,
        &CancellationToken::new(),
        None,
    )
    .await
}

#[cfg(unix)]
#[tokio::test]
async fn returns_output_and_reports_stderr_as_the_failure() {
    let fixture = Fixture::new();
    let version = run(&fixture.path, &["--version"], CommandOptions::default()).await;
    assert!(version.expect("git").stdout.starts_with("git version"));
    let error = run(
        &fixture.path,
        &["no-such-command"],
        CommandOptions::default(),
    )
    .await
    .expect_err("fails");
    let GitError::Command(error) = error else {
        panic!("{error:?}");
    };
    assert_eq!(error.code, Some(1));
    assert!(error.to_string().contains("not a git command"));
}

#[cfg(unix)]
#[tokio::test]
async fn timeouts_and_cancels_stop_the_tree() {
    let fixture = Fixture::new();
    let slow = ["-c", "alias.slow=!sleep 30", "slow"];
    let options = CommandOptions {
        timeout: Some(Duration::from_millis(200)),
        ..CommandOptions::default()
    };
    let error = run(&fixture.path, &slow, options)
        .await
        .expect_err("times out");
    assert_eq!(safe_git_failure(&error).category, "timeout");

    let cancel = CancellationToken::new();
    let args: Vec<String> = slow.iter().map(|arg| arg.to_string()).collect();
    let task = {
        let (cancel, path) = (cancel.clone(), fixture.path.clone());
        tokio::spawn(async move {
            let options = CommandOptions::default();
            run_command(Program::Git, &path, &args, &options, &cancel, None).await
        })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), task).await;
    assert_eq!(
        result.expect("in time").expect("task"),
        Err(GitError::Cancelled)
    );
}

#[test]
fn classifies_only_known_diagnostics() {
    let error = |stderr: &str| {
        GitError::from(GitCommandError::new(
            "git pull",
            Some(1),
            stderr.into(),
            String::new(),
        ))
    };
    let diverged = error("hint\r\nfatal: Not possible to fast-forward, aborting.\r\n");
    assert_eq!(
        safe_git_failure(&diverged).category,
        FailureCategory::NonFastForward.as_str()
    );
    let secret = safe_git_failure(&error("https://user:token@host failed"));
    assert_eq!(secret.category, "git");
    assert!(!secret.message.contains("token"));
}

#[test]
fn progress_lets_only_known_phases_through() {
    let seen = Mutex::new(Vec::new());
    let report = |progress: GitProgress| {
        if let Ok(mut seen) = seen.lock() {
            seen.push((progress.phase, progress.completed));
        }
    };
    let mut parser = ProgressParser::default();
    parser.push("remote: Counting objects:  4".as_bytes(), &report);
    parser.push(b"0% (2/5)\rremote: Counting objects:  40%\r", &report);
    parser.push(b"token=secret: 10%\nenter password\n", &report);
    let seen = seen.into_inner().expect("seen");
    assert_eq!(
        seen,
        [
            ("Counting objects".to_string(), Some(40)),
            ("Working".to_string(), None)
        ]
    );
}

#[test]
fn windows_commands_fail_instead_of_asking_on_a_hidden_console() {
    let env = |windows, set: &'static str| {
        prompt_environment(windows, move |name| name == set)
            .into_iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
    };
    assert!(env(false, "").is_empty());
    assert_eq!(
        env(true, ""),
        [
            "GIT_TERMINAL_PROMPT=0",
            "SSH_ASKPASS=false",
            "SSH_ASKPASS_REQUIRE=force"
        ]
    );
    // The user's askpass program stays.
    assert_eq!(
        env(true, "SSH_ASKPASS"),
        ["GIT_TERMINAL_PROMPT=0", "SSH_ASKPASS_REQUIRE=force"]
    );
}

#[test]
fn a_refused_ssh_sign_in_is_named() {
    for stderr in [
        "git@example.com: Permission denied (publickey).\r\nfatal: Could not read from remote repository.",
        "Host key verification failed.\nfatal: Could not read from remote repository.",
    ] {
        let error =
            crate::cli::GitCommandError::new("git fetch", Some(128), stderr.into(), String::new());
        assert_eq!(
            error.category,
            Some(crate::cli::FailureCategory::SshRefused),
            "{stderr}"
        );
    }
}
