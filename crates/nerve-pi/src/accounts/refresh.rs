//! The background job that keeps OAuth accounts signed in. Port of
//! `domains/accounts/credential-refresh-job.ts`; the scheduler is the server's.

use super::service::{AccountError, AccountsService};
use super::vault::AccountState;
use crate::ports::Notices;
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const JOB_ID: &str = "accounts.credential-refresh";
pub const JOB_LABEL: &str = "Account credential refresh";
pub const JOB_DESCRIPTION: &str = "Refreshes account sign-ins that are about to expire, so they keep working in the background. Accounts not used for 30 days are left alone.";
pub const JOB_INTERVAL: Duration = Duration::from_secs(5 * 60);
pub const JOB_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// The Accounts page in Settings, where the user signs in again.
const SETTINGS_PAGE: &str = "accounts";

/// The bell notices of a background job.
pub trait JobNotices: Send + Sync {
    fn report(&self, job: &str, key: &str, title: &str, message: &str, settings_page: &str);
    fn clear(&self, job: &str, key: &str);
}

/// One run: refreshes what is due, reports the accounts that need the user and returns the
/// job's summary. Each of those is a changed account: its effects, then the client notice.
pub async fn run(
    accounts: &AccountsService,
    notices: &dyn JobNotices,
    client: &dyn Notices,
    cancel: CancellationToken,
) -> Result<String, AccountError> {
    let sweep = accounts.vault.refresh_due(cancel).await?;
    for problem in &sweep.problems {
        let effects = &accounts.vault.effects;
        effects.account_changed(&problem.kind, &problem.id).await;
        let data = json!({ "kind": problem.kind, "accountId": problem.id });
        client.publish("accounts.changed", data).await;
        let title = match problem.state {
            AccountState::NeedsSignIn => format!("{} needs sign-in", problem.name),
            _ => format!("{} stopped working", problem.name),
        };
        let message = problem.error.as_deref();
        let message = message.unwrap_or("Open Accounts in Settings to sign in again.");
        notices.report(JOB_ID, &problem.id, &title, message, SETTINGS_PAGE);
    }
    let mut parts = vec![match sweep.checked {
        0 => "Nothing to refresh".to_owned(),
        checked => format!("Refreshed {} of {checked}", sweep.refreshed),
    }];
    if !sweep.problems.is_empty() {
        parts.push(format!("{} need sign-in", sweep.problems.len()));
    }
    if sweep.unreachable > 0 {
        parts.push(format!("{} unreachable, will retry", sweep.unreachable));
    }
    Ok(format!("{}.", parts.join("; ")))
}

/// Clears an account's notice when it is ready again or gone; called when accounts change.
pub async fn reconcile_notice(
    accounts: &AccountsService,
    notices: &dyn JobNotices,
    kind: &str,
    id: &str,
) -> Result<(), AccountError> {
    let view = accounts.view(kind, id).await?;
    if view.is_none_or(|view| view.state == "ready") {
        notices.clear(JOB_ID, id);
    }
    Ok(())
}
