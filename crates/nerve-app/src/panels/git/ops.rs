//! The panel's daemon operations: remote operations (start, stop, retry,
//! bulk), the activity feed they report through, and the confirmations.
//! Failures go to the header notifications.

use nerve_client::ClientError;
use nerve_client::contracts::operations::{
    ActivityList, ActivityRetry, GitOperationBulkStart, GitOperationCancel, GitOperationStart,
};
use nerve_client::contracts::{
    ActivityCancelParams, ActivityListParams, ActivityUpdatedNotice, GitOperationBulkStartParams,
    GitOperationBulkStartParamsKind, GitOperationCancelParams, GitOperationStartParams,
    GitOperationStartParamsVariant0, GitOperationStartParamsVariant0Kind,
    GitOperationStartParamsVariant1, GitOperationStartParamsVariant1Kind,
};

use super::remote::{SyncClick, op_state, sync_click};
use super::repos::{RemoteOp, bulk_targets, sync_state};
use super::*;

/// The daemon's message for an error.
pub(super) fn message(error: &ClientError) -> String {
    match error {
        ClientError::Protocol { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bulk {
    Fetch,
    Pull,
    SwitchBase,
}

impl GitPanel {
    /// Posts an error to the header notifications.
    pub(super) fn fail(&self, title: impl Into<String>, detail: impl Into<String>, cx: &mut App) {
        let (title, detail) = (title.into(), detail.into());
        self.hub.update(cx, |s, cx| {
            s.notify(crate::notifications::Level::Error, title, detail, cx)
        });
    }

    pub(super) fn repo(&self, path: &str, cx: &App) -> Option<GitRepo> {
        self.repos(cx).into_iter().find(|r| r.relative_path == path)
    }

    // ---------- activities ----------

    pub(super) fn load_activities(&mut self, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ActivityList>(&ActivityListParams(Default::default()))
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(list) => this.activities = list.activities,
                    Err(e) => tracing::debug!("activity.list: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_activity(&mut self, notice: ActivityUpdatedNotice, cx: &mut Context<Self>) {
        let id = notice.activity.id.clone();
        let at = self.activities.iter().position(|a| a.id == id);
        if notice.removed == Some(true) {
            self.activities.retain(|a| a.id != id);
        } else if let Some(ix) = at {
            if notice.activity.revision >= self.activities[ix].revision {
                self.activities[ix] = notice.activity;
            }
        } else {
            self.activities.push(notice.activity);
        }
        self.cancelling
            .retain(|id| self.activities.iter().any(|a| &a.id == id));
        cx.notify();
    }

    // ---------- remote operations ----------

    /// Runs `op` in `repo`, or stops it when it is already running.
    pub(super) fn run_op(&mut self, repo: &GitRepo, op: RemoteOp, cx: &mut Context<Self>) {
        let group = self.group_of(repo, cx);
        let state = op_state(repo, op, group.as_ref(), &self.facts(cx), &self.cancelling);
        if state.disabled {
            return;
        }
        match state.activity {
            Some(id) => self.cancel_op(id, cx),
            None => self.start_op(&repo.relative_path, op, cx),
        }
    }

    fn start_op(&mut self, repo: &str, op: RemoteOp, cx: &mut Context<Self>) {
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let repo = repo.to_string();
        let params = match op {
            RemoteOp::SwitchBase => {
                GitOperationStartParams::Variant1(GitOperationStartParamsVariant1 {
                    base_branch: None,
                    kind: GitOperationStartParamsVariant1Kind::SwitchBaseAndPull,
                    project_id,
                    repo,
                })
            }
            other => GitOperationStartParams::Variant0(GitOperationStartParamsVariant0 {
                kind: match other {
                    RemoteOp::Fetch => GitOperationStartParamsVariant0Kind::Fetch,
                    RemoteOp::Pull => GitOperationStartParamsVariant0Kind::Pull,
                    RemoteOp::Push => GitOperationStartParamsVariant0Kind::Push,
                    _ => GitOperationStartParamsVariant0Kind::Sync,
                },
                project_id,
                repo,
            }),
        };
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = client.request::<GitOperationStart>(&params).await {
                let _ = this.update(cx, |this, cx| {
                    this.fail(format!("{} failed", op.name()), message(&e), cx)
                });
            }
        })
        .detach();
    }

    pub(super) fn cancel_op(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.cancelling.insert(id.clone()) {
            return;
        }
        cx.notify();
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<GitOperationCancel>(&GitOperationCancelParams {
                    operation_id: id.clone(),
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let failure = match result {
                    Ok(r) if !r.accepted => Some(
                        r.reason
                            .unwrap_or_else(|| "The operation cannot be stopped.".into()),
                    ),
                    Ok(_) => None,
                    Err(e) => Some(message(&e)),
                };
                if let Some(detail) = failure {
                    this.cancelling.remove(&id);
                    this.fail("Could not stop the operation", detail, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn retry_op(&mut self, activity_id: String, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = client
                .request::<ActivityRetry>(&ActivityCancelParams { activity_id })
                .await;
            let failure = match result {
                Ok(r) if !r.accepted => Some(
                    r.reason
                        .unwrap_or_else(|| "The operation cannot be retried.".into()),
                ),
                Ok(_) => None,
                Err(e) => Some(message(&e)),
            };
            if let Some(detail) = failure {
                let _ = this.update(cx, |this, cx| this.fail("Retry failed", detail, cx));
            }
        })
        .detach();
    }

    /// A click on a sync glyph runs the action it announces.
    pub(super) fn click_sync(&mut self, repo: &GitRepo, cx: &mut Context<Self>) {
        let facts = self.facts(cx);
        match sync_click(repo, &sync_state(repo, &facts), &facts) {
            SyncClick::Stop(id) => self.cancel_op(id, cx),
            SyncClick::Retry(id) => self.retry_op(id, cx),
            SyncClick::Run(op) => self.run_op(repo, op, cx),
            SyncClick::Nothing => {}
        }
    }

    // ---------- all repositories ----------

    pub(super) fn bulk_enabled(&self, bulk: Bulk, cx: &App) -> bool {
        !bulk_targets(&self.repos(cx), bulk == Bulk::SwitchBase).is_empty()
    }

    pub(super) fn start_bulk(&mut self, bulk: Bulk, cx: &mut Context<Self>) {
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let repos: Vec<String> = bulk_targets(&self.repos(cx), bulk == Bulk::SwitchBase)
            .into_iter()
            .map(|r| r.relative_path.clone())
            .collect();
        if repos.is_empty() {
            return;
        }
        let params = GitOperationBulkStartParams {
            kind: match bulk {
                Bulk::Fetch => GitOperationBulkStartParamsKind::Fetch,
                Bulk::Pull => GitOperationBulkStartParamsKind::Pull,
                Bulk::SwitchBase => GitOperationBulkStartParamsKind::SwitchBaseAndPull,
            },
            project_id,
            repos,
        };
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            if let Err(e) = client.request::<GitOperationBulkStart>(&params).await {
                let _ = this.update(cx, |this, cx| {
                    this.fail("Could not start the operation", message(&e), cx)
                });
            }
        })
        .detach();
    }

    /// "Back to base" for every primary checkout, after confirming.
    pub(super) fn confirm_switch_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        let names: Vec<String> = bulk_targets(&repos, true)
            .iter()
            .map(|r| format!("{} ({})", r.name, r.base_branch))
            .collect();
        if names.is_empty() {
            return;
        }
        let panel = cx.weak_entity();
        ConfirmDialog::open(
            Confirm {
                title: "Switch base branches and pull all?".into(),
                description: Some(
                    format!(
                        "Switch each repository's primary checkout to its base branch and pull \
                         with fast-forward only: {}. Local changes are kept; Git stops if files \
                         would be overwritten. Each repository reports its result in the \
                         notifications.",
                        names.join(", ")
                    )
                    .into(),
                ),
                confirm_label: "Switch and pull all".into(),
                destructive: false,
            },
            move |_, cx| {
                let _ = panel.update(cx, |p, cx| p.start_bulk(Bulk::SwitchBase, cx));
            },
            window,
            cx,
        );
    }
}
