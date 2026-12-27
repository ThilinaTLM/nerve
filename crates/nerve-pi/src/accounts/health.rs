//! Whether each account's credentials currently work, for kinds that can be tested. A result
//! is bound to the account's name and fields; a new secret calls `forget`. Port of
//! `domains/auth/integration-health.service.ts`.

use super::service::{AccountError, AccountRecord, AccountsService, rejected};
use super::vault::{AccountState, Clock};
use crate::ports::PortFuture;
use nerve_compat::{date, json as compat_json, utf16};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct TestResult {
    /// `IntegrationHealthStatus` of the contracts.
    pub status: String,
    pub message: Option<String>,
}

/// The extension host's `test` hook and the client notice of a new result.
pub trait AccountTests: Send + Sync {
    /// Fails only when it cannot run the check.
    fn test<'a>(
        &'a self,
        account: &'a AccountRecord,
    ) -> PortFuture<'a, Result<TestResult, AccountError>>;
    fn publish<'a>(&'a self, kind: &'a str, account_id: &'a str) -> PortFuture<'a, ()>;
}

struct Stored {
    result: Value,
    /// The account name and fields that produced the result.
    fingerprint: String,
}

fn fingerprint(account: &AccountRecord) -> String {
    compat_json::stringify(&(&account.name, &account.fields)).unwrap_or_default()
}

pub struct IntegrationHealth {
    accounts: Arc<AccountsService>,
    tests: Arc<dyn AccountTests>,
    clock: Clock,
    health: Mutex<HashMap<(String, String), Stored>>,
}

impl IntegrationHealth {
    pub fn new(
        accounts: Arc<AccountsService>,
        tests: Arc<dyn AccountTests>,
        clock: Clock,
    ) -> IntegrationHealth {
        IntegrationHealth {
            accounts,
            tests,
            clock,
            health: Mutex::default(),
        }
    }

    fn testable(kind: &Value) -> bool {
        !kind["test"].is_null() && kind["test"] != false
    }

    /// The results (`AccountHealth`) that still describe their accounts.
    pub async fn list(&self) -> Result<Vec<Value>, AccountError> {
        let reader = self.accounts.all();
        let mut health = Vec::new();
        for kind in self.accounts.kinds() {
            if !Self::testable(&kind) {
                continue;
            }
            let kind = kind["kind"].as_str().unwrap_or_default();
            for account in reader.list(kind).await? {
                let key = (account.kind.clone(), account.id.clone());
                if !self.health.lock().unwrap().contains_key(&key) {
                    continue;
                }
                let ready = reader.state(kind, &account.id).await? == AccountState::Ready;
                let current = fingerprint(&account);
                if let Some(stored) = self.health.lock().unwrap().get(&key)
                    && ready
                    && stored.fingerprint == current
                {
                    health.push(stored.result.clone());
                }
            }
        }
        Ok(health)
    }

    pub async fn check(&self, kind: &str, id: &str) -> Result<Value, AccountError> {
        let testable = self
            .accounts
            .kinds()
            .iter()
            .any(|candidate| candidate["kind"] == kind && Self::testable(candidate));
        if !testable {
            let message = format!("Accounts of kind '{kind}' cannot be tested.");
            return Err(rejected(400, "ACCOUNT_NOT_TESTABLE", message));
        }
        let reader = self.accounts.all();
        let account = reader.get(kind, id, false).await?.ok_or_else(|| {
            let message = format!("Account '{id}' does not exist.");
            rejected(404, "ACCOUNT_NOT_FOUND", message)
        })?;
        let state = reader.state(kind, id).await?;
        if state != AccountState::Ready {
            let message = match state {
                AccountState::NeedsSignIn => {
                    "Sign in or add the secrets before testing this account."
                }
                AccountState::Unavailable => "The extension of this account is off or gone.",
                _ => "Fix the credential of this account before testing it.",
            };
            return Err(rejected(400, "ACCOUNT_NOT_READY", message));
        }
        reader.touch(kind, id).await?;
        let outcome = self.tests.test(&account).await?;
        let checked_at = date::to_iso_string((self.clock)()).unwrap_or_default();
        let mut result = json!({
            "kind": kind,
            "accountId": id,
            "status": outcome.status,
            "checkedAt": checked_at,
        });
        if let Some(message) = outcome.message.filter(|message| !message.is_empty()) {
            result["message"] = utf16::truncate(&message, 2000).into();
        }
        let stored = Stored {
            result: result.clone(),
            fingerprint: fingerprint(&account),
        };
        let key = (kind.to_owned(), id.to_owned());
        self.health.lock().unwrap().insert(key, stored);
        self.tests.publish(kind, id).await;
        Ok(result)
    }

    /// Drops the result of an account whose secret changed.
    pub fn forget(&self, kind: &str, id: &str) {
        let key = (kind.to_owned(), id.to_owned());
        self.health.lock().unwrap().remove(&key);
    }
}
