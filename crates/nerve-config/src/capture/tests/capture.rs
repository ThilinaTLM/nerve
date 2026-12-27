use async_trait::async_trait;
use std::path::{Path, PathBuf};

use super::*;
use crate::agent::creation::{ChildPermission, Creation, CreationRequest};
use crate::agent::testing::{Fixture, fixture};
use crate::extensions::ExtensionSettings;
use crate::ports::{
    BuiltinTools, BuiltinToolsInput, ConversationRef, ExtensionCatalog, ExtensionRef, PortResult,
    ToolFacts, ToolSpec, TurnToolSet, TurnTools, TurnToolsInput,
};
use crate::skills::cli::{CliSkillCatalog, CliSkillSource};

struct Fakes;

fn tool(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: name.into(),
        parameters: json!({"properties": {"assignments": {"items": {"properties": {
            "name": {}, "profile": {}}}}}}),
        ..ToolSpec::default()
    }
}

#[async_trait]
impl BuiltinTools for Fakes {
    async fn definitions(&self, _: BuiltinToolsInput<'_>) -> PortResult<Vec<ToolSpec>> {
        Ok(vec![tool("read"), tool("plan_present"), tool("web_search")])
    }
    fn known_tools(&self, _: Option<&Path>) -> Vec<ToolFacts> {
        Vec::new()
    }
}

#[async_trait]
impl TurnTools for Fakes {
    async fn tools(&self, _: TurnToolsInput<'_>) -> PortResult<TurnToolSet> {
        Ok(TurnToolSet {
            definitions: Vec::new(),
            unavailable: vec!["web_search".into()],
        })
    }
}

#[async_trait]
impl ConversationFacts for Fakes {
    async fn conversation(&self, _: &str) -> PortResult<Option<ConversationRef>> {
        Ok(None)
    }
    fn working_directory(&self, _: &str) -> Option<String> {
        Some("/work".into())
    }
    async fn children(&self, _: &str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl ExecutorResources for Fakes {
    async fn resolve(&self, _: ExecutorResourcesInput<'_>) -> PortResult<RuntimeResources> {
        Ok(RuntimeResources::default())
    }
}

#[async_trait]
impl ExtensionCatalog for Fakes {
    fn definitions(&self, _: Option<&Path>) -> Vec<crate::extensions::Definition> {
        Vec::new()
    }
    fn generation(&self) -> u64 {
        0
    }
    async fn entries(
        &self,
        _: Option<&Path>,
    ) -> PortResult<Vec<nerve_contracts::ExtensionCatalogEntry>> {
        Ok(Vec::new())
    }
    async fn grant_consent(&self, _: ExtensionRef<'_>, _: &str) -> PortResult<String> {
        Ok("granted".into())
    }
    async fn reload(&self, _: Option<&str>) -> PortResult<()> {
        Ok(())
    }
}

#[async_trait]
impl ChildPermission for Fakes {
    async fn validate(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

fn captures(f: &Fixture, resources: Counter) -> Captures {
    let files = f.service.files();
    let cli = |source| Arc::new(CliSkillCatalog::system(source));
    let builder = TurnBuilder {
        home: files.paths.home.clone(),
        agents: f.service.clone(),
        extensions: ExtensionSettings::new(files.clone(), Arc::new(Fakes)),
        builtin: Arc::new(Fakes),
        turn: Arc::new(Fakes),
        skills: SkillSources {
            builtin_root: PathBuf::from("/builtin"),
            nerve: Arc::new(Vec::new()),
            agent_browser: cli(CliSkillSource::AgentBrowser),
            browser_valet: cli(CliSkillSource::BrowserValet),
        },
        today: Arc::new(|| "2026-01-01".into()),
    };
    Captures::new(builder, Arc::new(Fakes), Arc::new(Fakes), resources)
}

fn input(f: &Fixture, id: Option<&str>) -> TurnInput {
    TurnInput {
        conversation_id: id.map(str::to_owned),
        project_id: "p".into(),
        project_dir: f.project.clone(),
        core_tools: vec![tool("ask_user"), tool("subagent_prompt")],
        ..TurnInput::default()
    }
}

#[tokio::test]
async fn a_request_capture_advertises_enabled_tools_and_goes_stale() {
    let f = fixture().await;
    std::fs::write(f.project.join("AGENTS.md"), "Project rules.").unwrap();
    let creation = Creation::new(f.service.clone(), None, Arc::new(Fakes));
    let request = CreationRequest {
        project_id: "p".into(),
        overrides: json!({"model": {"provider": "x", "modelId": "m"}}),
        instructions: Some("Be brief.".into()),
        ..CreationRequest::default()
    };
    creation.initialize("c1", &request).await.unwrap();
    let resources = Counter::default();
    let captures = captures(&f, resources.clone());

    let capture = captures.request(input(&f, Some("c1"))).await.unwrap();
    let names: Vec<&str> = capture.resources.tools.iter().map(|t| &*t.name).collect();
    assert!(
        names.contains(&"read") && names.contains(&"ask_user"),
        "{names:?}"
    );
    assert!(!names.contains(&"web_search"));
    assert!(capture.resources.system_prompt.contains("Be brief."));
    assert!(capture.resources.system_prompt.contains("Project rules."));
    assert!(captures.get(&capture.id).is_some());
    assert!(capture.fence.is_current());
    resources.bump();
    assert!(!capture.fence.is_current());
    let approval = captures
        .plan_approval_profile("c1", Some(&capture.id))
        .await;
    assert_eq!(approval.unwrap(), "coding");
    let foreign = captures
        .plan_approval_profile("c2", Some(&capture.id))
        .await;
    assert!(foreign.is_err());
    captures.release(&capture.id);
    assert!(captures.get(&capture.id).is_none());

    let preview = captures
        .preview(input(&f, None), None, &request.overrides, &creation)
        .await
        .unwrap();
    assert_eq!(preview["status"], "available", "{preview}");
    assert!(captures.compaction("c1").await.is_ok());
    assert!(captures.retry("c1").await.unwrap().is_object());
}

fn delegation_tools() -> Vec<ToolSpec> {
    ["ask_user", "subagent_prompt", "subagent_stop"]
        .map(tool)
        .into()
}

fn profile_property(tools: &[ToolSpec]) -> Option<&Value> {
    let prompt = tools.iter().find(|t| t.name == "subagent_prompt").unwrap();
    prompt
        .parameters
        .pointer("/properties/assignments/items/properties/profile")
}

#[test]
fn delegation_tools_follow_the_usable_profiles_and_existing_children() {
    let none = crate::capture::tools::with_agent_profiles(delegation_tools(), &[], false);
    let names: Vec<&str> = none.iter().map(|t| &*t.name).collect();
    assert_eq!(names, ["ask_user"]);

    let usable = ["research".to_owned()];
    let some = crate::capture::tools::with_agent_profiles(delegation_tools(), &usable, false);
    assert_eq!(
        profile_property(&some).unwrap()["enum"],
        json!(["research"])
    );

    let existing = crate::capture::tools::with_agent_profiles(delegation_tools(), &[], true);
    assert_eq!(existing.len(), delegation_tools().len());
    assert_eq!(profile_property(&existing), None);
}
