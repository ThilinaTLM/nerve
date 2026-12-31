//! Fakes for the tests of this module and of those built on the service.

use nerve_compat::path::RealPath as _;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_contracts::{ModelSelection, ThinkingLevel};
use nerve_storage::db::Db;
use serde_json::{Value, json};

use super::documents::Files;
use super::resources::{ResourceSource, ResourceValues};
use super::service::AgentService;
use crate::error::Result;
use crate::fence::Fence;
use crate::paths::ConfigPaths;
use crate::ports::{
    ConversationFacts, ConversationRef, ModelChoice, PortResult, ProjectLookup, ProjectRef,
};
use crate::project::ProjectMigration;
use crate::trust::TrustStore;

pub(crate) struct Fake {
    project: PathBuf,
}

impl ProjectLookup for Fake {
    fn project(&self, id: &str) -> Option<ProjectRef> {
        (id == "p").then(|| ProjectRef {
            id: id.to_owned(),
            directory: self.project.to_string_lossy().into_owned(),
        })
    }
    fn projects(&self) -> Vec<ProjectRef> {
        self.project("p").into_iter().collect()
    }
    fn generation(&self) -> u64 {
        0
    }
}

#[async_trait]
impl ConversationFacts for Fake {
    async fn conversation(&self, id: &str) -> PortResult<Option<ConversationRef>> {
        Ok(Some(ConversationRef {
            project_id: "p".to_owned(),
            parent_id: id.starts_with("child").then(|| "c1".to_owned()),
        }))
    }
    fn working_directory(&self, _: &str) -> Option<String> {
        Some(self.project.to_string_lossy().into_owned())
    }
    async fn children(&self, _: &str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl ResourceSource for Fake {
    async fn ready(&self) {}

    async fn prepare(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn capture(&self, _: Option<&str>) -> (ResourceValues, Fence) {
        let choice = ModelChoice {
            selection: ModelSelection {
                provider: "x".into(),
                model_id: "m".into(),
            },
            thinking_levels: vec![ThinkingLevel::Off, ThinkingLevel::High],
        };
        let second = ModelChoice {
            selection: ModelSelection {
                provider: "x".into(),
                model_id: "low".into(),
            },
            thinking_levels: vec![ThinkingLevel::Off, ThinkingLevel::Low],
        };
        let values = ResourceValues {
            models: Arc::new(vec![choice, second]),
            ..ResourceValues::default()
        };
        (values, Fence::new())
    }
}

pub(crate) struct Fixture {
    /// Keeps the folder alive.
    pub _dir: tempfile::TempDir,
    pub project: PathBuf,
    pub service: AgentService,
}

pub(crate) fn put(path: &std::path::Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = match value.as_str() {
        Some(raw) => raw.to_owned(),
        None => serde_json::to_string_pretty(value).unwrap(),
    };
    std::fs::write(path, text).unwrap();
}

impl Fixture {
    pub fn agent_path(&self, id: &str) -> PathBuf {
        let paths = &self.service.files().paths;
        paths
            .conversation_config_dir(id)
            .unwrap()
            .join("agent.json")
    }

    /// Writes the user's agent document as one the user has approved, which the reference
    /// fixtures assume of every user file.
    pub async fn trusted_user_agent(&self, value: &Value) {
        let path = self.user_agent();
        put(&path, value);
        let decision = crate::schema::decode(&json!({
            "kind": "capabilities", "projectId": null,
            "resourceKey": path.to_string_lossy(), "name": null, "status": "trusted",
            "contentDigest": crate::trust::bytes_digest(&std::fs::read(&path).unwrap()),
        }))
        .unwrap();
        self.service
            .files()
            .trust
            .decide(decision, None)
            .await
            .unwrap();
    }

    pub fn user_agent(&self) -> PathBuf {
        self.service
            .files()
            .paths
            .user_config_dir()
            .join("agent.json")
    }

    pub fn project_agent(&self) -> PathBuf {
        self.project
            .join(".nerve")
            .join("config")
            .join("agent.json")
    }

    /// A second service over the same files: what a restart sees.
    pub fn restarted(&self) -> AgentService {
        let fake = Arc::new(Fake {
            project: self.project.clone(),
        });
        AgentService::new(self.service.files().clone(), fake.clone(), fake)
    }

    /// The first document of a lead conversation that applies a built-in profile.
    pub async fn document(&self, profile: &str) -> Value {
        let lookup = self.service.lead_profile(profile, "p").await.unwrap();
        let definition = lookup.definition().unwrap().clone();
        let digest = match &lookup {
            super::profiles::Lookup::Available { digest, .. } => digest.clone(),
            super::profiles::Lookup::Unavailable { .. } => String::new(),
        };
        json!({
            "schemaVersion": 1,
            "revision": 1,
            "appliedProfile": {
                "name": profile,
                "source": "builtin",
                "sourceDigest": digest,
                "instructions": definition["instructions"],
                "recommendations": definition.get("recommendations").cloned().unwrap_or(json!({})),
                "requirements": definition.get("requirements").cloned().unwrap_or(json!({})),
            },
            "overrides": {"model": {"provider": "x", "modelId": "m"}},
        })
    }
}

pub(crate) async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().realpath().unwrap();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let db = Db::open(root.join("core.sqlite"), Arc::new(|_| {})).unwrap();
    db.call(|session| {
        session.conn().execute(
            "INSERT INTO project (id, name, directory, created_at, updated_at) VALUES ('p', 'p', '/p', 'x', 'x')",
            [],
        )?;
        Ok::<_, crate::ConfigError>(())
    })
    .await
    .unwrap();
    let trust = TrustStore::load(db).await.unwrap();
    let home = root.join("home");
    let fake = Arc::new(Fake {
        project: project.clone(),
    });
    let files = Files {
        paths: ConfigPaths {
            user_home: root.join("user"),
            ..ConfigPaths::new(&home)
        },
        projects: fake.clone(),
        migrations: ProjectMigration::new(&home, Some(trust.clone())),
        trust: trust.clone(),
    };
    Fixture {
        service: AgentService::new(files, fake.clone(), fake),
        project,
        _dir: dir,
    }
}
