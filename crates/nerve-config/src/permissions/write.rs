//! Writes of the permission overlays: "always allow" and the trust of the overlay Nerve ships.
//! Port of `permission-overlays.ts` and `permission.adapter.ts`.

use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use nerve_contracts::{
    PermissionOverlayDocument, PermissionRule, TrustDecision, TrustedResourceKind,
    TrustedResourceStatus,
};
use nerve_storage::files::{Durability, WriteOptions, atomic_write, with_path_lock};
use serde_json::{Value, json};

use super::source::PermissionSource;
use crate::error::{ConfigError, Result};
use crate::project::{Mutation, types};
use crate::schema;
use crate::trust::{TrustStore, bytes_digest};

/// "Always allow": the rule and where it goes.
#[derive(Debug, Clone)]
pub struct NewRule {
    /// `conversation`, `project` or `user`.
    pub scope: String,
    pub conversation_id: String,
    pub project_dir: PathBuf,
    pub rule_set_id: String,
    pub rule: Value,
}

const INVALID: &str =
    "Cannot save invalid permissions settings. Reset to defaults or fix the file and Reload first.";

fn invalid<E>(_: E) -> ConfigError {
    ConfigError::msg(INVALID)
}

/// Replaces the rule with the same id in the rule set's overlay.
fn add(document: &mut Value, rule_set_id: &str, rule: &Value) -> Result<()> {
    let overlays = document["overlays"]
        .as_array_mut()
        .ok_or(())
        .map_err(invalid)?;
    let at = overlays
        .iter()
        .position(|overlay| overlay["ruleSetId"] == rule_set_id);
    let at = at.unwrap_or_else(|| {
        overlays.push(json!({"ruleSetId": rule_set_id, "rules": []}));
        overlays.len() - 1
    });
    let rules = overlays[at]["rules"]
        .as_array_mut()
        .ok_or(())
        .map_err(invalid)?;
    rules.retain(|item| item["id"] != rule["id"]);
    rules.push(rule.clone());
    Ok(())
}

fn encode(document: &Value) -> Result<Vec<u8>> {
    schema::decode::<PermissionOverlayDocument>(document).map_err(invalid)?;
    let mut text = nerve_compat::json::stringify_pretty(document).map_err(invalid)?;
    text.push('\n');
    Ok(text.into_bytes())
}

async fn write(path: &Path, bytes: Vec<u8>) -> Result<()> {
    let options = WriteOptions {
        mode: Some(0o600),
        durability: Durability::File,
    };
    atomic_write(path, bytes, options).await?;
    Ok(())
}

impl PermissionSource {
    /// Saves the rule and publishes the file before returning.
    pub async fn add_rule(&self, input: NewRule) -> Result<()> {
        let rule = schema::normalize::<PermissionRule>(&input.rule)?;
        let files = self.files();
        let conversation = files
            .paths
            .conversation_config_dir(&input.conversation_id)?;
        let path = match input.scope.as_str() {
            "user" => files.paths.user_config_dir().join("permissions.json"),
            "project" => input.project_dir.join(".nerve/config/permissions.json"),
            "conversation" => conversation.join("permissions.json"),
            _ => return Err(ConfigError::msg("Unknown permission scope")),
        };
        let rule_set_id = input.rule_set_id.clone();
        // Serializes read-modify-write cycles. The file's own lock belongs to the write.
        let turn = path.with_extension("rules");
        match input.scope.as_str() {
            "project" => {
                let project = self.project_of(&input.conversation_id).await?;
                files
                    .migrations
                    .transact(
                        &project,
                        types::permissions().as_ref(),
                        move |mut document| {
                            Box::pin(async move {
                                add(&mut document, &rule_set_id, &rule)?;
                                Ok(((), Mutation::Write(document)))
                            })
                                as BoxFuture<'static, Result<((), Mutation)>>
                        },
                        true,
                    )
                    .await?;
            }
            "user" => {
                let user = async {
                    files
                        .trust
                        .trusted_write(
                            TrustedResourceKind::Permissions,
                            None,
                            &path,
                            // The rules come from the bytes the trust check saw, so rules
                            // that appear meanwhile are never approved with this edit.
                            async |source| -> Result<Option<Vec<u8>>> {
                                let source = source.ok_or(()).map_err(invalid)?;
                                let mut document =
                                    nerve_compat::json::parse(&String::from_utf8_lossy(&source))
                                        .map_err(invalid)?;
                                schema::decode::<PermissionOverlayDocument>(&document)
                                    .map_err(invalid)?;
                                add(&mut document, &rule_set_id, &rule)?;
                                let output = encode(&document)?;
                                write(&path, output.clone()).await?;
                                Ok(Some(output))
                            },
                        )
                        .await
                };
                with_path_lock(&turn, user).await?;
            }
            _ => {
                let own = async {
                    let mut document = match tokio::fs::read(&path).await {
                        Ok(bytes) => nerve_compat::json::parse(&String::from_utf8_lossy(&bytes))
                            .map_err(invalid)?,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                            json!({"schemaVersion": 2, "overlays": []})
                        }
                        Err(error) => return Err(error.into()),
                    };
                    add(&mut document, &rule_set_id, &rule)?;
                    write(&path, encode(&document)?).await
                };
                with_path_lock(&turn, own).await?;
            }
        }
        self.reload(Some(&[path])).await;
        Ok(())
    }
}

/// The overlay Nerve creates on first start holds no rules and was never reviewed, so it is
/// recorded as trusted; any other bytes, or any existing decision, are left alone.
pub async fn trust_shipped_user_overlay(
    trust: &TrustStore,
    path: &Path,
    shipped: &[u8],
) -> Result<()> {
    let key = path.to_string_lossy().into_owned();
    if trust
        .find(TrustedResourceKind::Permissions, None, &key)?
        .is_some()
    {
        return Ok(());
    }
    match tokio::fs::read(path).await {
        Ok(bytes) if bytes == shipped => {}
        _ => return Ok(()),
    }
    let decision = TrustDecision {
        kind: TrustedResourceKind::Permissions,
        project_id: None,
        resource_key: key,
        name: None,
        content_digest: bytes_digest(shipped),
        status: TrustedResourceStatus::Trusted,
        grants: None,
    };
    trust.decide(decision, None).await?;
    Ok(())
}
