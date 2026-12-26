use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nerve_git::cli::{GitCommandError, GitError, GitWorkflowError};
use nerve_git::lanes::GitCtx;

use super::*;
use crate::git::tests_support::Recorder;

#[derive(Default)]
struct Calls(Mutex<Vec<String>>);

impl Calls {
    fn push(&self, call: String) {
        self.0.lock().expect("calls").push(call);
    }
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().expect("calls"))
    }
}

#[async_trait]
impl ReadInvalidation for Calls {
    fn project(&self, project_id: &str) {
        self.push(format!("project:{project_id}"));
    }
    async fn repository(&self, project_id: &str, repo: &str) {
        self.push(format!("repo:{project_id}:{repo}"));
    }
}

struct Response(Option<String>);

impl Mutated for Response {
    fn current_branch(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

fn reporting() -> (MutationReporting, Arc<Calls>, Recorder) {
    let calls = Arc::new(Calls::default());
    let log = Recorder::default();
    let signals = calls.clone();
    let reporting = MutationReporting::new(
        calls.clone(),
        Arc::new(log.clone()),
        Arc::new(move |signal| {
            signals.push(format!(
                "{}:{}:{:?}",
                signal.mutation.name(),
                signal.repo,
                signal.branch
            ));
        }),
    );
    (reporting, calls, log)
}

fn local_changes() -> Error {
    let command = GitCommandError::new(
        "git switch secret-token",
        Some(1),
        "error: Your local changes to the following files would be overwritten by checkout:\n\t/private/secret-path\nhttps://user:password@remote.invalid".into(),
        String::new(),
    );
    GitError::Workflow(
        GitWorkflowError::new(409, "GIT_COMMAND_FAILED", "failed").caused_by(command),
    )
    .into()
}

#[tokio::test]
async fn success_invalidates_once_and_signals() {
    let (reporting, calls, log) = reporting();
    let ctx = GitCtx::default();
    for (mutation, repo) in [
        (Mutation::StageFile, "."),
        (Mutation::CreateWorktree, "."),
        (Mutation::RemoveWorktree, ".worktrees/x"),
    ] {
        let response = Ok(Response(Some("main".into())));
        reporting
            .finish(&ctx, mutation, "proj_p", repo, None, response)
            .await
            .expect("success");
    }
    assert_eq!(
        calls.take(),
        [
            "repo:proj_p:.",
            "stageFile:.:Some(\"main\")",
            "project:proj_p",
            "createWorktree:.:Some(\"main\")",
            "project:proj_p",
            "removeWorktree:.worktrees/x:Some(\"main\")",
        ]
    );
    assert!(log.all().is_empty());
}

#[tokio::test]
async fn a_failure_is_reported_safely_and_names_its_activity() {
    let (reporting, calls, log) = reporting();
    let failed = reporting
        .finish::<Response>(
            &GitCtx::default(),
            Mutation::SwitchBranch,
            "proj_p",
            "repo",
            None,
            Err(local_changes()),
        )
        .await
        .err()
        .expect("failure");
    assert!(calls.take().is_empty());
    let entry = &log.all()[0];
    assert_eq!(entry.kind, "git.switchBranch");
    assert_eq!(entry.title, "Switch branch failed");
    let failure = entry.failure.clone().expect("failure");
    assert_eq!(failure.category, "local-changes");
    assert!(!failure.message.contains("secret"));
    let id = entry.id.clone();
    let error = ServiceError::from(failed);
    assert_eq!(error.status, 409);
    assert_eq!(error.details.expect("details")["activityId"], id.as_str());
}

#[tokio::test]
async fn tracked_operations_and_broken_reporting_keep_the_error_alone() {
    let (reporting, _, log) = reporting();
    let mut tracked = GitCtx::default();
    tracked.activity_id = Some("git_1".into());
    for (ctx, unavailable) in [(tracked, false), (GitCtx::default(), true)] {
        *log.unavailable.lock().expect("flag") = unavailable;
        let failed = reporting
            .finish::<Response>(
                &ctx,
                Mutation::Push,
                "proj_p",
                ".",
                None,
                Err(local_changes()),
            )
            .await
            .err()
            .expect("failure");
        assert_eq!(failed.activity_id, None);
        assert!(ServiceError::from(failed).details.is_none());
    }
    assert!(log.all().is_empty());
}
