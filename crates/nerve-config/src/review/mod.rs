//! The review of one configuration item and the decision about it: one summarizer per kind,
//! one contract (`configuration.review` / `configuration.decide`). A decision is stored for
//! the digest the user saw. Extensions, MCP servers and prompt suggestions register a
//! [`ReviewSource`]. Port of `configuration-review.ts`.

mod agent;
mod lines;
mod permissions;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use async_trait::async_trait;
use indexmap::IndexMap;
use nerve_contracts::{AgentPreferences, ProfileDefinition, TrustState, TrustedResourceKind};
use serde_json::{Value, json};

pub use lines::{Line, clamp, code, code_list, line};

use crate::agent::documents::Target;
use crate::agent::profiles::Lookup;
use crate::agent::service::AgentService;
use crate::error::{ConfigError, Result};
use crate::permissions::files::{FileContent, Identity, Parsed, parse, rule_set_dir};
use crate::ports::PolicyEngine;
use crate::project::types;
use crate::schema;
use crate::skills::discovery::{load_groups, review_skill, skill_roots_in};
use crate::trust::{bytes_digest, state_of, to_trusted_digest};

/// What is reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewTarget {
    pub kind: String,
    /// The project of a project item; `None` is the user's.
    pub project_id: Option<String>,
    pub id: String,
}

impl ReviewTarget {
    fn scope(&self) -> &'static str {
        if self.project_id.is_some() {
            "project"
        } else {
            "user"
        }
    }

    fn to_json(&self) -> Value {
        let mut target = json!({"kind": self.kind, "scope": self.scope(), "id": self.id});
        if let Some(id) = &self.project_id {
            target["projectId"] = id.clone().into();
        }
        target
    }
}

/// A file the review is about.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: PathBuf,
    pub label: String,
    pub bytes: Option<u64>,
    pub script: bool,
    pub modified_ms: Option<i64>,
}

/// What a review is made of before it is shaped for the wire.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub name: String,
    pub lines: Vec<Line>,
    pub sources: Vec<SourceFile>,
    pub digest: String,
    /// Where the decision is stored.
    pub trust_kind: TrustedResourceKind,
    pub resource_key: String,
    /// Set by owners that know better than the stored row.
    pub approved: Option<Vec<String>>,
    pub state: Option<TrustState>,
    pub changed_since_decision: Option<bool>,
}

impl Resolved {
    pub fn new(
        name: impl Into<String>,
        lines: Vec<Line>,
        sources: Vec<SourceFile>,
        digest: String,
        trust_kind: TrustedResourceKind,
        resource_key: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            lines,
            sources,
            digest,
            trust_kind,
            resource_key: resource_key.into(),
            approved: None,
            state: None,
            changed_since_decision: None,
        }
    }
}

/// A kind another area owns.
#[async_trait]
pub trait ReviewSource: Send + Sync {
    fn kind(&self) -> &'static str;
    /// The label of the kind, such as `Extension`.
    fn label(&self) -> &'static str;
    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved>;
    /// Records the decision through the owner's own consent path; `false` leaves it to the
    /// trust store.
    async fn decide(
        &self,
        _target: &ReviewTarget,
        _resolved: &Resolved,
        _trusted: bool,
    ) -> Result<bool> {
        Ok(false)
    }
}

/// Makes a decision take effect: reload the owner's state and tell the clients. The path is
/// the decided file, absent for an owner with its own consent path.
#[async_trait]
pub trait Decided: Send + Sync {
    async fn decided(&self, target: &ReviewTarget, path: Option<&Path>) -> Result<()>;
}

/// With `/` on every system.
fn shown(relative: &Path) -> String {
    relative
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

/// `~`-prefixed under the user's folder, relative to `base` when given.
fn display_path(path: &Path, base: Option<&Path>) -> String {
    if let Some(inside) = base.and_then(|base| path.strip_prefix(base).ok())
        && !inside.as_os_str().is_empty()
    {
        return shown(inside);
    }
    let home = std::env::home_dir();
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(own) if !own.as_os_str().is_empty() => format!("~/{}", shown(&own)),
        _ => path.to_string_lossy().into_owned(),
    }
}

/// The facts of a file for the review.
pub async fn source_file(path: &Path, base: Option<&Path>, script: bool) -> SourceFile {
    let info = tokio::fs::metadata(path).await.ok();
    SourceFile {
        path: path.to_path_buf(),
        label: display_path(path, base),
        bytes: info.as_ref().map(std::fs::Metadata::len),
        script,
        modified_ms: info
            .and_then(|info| info.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|since| i64::try_from(since.as_millis()).ok()),
    }
}

fn label(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "agent-preferences" => "Agent settings",
        "agent-profile" => "Agent profile",
        "rule-set" => "Permission rule set",
        "permission-overlay" => "Permission rules",
        "skill" => "Skill",
        _ => return None,
    })
}

fn unreadable(what: &str, reason: impl std::fmt::Display) -> ConfigError {
    ConfigError::msg(format!(
        "{what} has problems and cannot be reviewed until they are fixed: {reason}"
    ))
}

fn valid_rule_set_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

pub struct ReviewService {
    pub agents: AgentService,
    pub engine: Arc<dyn PolicyEngine>,
    pub decided: Arc<dyn Decided>,
    pub sources: HashMap<&'static str, Arc<dyn ReviewSource>>,
}

impl ReviewService {
    pub fn new(
        agents: AgentService,
        engine: Arc<dyn PolicyEngine>,
        decided: Arc<dyn Decided>,
        sources: Vec<Arc<dyn ReviewSource>>,
    ) -> Self {
        Self {
            agents,
            engine,
            decided,
            sources: sources.into_iter().map(|s| (s.kind(), s)).collect(),
        }
    }

    fn label(&self, kind: &str) -> Option<&'static str> {
        label(kind).or_else(|| self.sources.get(kind).map(|source| source.label()))
    }

    fn missing(&self, target: &ReviewTarget) -> ConfigError {
        let kind = self
            .label(&target.kind)
            .map_or_else(|| target.kind.clone(), str::to_lowercase);
        let place = if target.project_id.is_some() {
            "this project"
        } else {
            "your settings"
        };
        ConfigError::msg(format!(
            "There is no {kind} \"{}\" in {place} to review.",
            target.id
        ))
    }

    fn directory(&self, target: &ReviewTarget) -> Result<Option<PathBuf>> {
        match &target.project_id {
            Some(id) if id.is_empty() => Err(ConfigError::msg(
                "A project item needs the project it belongs to.",
            )),
            Some(id) => Ok(Some(self.agents.files().project(id)?.directory)),
            None => Ok(None),
        }
    }

    async fn read(&self, target: &ReviewTarget, path: &Path) -> Result<Vec<u8>> {
        tokio::fs::read(path)
            .await
            .map_err(|_| self.missing(target))
    }

    /// Built-in and valid user rule sets, by the ids that are asked for.
    async fn rule_sets(&self, ids: HashSet<String>) -> IndexMap<String, Value> {
        let home = &self.agents.files().paths.home;
        let mut found = IndexMap::new();
        let builtin = self.engine.built_in_rule_sets();
        for id in ids {
            if let Some(rules) = builtin.iter().find(|rules| rules.id == id) {
                found.insert(id, serde_json::to_value(rules).unwrap_or_default());
                continue;
            }
            if !valid_rule_set_id(&id) {
                continue;
            }
            let path = rule_set_dir(home).join(format!("{id}.json"));
            let Ok(bytes) = tokio::fs::read(&path).await else {
                continue;
            };
            let identity = Identity {
                scope: "user",
                document: format!("rule-set:{id}"),
                kind: "rule-set",
            };
            if let Ok(Parsed {
                rule_set: Some(rules),
                ..
            }) = parse(&identity, &FileContent::Bytes(bytes))
            {
                found.insert(id, serde_json::to_value(rules).unwrap_or_default());
            }
        }
        found
    }

    /// The rule set a sub-agent profile asks for: required, else recommended.
    async fn profile_rule_set(&self, name: &str, project: Option<&str>) -> Option<String> {
        let lookup = self.agents.profiles().get(name, project, true).await.ok()?;
        let Lookup::Available { definition, .. } = lookup else {
            return None;
        };
        definition["requirements"]["permissionRuleSetId"]
            .as_str()
            .or_else(|| definition["recommendations"]["permissionRuleSetId"].as_str())
            .map(str::to_owned)
    }

    async fn preferences(&self, target: &ReviewTarget) -> Result<Resolved> {
        let scope = match &target.project_id {
            Some(id) => Target::Project(id.clone()),
            None => Target::User,
        };
        let path = self.agents.agent_path(&scope)?;
        let bytes = self.read(target, &path).await?;
        let fail = |reason: String| unreadable("agent.json", reason);
        let value = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|error| fail(error.to_string()))?;
        let preferences = match &target.project_id {
            Some(_) => types::agent_settings()
                .validate(&value)
                .map_err(|error| fail(error.0))?,
            None => schema::normalize::<AgentPreferences>(&value)
                .map_err(|error| fail(error.to_string()))?,
        };
        let project = target.project_id.as_deref();
        let mut sub_agents = HashMap::new();
        let subagents = preferences["overrides"]["subagents"].as_object();
        for name in subagents.into_iter().flat_map(|all| all.keys()) {
            if let Some(id) = self.profile_rule_set(name, project).await {
                sub_agents.insert(name.clone(), id);
            }
        }
        let mut ids: HashSet<String> = sub_agents.values().cloned().collect();
        if let Some(id) = preferences["overrides"]["permissionRuleSetId"].as_str() {
            ids.insert(id.to_owned());
        }
        let rules = self.rule_sets(ids).await;
        let lines = agent::preference_lines(&preferences, &|id| rules.get(id).cloned(), &|name| {
            sub_agents.get(name).cloned()
        });
        Ok(Resolved::new(
            "agent.json",
            lines,
            vec![source_file(&path, None, false).await],
            bytes_digest(&bytes),
            TrustedResourceKind::Capabilities,
            path.to_string_lossy(),
        ))
    }

    async fn profile(&self, target: &ReviewTarget) -> Result<Resolved> {
        if !crate::agent::documents::is_profile_name(&target.id) {
            return Err(self.missing(target));
        }
        let directory = self.directory(target)?;
        let folder = self.agents.files().paths.profile_dir(directory.as_deref());
        let path = folder.join(format!("{}.json", target.id));
        let bytes = self.read(target, &path).await?;
        let fail = |reason: String| unreadable(&format!("The profile {}", target.id), reason);
        let value = nerve_compat::json::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|error| fail(error.to_string()))?;
        let definition = match &target.project_id {
            Some(_) => types::profile(&target.id)
                .and_then(|kind| kind.validate(&value))
                .map_err(|error| fail(error.0))?,
            None => schema::normalize::<ProfileDefinition>(&value)
                .map_err(|error| fail(error.to_string()))?,
        };
        if definition["name"] != target.id.as_str() {
            return Err(fail("Its name differs from its file name".into()));
        }
        let ids = ["requirements", "recommendations"]
            .iter()
            .filter_map(|key| definition[*key]["permissionRuleSetId"].as_str())
            .map(str::to_owned)
            .collect();
        let rules = self.rule_sets(ids).await;
        let lines = agent::profile_lines(&definition, target.project_id.is_some(), &|id| {
            rules.get(id).cloned()
        });
        let name = definition["label"].as_str().unwrap_or(&target.id);
        Ok(Resolved::new(
            name,
            lines,
            vec![source_file(&path, None, false).await],
            bytes_digest(&bytes),
            TrustedResourceKind::AgentProfile,
            path.to_string_lossy(),
        ))
    }

    async fn permission_file(&self, target: &ReviewTarget) -> Result<Resolved> {
        let home = self.agents.files().paths.home.clone();
        let rule_set = target.kind == "rule-set";
        let (path, identity) = if rule_set {
            if target.project_id.is_some() || !valid_rule_set_id(&target.id) {
                return Err(self.missing(target));
            }
            let identity = Identity {
                scope: "user",
                document: format!("rule-set:{}", target.id),
                kind: "rule-set",
            };
            let path = rule_set_dir(&home).join(format!("{}.json", target.id));
            (path, identity)
        } else {
            let path = match self.directory(target)? {
                Some(directory) => directory.join(".nerve/config/permissions.json"),
                None => home.join("config/permissions.json"),
            };
            let identity = Identity {
                scope: target.scope(),
                document: "permissions.json".into(),
                kind: "permission-overlay",
            };
            (path, identity)
        };
        let bytes = self.read(target, &path).await?;
        let digest = bytes_digest(&bytes);
        let parsed = parse(&identity, &FileContent::Bytes(bytes)).map_err(|diagnostics| {
            let messages: Vec<&str> = diagnostics
                .iter()
                .filter_map(|d| d["message"].as_str())
                .collect();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            unreadable(&name, messages.join("; "))
        })?;
        let (name, lines, kind) = if rule_set {
            let rules = parsed.rule_set.ok_or_else(|| self.missing(target))?;
            let value = serde_json::to_value(&rules).unwrap_or_default();
            (
                rules.name,
                permissions::rule_set_lines(&value),
                TrustedResourceKind::PermissionRuleSet,
            )
        } else {
            let value = serde_json::to_value(&parsed.overlay).unwrap_or_default();
            (
                "permissions.json".into(),
                permissions::overlay_lines(&value),
                TrustedResourceKind::Permissions,
            )
        };
        Ok(Resolved::new(
            name,
            lines,
            vec![source_file(&path, None, false).await],
            digest,
            kind,
            path.to_string_lossy(),
        ))
    }

    async fn skill(&self, target: &ReviewTarget) -> Result<Resolved> {
        let files = self.agents.files();
        let directory = self.directory(target)?;
        let roots = skill_roots_in(
            directory.as_deref(),
            &files.paths.home,
            &files.paths.user_home,
        );
        let project = target.project_id.clone();
        let (trust, name) = (files.trust.clone(), target.id.clone());
        let found = tokio::task::spawn_blocking(move || {
            let (in_project, user) = load_groups(&roots);
            let group = if project.is_some() { in_project } else { user };
            let Some(skill) = group.skills.into_iter().find(|skill| skill.name == name) else {
                return Ok(None);
            };
            let approval = review_skill(&trust, project.as_deref(), &skill)?;
            Ok::<_, ConfigError>(Some((skill, approval)))
        })
        .await
        .map_err(|error| ConfigError::msg(error.to_string()))??;
        let (skill, approval) = found.ok_or_else(|| self.missing(target))?;
        let mut sources = Vec::new();
        for file in &approval.files {
            let path = approval.folder.join(&file.path);
            sources.push(source_file(&path, Some(&approval.folder), file.script).await);
        }
        let lines = skill_lines(
            &skill.description,
            target.project_id.is_some(),
            &approval.files,
        );
        Ok(Resolved::new(
            skill.name,
            lines,
            sources,
            approval.content_digest,
            TrustedResourceKind::Skill,
            approval.folder.to_string_lossy(),
        ))
    }

    async fn resolve(&self, target: &ReviewTarget) -> Result<Resolved> {
        match target.kind.as_str() {
            "agent-preferences" => self.preferences(target).await,
            "agent-profile" => self.profile(target).await,
            "rule-set" | "permission-overlay" => self.permission_file(target).await,
            "skill" => self.skill(target).await,
            kind => match self.sources.get(kind) {
                Some(source) => source.resolve(target).await,
                None => Err(ConfigError::msg(format!(
                    "A {kind} is not reviewed here; it is not something that needs your approval."
                ))),
            },
        }
    }

    /// `ConfigurationReview`.
    pub async fn review(&self, target: &ReviewTarget) -> Result<Value> {
        let resolved = self.resolve(target).await?;
        let trust = &self.agents.files().trust;
        // An unreadable row is untrusted, never the other way around.
        let row = trust
            .find(
                resolved.trust_kind,
                target.project_id.as_deref(),
                &resolved.resource_key,
            )
            .ok()
            .flatten();
        let state = resolved
            .state
            .unwrap_or_else(|| state_of(row.as_ref(), &resolved.digest));
        let snapshot = row.as_ref().and_then(|row| {
            let grants = serde_json::to_value(&row.grants).ok()?;
            serde_json::from_value::<Vec<String>>(grants["items"].clone()).ok()
        });
        let approved = resolved.approved.clone().or(snapshot);
        let changed = resolved.changed_since_decision.unwrap_or_else(|| {
            row.as_ref()
                .is_some_and(|row| row.content_digest != resolved.digest)
        });
        let changed_at = resolved
            .sources
            .iter()
            .filter_map(|source| source.modified_ms)
            .max()
            .and_then(nerve_compat::date::to_iso_string);
        let sources: Vec<Value> = resolved
            .sources
            .iter()
            .map(|source| {
                let mut entry = json!({
                    "path": source.path.to_string_lossy(),
                    "label": source.label,
                });
                if let Some(bytes) = source.bytes {
                    entry["bytes"] = bytes.into();
                }
                if source.script {
                    entry["script"] = true.into();
                }
                entry
            })
            .collect();
        let mut review = json!({
            "target": target.to_json(),
            "name": resolved.name,
            "kindLabel": self.label(&target.kind),
            "state": state,
            "changedSinceDecision": changed,
        });
        if let Some(changed_at) = changed_at {
            review["changedAt"] = changed_at.into();
        }
        review["items"] = lines::to_items(&resolved.lines, approved.as_deref()).into();
        review["sources"] = sources.into();
        review["digest"] = resolved.digest.into();
        Ok(review)
    }

    /// Records the decision about exactly the reviewed content.
    pub async fn decide(
        &self,
        target: &ReviewTarget,
        digest: &str,
        trusted: bool,
    ) -> Result<Value> {
        let resolved = self.resolve(target).await?;
        if resolved.digest != digest {
            return Err(ConfigError::msg(format!(
                "{} changed since you reviewed it. Review it again.",
                resolved.name
            )));
        }
        let own = match self.sources.get(target.kind.as_str()) {
            Some(source) => source.decide(target, &resolved, trusted).await?,
            None => false,
        };
        if !own {
            let items: Vec<&str> = resolved.lines.iter().map(|l| l.text.as_str()).collect();
            let decision = serde_json::from_value(json!({
                "kind": resolved.trust_kind,
                "projectId": target.project_id,
                "resourceKey": resolved.resource_key,
                "name": resolved.name,
                "contentDigest": to_trusted_digest(&resolved.digest),
                "status": if trusted { "trusted" } else { "rejected" },
                "grants": {"items": items},
            }))
            .map_err(|error| ConfigError::msg(error.to_string()))?;
            self.agents.files().trust.decide(decision, None).await?;
        }
        let path = (!own).then(|| PathBuf::from(&resolved.resource_key));
        self.decided.decided(target, path.as_deref()).await?;
        self.review(target).await
    }
}

const DESCRIPTION_MAX: usize = 140;

/// The lines of a skill folder: scripts it may run, how it is offered, what else it reads.
/// Port of `summarize-skill.ts`.
fn skill_lines(
    description: &str,
    project: bool,
    files: &[crate::skills::digest::SkillFile],
) -> Vec<Line> {
    let scripts: Vec<_> = files.iter().filter(|file| file.script).collect();
    let others = files
        .iter()
        .filter(|file| !file.script && file.path != "SKILL.md")
        .count();
    let mut found = Vec::new();
    if !scripts.is_empty() {
        let one = scripts.len() == 1;
        let shown: Vec<String> = scripts.iter().take(3).map(|f| code(&f.path)).collect();
        let more = match scripts.len().checked_sub(3) {
            Some(more) if more > 0 => format!(" and {more} more"),
            _ => String::new(),
        };
        let noun = if one { "a script" } else { "scripts" };
        let short = if one {
            "May run a script"
        } else {
            "May run scripts"
        };
        let text = format!("May run {noun}: {}{more}", shown.join(", "));
        found.push(line(text, true, Some(short)));
    }
    let place = if project {
        "this project"
    } else {
        "every project"
    };
    let cut = clamp(description, DESCRIPTION_MAX);
    let text = format!("Offered to agents in {place} as “{cut}”");
    found.push(line(text, false, Some("Offered to agents")));
    if others > 0 {
        let what = if others == 1 {
            "a file that comes".to_owned()
        } else {
            format!("{others} files that come")
        };
        let text = format!("Reads {what} with it");
        found.push(line(text, false, Some("Comes with files")));
    }
    found
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
