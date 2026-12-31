//! The tools and system prompt of one model request. Port of `scoped-turn-resources.ts`.

use std::path::PathBuf;
use std::sync::Arc;

use nerve_contracts::LeadSettingsOverrides;
use serde_json::Value;

use super::tools::{CHILD_BLOCKED_TOOLS, is_tool_enabled, with_agent_profiles};
use crate::agent::profiles::Lookup;
use crate::agent::service::AgentService;
use crate::error::{ConfigError, Result};
use crate::extensions::{Context, ExtensionSettings, UpTo};
use crate::ports::{BuiltinTools, BuiltinToolsInput, ToolSpec, TurnTools, TurnToolsInput};
use crate::prompt::{
    AgentProfileLine, SystemPrompt, append_system_prompt, build_system_prompt,
    project_context_files,
};
use crate::skills::Skill;
use crate::skills::builtin::resolve_skill_placeholders;
use crate::skills::cli::CliSkillCatalog;
use crate::skills::discovery::{Catalogs, SkillSelection, effective_skills, skill_roots_in};

/// The skills that come with Nerve and the browser CLIs.
#[derive(Clone)]
pub struct SkillSources {
    /// The folder of the built-in skills, for their placeholders.
    pub builtin_root: PathBuf,
    pub nerve: Arc<Vec<Skill>>,
    pub agent_browser: Arc<CliSkillCatalog>,
    pub browser_valet: Arc<CliSkillCatalog>,
}

impl SkillSources {
    /// Waits until the browser CLIs' skills are loaded, and loads them if nothing did yet.
    /// Await it before reading them: the server starts without waiting for the CLIs.
    pub async fn ready(&self) {
        tokio::join!(self.agent_browser.start(), self.browser_valet.start());
    }
}

/// What a request is built for.
#[derive(Debug, Clone, Default)]
pub struct TurnInput {
    /// Absent for a draft preview.
    pub conversation_id: Option<String>,
    pub project_id: String,
    pub child: bool,
    pub project_dir: PathBuf,
    pub working_directory: String,
    /// The conversation's system prompt override.
    pub system_prompt: Option<String>,
    /// The conversation's own instructions.
    pub instructions: Option<String>,
    /// The engine's tools.
    pub core_tools: Vec<ToolSpec>,
    pub has_subagents: bool,
}

/// What the resolved configuration contributes.
pub struct TurnSettings<'a> {
    pub settings: &'a Value,
    pub applied_profile: Option<&'a Value>,
    pub missing_references: &'a [String],
}

#[derive(Debug, Clone)]
pub struct TurnResources {
    pub system_prompt: String,
    pub tools: Vec<ToolSpec>,
}

#[derive(Clone)]
pub struct TurnBuilder {
    pub home: PathBuf,
    pub agents: AgentService,
    pub extensions: ExtensionSettings,
    pub builtin: Arc<dyn BuiltinTools>,
    pub turn: Arc<dyn TurnTools>,
    pub skills: SkillSources,
    /// The local date, `YYYY-MM-DD`.
    pub today: Arc<dyn Fn() -> String + Send + Sync>,
}

/// The names a settings skill map turns on (or off).
fn names(settings: &Value, source: &str, enabled: bool) -> Vec<String> {
    settings["skills"][source]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, value)| value.as_bool() == Some(enabled))
        .map(|(name, _)| name.clone())
        .collect()
}

impl TurnBuilder {
    pub async fn build(&self, input: &TurnInput, turn: TurnSettings<'_>) -> Result<TurnResources> {
        let settings = turn.settings;
        let typed: LeadSettingsOverrides = serde_json::from_value(settings.clone())
            .map_err(|error| ConfigError::msg(error.to_string()))?;
        let port = |error: crate::ports::PortError| ConfigError::msg(error.0);
        let context = Context {
            child: input.child,
            project_id: Some(input.project_id.clone()),
            conversation_id: input.conversation_id.clone(),
            applied_profile: turn.applied_profile.cloned(),
        };
        let extensions = self
            .extensions
            .resolve(&context, UpTo::Conversation)
            .await?
            .to_json();
        let offered = self
            .turn
            .tools(TurnToolsInput {
                project_dir: &input.project_dir,
                conversation_id: input.conversation_id.as_deref(),
                project_id: &input.project_id,
                settings: &typed,
                extensions: &extensions,
            })
            .await
            .map_err(port)?;
        let builtin = self
            .builtin
            .definitions(BuiltinToolsInput {
                project_dir: &input.project_dir,
                conversation_id: input.conversation_id.as_deref(),
                settings: &typed,
            })
            .await
            .map_err(port)?;
        let replacement = |name: &str| offered.definitions.iter().find(|t| t.name == name);
        let selected: Vec<ToolSpec> = builtin
            .into_iter()
            .chain(input.core_tools.iter().cloned())
            .filter(|tool| {
                !(input.child && CHILD_BLOCKED_TOOLS.contains(&tool.name.as_str()))
                    && is_tool_enabled(&tool.name, settings, turn.missing_references)
                    && !offered.unavailable.contains(&tool.name)
                    // A tool of another project's extension is not offered.
                    && (tool.extension_id.is_none() || replacement(&tool.name).is_some())
            })
            .map(|tool| replacement(&tool.name).cloned().unwrap_or(tool))
            .collect();

        let mut profiles = Vec::new();
        if !input.child && selected.iter().any(|t| t.name == "subagent_prompt") {
            for (name, selection) in settings["subagents"].as_object().into_iter().flatten() {
                if selection["enabled"] == false {
                    continue;
                }
                let lookup = self.agents.profiles();
                let lookup = lookup.get(name, Some(&input.project_id), true).await?;
                if let Lookup::Available { definition, .. } = lookup {
                    profiles.push(AgentProfileLine {
                        name: name.clone(),
                        when_to_use: definition["whenToUse"].as_str().unwrap_or_default().into(),
                        permission: "Independent child policy".into(),
                    });
                }
            }
        }
        let usable: Vec<String> = profiles.iter().map(|p| p.name.clone()).collect();
        let plans = self.home.join("data").join("plans");
        let placeholders = |text: &str| resolve_skill_placeholders(&self.skills.builtin_root, text);
        let tools: Vec<ToolSpec> = with_agent_profiles(selected, &usable, input.has_subagents)
            .into_iter()
            .map(|mut tool| {
                tool.description = placeholders(&tool.description);
                if tool.name == "plan_present" {
                    tool.description += &format!("\n\nWrite the plan under: {}", plans.display());
                }
                tool
            })
            .collect();

        let skills = self.skills(input, settings).await?;
        let cwd = PathBuf::from(&input.working_directory);
        let context_files = project_context_files(&cwd, &input.project_dir).await?;
        let appended = append_system_prompt(&input.project_dir).await?;
        let applied = turn
            .applied_profile
            .and_then(|p| p["instructions"].as_str());
        let instructions = [applied, input.instructions.as_deref()]
            .into_iter()
            .flatten()
            .filter(|text| !text.is_empty())
            .map(placeholders)
            .collect::<Vec<_>>()
            .join("\n\n");
        let selected_names: Vec<String> = tools.iter().map(|tool| tool.name.clone()).collect();
        let date = (self.today)();
        let system_prompt = build_system_prompt(&SystemPrompt {
            system_prompt: input.system_prompt.as_deref(),
            selected_tools: Some(&selected_names),
            append_system_prompt: appended.as_deref(),
            cwd: &input.working_directory,
            date: &date,
            context_files: &context_files,
            skills: &skills,
            agent_profiles: &profiles,
            instructions: Some(&instructions),
        });
        Ok(TurnResources {
            system_prompt,
            tools,
        })
    }

    /// Approved file skills of the working directory, then the enabled catalogs.
    async fn skills(&self, input: &TurnInput, settings: &Value) -> Result<Vec<Skill>> {
        let selection = SkillSelection {
            disabled: names(settings, "file", false),
            enabled_file: Some(names(settings, "file", true)),
            enabled_nerve: names(settings, "nerve", true),
            enabled_agent_browser: names(settings, "agentBrowser", true),
            enabled_browser_valet: names(settings, "browserValet", true),
        };
        let user_home = &self.agents.files().paths.user_home;
        let roots = skill_roots_in(Some(&input.project_dir), &self.home, user_home);
        let trust = self.agents.files().trust.clone();
        let project = input.project_id.clone();
        let sources = self.skills.clone();
        tokio::task::spawn_blocking(move || {
            let (agent_browser, browser_valet) = (
                sources.agent_browser.skills(),
                sources.browser_valet.skills(),
            );
            let catalogs = Catalogs {
                nerve: &sources.nerve,
                agent_browser: &agent_browser,
                browser_valet: &browser_valet,
            };
            effective_skills(&roots, Some((&trust, &project)), &selection, catalogs)
        })
        .await
        .map_err(|error| ConfigError::msg(error.to_string()))?
    }
}
