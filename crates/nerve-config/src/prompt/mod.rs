//! Project instruction files and the system prompt. The bytes are a contract: the prompt is a
//! cached prefix. Port of `nerve-system-prompt.ts` and the context half of `resource-loader.ts`.

use std::path::{Path, PathBuf};

use nerve_storage::paths::normalize;

use crate::error::Result;
use crate::skills::Skill;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    pub path: PathBuf,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfileLine {
    pub name: String,
    pub when_to_use: String,
    pub permission: String,
}

async fn optional_text(path: &Path) -> Result<Option<String>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(nerve_compat::text::decode_utf8(&bytes).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// `AGENTS.md` from the project directory down to the working directory; nothing above and
/// nothing outside the project.
pub async fn project_context_files(cwd: &Path, project: &Path) -> Result<Vec<ContextFile>> {
    let absolute = |path: &Path| normalize(&std::path::absolute(path).unwrap_or(path.into()));
    let (cwd, project) = (absolute(cwd), absolute(project));
    let mut directories = vec![project.clone()];
    if let Ok(nested) = cwd.strip_prefix(&project) {
        let mut directory = project.clone();
        for segment in nested.components() {
            directory.push(segment);
            directories.push(directory.clone());
        }
    }
    let mut files = Vec::new();
    for directory in directories {
        let path = directory.join("AGENTS.md");
        if let Some(content) = optional_text(&path).await? {
            files.push(ContextFile { path, content });
        }
    }
    Ok(files)
}

/// `<project>/.nerve/APPEND_SYSTEM.md`.
pub async fn append_system_prompt(project: &Path) -> Result<Option<String>> {
    optional_text(&project.join(".nerve").join("APPEND_SYSTEM.md")).await
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn bullet_section(tag: &str, items: impl IntoIterator<Item = String>) -> String {
    let lines: Vec<String> = items.into_iter().map(|item| format!("- {item}")).collect();
    if lines.is_empty() {
        return String::new();
    }
    format!("<{tag}>\n{}\n</{tag}>", lines.join("\n"))
}

/// The model-visible skill catalog.
pub fn skills_section(skills: &[Skill]) -> String {
    bullet_section(
        "available_skills",
        skills
            .iter()
            .filter(|skill| !skill.disable_model_invocation)
            .map(|skill| {
                format!(
                    "{}: {} (path: {})",
                    escape_xml(&skill.name),
                    escape_xml(&skill.description),
                    escape_xml(&shown_path(&skill.file_path))
                )
            }),
    )
}

fn default_prompt() -> String {
    let guidelines = [
        "Continue until the task is complete or blocked by a user decision.",
        "Read a skill first when the task matches its description; resolve its relative paths from the skill directory.",
        "While async work runs, do independent work or end your turn with a brief status. Completion notifications resume you; never sleep or poll just to wait.",
        "Make independent lookups (reads, searches, listings) as parallel tool calls in one turn.",
        "Responses render as Markdown with Mermaid; use diagrams for complex relationships or flows, otherwise prose.",
    ];
    format!(
        "You are Nerve's coding agent, working in the user's project. Keep responses concise.\n\n{}",
        bullet_section("guidelines", guidelines.map(str::to_owned))
    )
}

/// The system the tools run on, as `std::env::consts::OS` names it, and its shell.
fn system_line(os: &str) -> &'static str {
    match os {
        "windows" => {
            "Operating system: Windows. The bash tool runs Git Bash; write paths with forward slashes."
        }
        "macos" => {
            "Operating system: macOS. The bash tool runs bash; the system's command-line tools are the BSD versions."
        }
        _ => "Operating system: Linux. The bash tool runs bash.",
    }
}

/// A path as the model should write it: on Windows with `/`, which Git Bash keeps.
fn shown_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

#[derive(Debug, Clone, Default)]
pub struct SystemPrompt<'a> {
    /// The conversation's full override; only the instructions still contribute.
    pub system_prompt: Option<&'a str>,
    /// `None` is the default tool set.
    pub selected_tools: Option<&'a [String]>,
    pub append_system_prompt: Option<&'a str>,
    pub cwd: &'a str,
    /// The local date, `YYYY-MM-DD`.
    pub date: &'a str,
    pub context_files: &'a [ContextFile],
    pub skills: &'a [Skill],
    pub agent_profiles: &'a [AgentProfileLine],
    pub instructions: Option<&'a str>,
}

pub fn build_system_prompt(options: &SystemPrompt<'_>) -> String {
    let instructions = options.instructions.unwrap_or_default();
    if let Some(system_prompt) = options.system_prompt {
        let parts: Vec<&str> = [system_prompt, instructions]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        return parts.join("\n\n");
    }
    let has = |name: &str| {
        options
            .selected_tools
            .is_none_or(|tools| tools.iter().any(|tool| tool == name))
    };
    let trimmed = nerve_compat::text::trim(instructions);
    let instructions = if trimmed.is_empty() {
        String::new()
    } else {
        format!("<instructions>\n{trimmed}\n</instructions>")
    };
    let project: Vec<String> = options
        .context_files
        .iter()
        .map(|file| {
            format!(
                "<project_instructions path=\"{}\">\n{}\n</project_instructions>",
                escape_xml(&shown_path(&file.path)),
                nerve_compat::text::trim_end(&file.content)
            )
        })
        .collect();
    let skills = if has("read") {
        skills_section(options.skills)
    } else {
        String::new()
    };
    // The default tool set has no sub-agent tool.
    let delegates = options
        .selected_tools
        .is_some_and(|tools| tools.iter().any(|tool| tool == "subagent_prompt"));
    let profiles = if delegates {
        bullet_section(
            "available_agent_profiles",
            options.agent_profiles.iter().map(|profile| {
                format!(
                    "{}: {} (permission: {})",
                    profile.name, profile.when_to_use, profile.permission
                )
            }),
        )
    } else {
        String::new()
    };
    let environment = format!(
        "<environment>\n{}\nCurrent date: {}\nCurrent working directory: {}\n</environment>",
        system_line(std::env::consts::OS),
        options.date,
        options.cwd.replace('\\', "/")
    );
    [
        default_prompt(),
        options.append_system_prompt.unwrap_or_default().to_owned(),
        instructions,
        project.join("\n\n"),
        skills,
        profiles,
        environment,
    ]
    .into_iter()
    .filter(|section| !nerve_compat::text::trim(section).is_empty())
    .collect::<Vec<_>>()
    .join("\n\n")
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
