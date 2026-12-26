//! Replacing a configuration document that cannot be used: the client sends a whole
//! replacement, previews it, then applies exactly what was previewed. The old bytes are kept
//! in the quarantine and repair never carries approval. Port of `scoped-repair.ts`; its
//! legacy-file branch could not be reached and is not ported.

use nerve_compat::json::WholeNumber as _;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nerve_contracts::{
    AgentPreferences, AppliedProfile, ChildConversationAgent, ConversationDefaults,
    LeadConversationAgent, ProfileDefinition,
};
use nerve_storage::files::{
    DirectorySync, Durability, WriteOptions, atomic_write, synchronize_directory, with_path_lock,
};
use serde_json::{Value, json};

use super::documents::{DocumentTarget, Target, without_transition};
use super::profiles::Lookup;
use super::service::AgentService;
use crate::error::{ConfigError, Result};
use crate::project::{Classification, Project, ProjectType, Repair, types};
use crate::schema;
use crate::store::{MISSING, digest_bytes};

/// What the user previewed and now applies.
#[derive(Debug, Clone)]
pub struct RepairApply {
    pub target: DocumentTarget,
    pub source_digest: String,
    pub candidate_digest: String,
    pub candidate_version: u64,
    pub candidate: Value,
    /// Name and digest of an explicitly chosen profile.
    pub target_profile: Option<(String, String)>,
}

async fn original(path: &Path) -> Result<Option<Vec<u8>>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

async fn file_digest(path: &Path) -> Result<String> {
    Ok(original(path)
        .await?
        .map_or_else(|| MISSING.to_owned(), |bytes| digest_bytes(&bytes)))
}

fn encode(value: &Value) -> Result<Vec<u8>> {
    let mut text = nerve_compat::json::stringify_pretty(value)
        .map_err(|error| ConfigError::msg(error.to_string()))?;
    text.push('\n');
    Ok(text.into_bytes())
}

fn changed_paths(
    before: Option<&Value>,
    after: Option<&Value>,
    prefix: &str,
    out: &mut Vec<String>,
) {
    if before == after {
        return;
    }
    let (Some(Value::Object(before)), Some(Value::Object(after))) = (before, after) else {
        out.push(prefix.to_owned());
        return;
    };
    let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for key in keys {
        let path = format!("{prefix}/{}", schema::escape_pointer(key));
        changed_paths(before.get(key), after.get(key), &path, out);
    }
}

fn target_profile_json(profile: &(String, String)) -> Value {
    json!({"name": profile.0, "digest": profile.1})
}

fn saved_result(digest: &str, record: &Value, receipt: &Path, durable: bool) -> Value {
    json!({
        "status": "saved",
        "digest": digest,
        "backupPath": record["backupPath"],
        "receiptPath": receipt.to_string_lossy(),
        "durability": if durable { "synchronized" } else { "unsupported" },
    })
}

impl AgentService {
    /// The file of a scoped document.
    pub fn repair_path(&self, target: &DocumentTarget) -> Result<PathBuf> {
        match target {
            DocumentTarget::Agent(scope) => self.agent_path(scope),
            DocumentTarget::ConversationDefaults(scope) => self.creation_path(scope),
            DocumentTarget::Profile(scope, name) => {
                let directory = match scope {
                    Target::Project(id) => Some(self.files().project(id)?.directory),
                    _ => None,
                };
                let folder = self.files().paths.profile_dir(directory.as_deref());
                Ok(folder.join(format!("{name}.json")))
            }
        }
    }

    fn repair_project(
        &self,
        target: &DocumentTarget,
    ) -> Result<Option<(Project, std::sync::Arc<dyn ProjectType>)>> {
        let Target::Project(id) = target.scope() else {
            return Ok(None);
        };
        let kind = match target {
            DocumentTarget::Agent(_) => types::agent_settings(),
            DocumentTarget::ConversationDefaults(_) => types::conversation_defaults(),
            DocumentTarget::Profile(_, name) => {
                types::profile(name).map_err(|error| ConfigError::msg(error.0))?
            }
        };
        Ok(Some((self.files().project(id)?, kind)))
    }

    /// The document that would be written, from the replacement a client sent.
    async fn repair_candidate(
        &self,
        target: &DocumentTarget,
        old: Option<&Value>,
        replacement: &Value,
        target_profile: Option<&(String, String)>,
    ) -> Result<Value> {
        let project = matches!(target.scope(), Target::Project(_));
        let invalid = |error: crate::project::Unusable| ConfigError::msg(error.0);
        let expected = || ConfigError::msg("Expected replacement document");
        let mut candidate = replacement.clone();
        let fields = candidate.as_object_mut().ok_or_else(expected)?;
        if let DocumentTarget::Profile(_, name) = target {
            let candidate = if project {
                fields.entry("version").or_insert(3.into());
                let kind = types::profile(name).map_err(invalid)?;
                kind.validate(&candidate).map_err(invalid)?
            } else {
                schema::normalize::<ProfileDefinition>(&candidate)?
            };
            if candidate["name"] != name.as_str() {
                return Err(ConfigError::msg("Profile name differs from filename"));
            }
            return Ok(candidate);
        }
        let revision = old.and_then(|old| old["revision"].whole_u64()).unwrap_or(0);
        fields.insert("revision".into(), (revision + 1).into());
        if let DocumentTarget::ConversationDefaults(_) = target {
            return Ok(schema::normalize::<ConversationDefaults>(&candidate)?);
        }
        let Target::Conversation {
            project_id, child, ..
        } = target.scope()
        else {
            return Ok(if project {
                fields.insert("version".into(), 2.into());
                types::agent_settings()
                    .validate(&candidate)
                    .map_err(invalid)?
            } else {
                schema::normalize::<AgentPreferences>(&candidate)?
            });
        };
        if let Some(chosen) = target_profile {
            let lookup = self
                .profiles()
                .get(&chosen.0, Some(project_id), *child)
                .await?;
            let Lookup::Available {
                source,
                digest,
                definition,
            } = lookup
            else {
                return Err(ConfigError::Conflict);
            };
            if digest != chosen.1 {
                return Err(ConfigError::Conflict);
            }
            let part = |key: &str| definition.get(key).cloned().unwrap_or(json!({}));
            let mut applied = json!({
                "name": definition["name"],
                "source": source,
                "sourceDigest": digest,
                "instructions": definition["instructions"],
                "recommendations": part("recommendations"),
                "requirements": part("requirements"),
            });
            if let Some(extensions) = definition.get("extensions") {
                applied["extensions"] = extensions.clone();
            }
            fields.insert("appliedProfile".into(), applied);
        } else {
            let snapshot = old.and_then(|old| old.get("appliedProfile"));
            let preserved = snapshot.is_some_and(|snapshot| {
                (snapshot.is_null() || schema::normalize::<AppliedProfile>(snapshot).is_ok())
                    && fields.get("appliedProfile") == Some(snapshot)
            });
            if !preserved {
                return Err(ConfigError::msg(
                    "Repair requires a valid explicit target profile or preservation of the original snapshot",
                ));
            }
        }
        let candidate = if *child {
            schema::normalize::<ChildConversationAgent>(&candidate)?
        } else {
            schema::normalize::<LeadConversationAgent>(&candidate)?
        };
        Ok(without_transition(&candidate))
    }

    /// `RepairPreview`. Changes nothing.
    pub async fn repair_preview(
        &self,
        target: &DocumentTarget,
        replacement: &Value,
        target_profile: Option<&(String, String)>,
    ) -> Result<Value> {
        if let Some((project, kind)) = self.repair_project(target)? {
            let loaded = self.files().migrations.load(&project, kind.as_ref()).await;
            if loaded.classification == Classification::Incompatible {
                return Err(ConfigError::msg(
                    "Incompatible project configuration is read-only",
                ));
            }
        }
        let path = self.repair_path(target)?;
        let bytes = original(&path).await?;
        let old = bytes
            .as_ref()
            .and_then(|bytes| nerve_compat::json::parse(&String::from_utf8_lossy(bytes)).ok());
        let candidate = self
            .repair_candidate(target, old.as_ref(), replacement, target_profile)
            .await?;
        let candidate_digest = digest_bytes(&encode(&candidate)?);
        let mut changed = Vec::new();
        changed_paths(old.as_ref(), Some(&candidate), "", &mut changed);
        let mut preview = json!({
            "target": target.to_json(),
            "sourceDigest": bytes.map_or_else(|| MISSING.to_owned(), |b| digest_bytes(&b)),
            "candidateDigest": candidate_digest,
            "candidateVersion": 1,
            "candidate": candidate,
            "changedPaths": changed,
        });
        if let DocumentTarget::Agent(scope) = target {
            let path = path.to_string_lossy();
            let resolution = self
                .repair_resolution(scope, &path, &candidate_digest, &candidate)
                .await?;
            preview["resolution"] = resolution.to_json();
        }
        if let Some(chosen) = target_profile {
            preview["targetProfile"] = target_profile_json(chosen);
        }
        Ok(preview)
    }

    async fn reload_repaired(&self, target: &DocumentTarget) -> Result<()> {
        match target {
            DocumentTarget::Agent(scope) => {
                self.reload(scope, false, None).await?;
            }
            DocumentTarget::Profile(scope, name) => {
                self.profiles().reload(scope, name).await?;
            }
            DocumentTarget::ConversationDefaults(scope) => {
                self.reload_creation(scope, false).await?;
            }
        }
        Ok(())
    }

    /// Writes exactly what was previewed; safe to repeat.
    pub async fn repair_apply(&self, input: &RepairApply) -> Result<Value> {
        let file = self.repair_path(&input.target)?;
        let turn = file.with_extension("repair");
        with_path_lock(&turn, self.repair_locked(input, &file)).await
    }

    async fn repair_locked(&self, input: &RepairApply, file: &Path) -> Result<Value> {
        let directory = self.files().paths.home.join("quarantine").join("settings");
        let id = digest_bytes(
            nerve_compat::json::stringify_value(&json!([
                file.to_string_lossy(),
                input.source_digest,
                input.candidate_digest,
            ]))
            .as_bytes(),
        );
        let target = input.target.to_json();
        let document = target["document"].as_str().unwrap_or_default();
        let name = format!("{}-{document}-{id}.original", input.target.scope().name());
        let backup = (input.source_digest != MISSING).then(|| directory.join(name));
        let receipt = directory.join(format!("{id}.receipt.json"));
        let record = json!({
            "schemaVersion": 1,
            "target": target,
            "path": file.to_string_lossy(),
            "sourceDigest": input.source_digest,
            "candidateDigest": input.candidate_digest,
            "candidateVersion": input.candidate_version,
            "backupPath": backup.as_ref().map(|path| path.to_string_lossy()),
        });
        let mut durable = true;
        let options = WriteOptions {
            mode: Some(0o600),
            durability: Durability::Directory,
        };
        // A durable receipt and matching bytes prove an earlier replacement: only publish.
        if file_digest(file).await? == input.candidate_digest {
            let proof = original(&receipt).await?.ok_or(ConfigError::Conflict)?;
            let proof: Value = serde_json::from_slice(&proof).map_err(|_| ConfigError::Conflict)?;
            if proof != record {
                return Err(ConfigError::Conflict);
            }
            let written: Vec<PathBuf> = [Some(&receipt), backup.as_ref()]
                .into_iter()
                .flatten()
                .cloned()
                .chain([file.to_path_buf()])
                .collect();
            durable = tokio::task::spawn_blocking(move || {
                let mut durable = true;
                for path in written {
                    durable &= synchronize_directory(&path)? != DirectorySync::Unsupported;
                }
                Ok::<_, std::io::Error>(durable)
            })
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))??;
            self.reload_repaired(&input.target).await?;
            if file_digest(file).await? != input.candidate_digest {
                return Err(ConfigError::Conflict);
            }
            return Ok(saved_result(
                &input.candidate_digest,
                &record,
                &receipt,
                durable,
            ));
        }
        let preview = self
            .repair_preview(
                &input.target,
                &input.candidate,
                input.target_profile.as_ref(),
            )
            .await?;
        if preview["sourceDigest"] != input.source_digest.as_str()
            || preview["candidateDigest"] != input.candidate_digest.as_str()
            || preview["candidateVersion"] != input.candidate_version
        {
            return Err(ConfigError::Conflict);
        }
        let unchanged = async || -> Result<()> {
            if file_digest(file).await? == input.source_digest {
                Ok(())
            } else {
                Err(ConfigError::Conflict)
            }
        };
        unchanged().await?;
        let mut builder = tokio::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(&directory).await?;
        if let Some(backup) = &backup {
            let bytes = original(file).await?.ok_or(ConfigError::Conflict)?;
            if digest_bytes(&bytes) != input.source_digest {
                return Err(ConfigError::Conflict);
            }
            let sync = atomic_write(backup, bytes, options).await?;
            durable &= sync != Some(DirectorySync::Unsupported);
        }
        let sync = atomic_write(&receipt, encode(&record)?, options).await?;
        durable &= sync != Some(DirectorySync::Unsupported);
        unchanged().await?;
        let candidate = preview["candidate"].clone();
        match self.repair_project(&input.target)? {
            Some((project, kind)) => {
                let repair = Repair {
                    value: candidate,
                    source_digest: input.source_digest.clone(),
                };
                self.files()
                    .migrations
                    .reset(&project, kind.as_ref(), true, Some(repair))
                    .await?;
            }
            None => {
                let sync = atomic_write(file, encode(&candidate)?, options).await?;
                durable &= sync != Some(DirectorySync::Unsupported);
            }
        }
        self.reload_repaired(&input.target).await?;
        if file_digest(file).await? != input.candidate_digest {
            return Err(ConfigError::Conflict);
        }
        Ok(saved_result(
            &input.candidate_digest,
            &record,
            &receipt,
            durable,
        ))
    }
}

#[cfg(test)]
#[path = "tests/repair.rs"]
mod tests;
