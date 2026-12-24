//! Platform uses: other extensions use a platform's accounts, and their scopes are asked
//! for at sign-in. Port of `domains/accounts/platform-uses.ts` and `withScopeUnion` of
//! `contracts/src/domains/extensions/platforms.ts`. Uses are the manifest's JSON.

use super::vault::Clock;
use crate::ports::PortFuture;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const TTL: i64 = 1000;

/// What the uses are derived from; `nerve-server` holds the adapter.
pub trait PlatformUseInputs: Send + Sync {
    /// Every extension's uses, each with its `extensionId`.
    fn uses(&self) -> Vec<Value>;
    /// The extensions enabled at user scope (`None`) or in a project.
    fn enabled<'a>(
        &'a self,
        project_id: Option<&'a str>,
    ) -> PortFuture<'a, Result<HashSet<String>, String>>;
    /// The projects that hold accounts.
    fn levels(&self) -> PortFuture<'_, Result<Vec<String>, String>>;
}

#[derive(Default)]
struct Loaded {
    by_level: HashMap<Option<String>, Vec<Value>>,
    at: Option<i64>,
}

/// The uses that count for an account level: an extension counts for user-level accounts
/// when it is enabled at user scope, and for a project's accounts when it is enabled there.
/// Derived on read; nothing is stored.
pub struct PlatformUses {
    inputs: Arc<dyn PlatformUseInputs>,
    clock: Clock,
    loaded: Mutex<Loaded>,
    /// One load at a time; callers that waited for it find it fresh.
    loading: tokio::sync::Mutex<()>,
}

impl PlatformUses {
    pub fn new(inputs: Arc<dyn PlatformUseInputs>, clock: Clock) -> PlatformUses {
        PlatformUses {
            inputs,
            clock,
            loaded: Mutex::default(),
            loading: tokio::sync::Mutex::default(),
        }
    }

    fn fresh(&self) -> bool {
        let at = self.loaded.lock().unwrap().at;
        at.is_some_and(|at| (self.clock)() - at < TTL)
    }

    /// Re-reads which extensions are enabled; cheap when called again within a second.
    pub async fn refresh(&self) -> Result<(), String> {
        if self.fresh() {
            return Ok(());
        }
        let _loading = self.loading.lock().await;
        if self.fresh() {
            return Ok(());
        }
        let entries = self.inputs.uses();
        let mut levels = vec![None];
        levels.extend(self.inputs.levels().await?.into_iter().map(Some));
        let mut by_level = HashMap::new();
        for level in levels {
            let enabled = self.inputs.enabled(level.as_deref()).await?;
            let uses = entries.iter().filter(|entry| {
                let id = entry["extensionId"].as_str();
                id.is_some_and(|id| enabled.contains(id))
            });
            by_level.insert(level, uses.cloned().collect());
        }
        *self.loaded.lock().unwrap() = Loaded {
            by_level,
            at: Some((self.clock)()),
        };
        Ok(())
    }

    /// As of the last refresh.
    pub fn uses_for(&self, project_id: Option<&str>) -> Vec<Value> {
        let loaded = self.loaded.lock().unwrap();
        let level = project_id.map(str::to_owned);
        loaded.by_level.get(&level).cloned().unwrap_or_default()
    }
}

/// The definition as sign-in sees it: an `oauth2` provider asks for the union of its scopes
/// and those of the uses of its platform. Other kinds are returned as they are.
pub fn with_scope_union(kind: &Arc<Value>, uses: &[Value]) -> Arc<Value> {
    let platform = &kind["platform"];
    if !kind["provider"].is_object() || platform.is_null() {
        return kind.clone();
    }
    let strings = |value: &Value| -> Vec<String> {
        let list = value.as_array().into_iter().flatten();
        list.filter_map(|scope| scope.as_str().map(str::to_owned))
            .collect()
    };
    let declared = strings(&kind["provider"]["scopes"]);
    let used = uses
        .iter()
        .filter(|entry| entry["platform"] == *platform)
        .flat_map(|entry| strings(&entry["scopes"]));
    let mut seen = HashSet::new();
    let scopes: Vec<String> = declared
        .iter()
        .cloned()
        .chain(used)
        .filter(|scope| seen.insert(scope.clone()))
        .collect();
    if scopes.len() == declared.len() {
        return kind.clone();
    }
    let mut widened = Value::clone(kind);
    widened["provider"]["scopes"] = json!(scopes);
    Arc::new(widened)
}
