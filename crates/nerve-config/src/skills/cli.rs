//! Skills the browser CLIs bundle, staged as `SKILL.md` files in a temporary folder. A
//! missing CLI is silent; any other failure only warns. Port of `cli-skills.ts`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::AsyncReadExt;

use super::loader::{Skill, load_skills, validate_description, validate_name};

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// The executable is not on PATH.
    Missing,
    Failed(String),
}

/// Runs one CLI and returns its output.
#[async_trait]
pub trait CliRunner: Send + Sync {
    async fn run(&self, args: &[&str]) -> Result<String, CliError>;
}

/// The command on the daemon host's PATH.
pub struct PathRunner(pub &'static str);

fn locate(command: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let extensions: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&paths)
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |extension| dir.join(format!("{command}{extension}")))
        })
        .find(|path| path.is_file())
}

async fn read_bounded(stream: Option<impl tokio::io::AsyncRead + Unpin>) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    if let Some(stream) = stream {
        let _ = stream.take(MAX_OUTPUT + 1).read_to_end(&mut bytes).await;
    }
    let over = bytes.len() as u64 > MAX_OUTPUT;
    (bytes, over)
}

#[async_trait]
impl CliRunner for PathRunner {
    async fn run(&self, args: &[&str]) -> Result<String, CliError> {
        let path = locate(self.0).ok_or(CliError::Missing)?;
        let mut command = tokio::process::Command::new(path);
        // A server without a console would open a window for it.
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| CliError::Failed(error.to_string()))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let run = async {
            let ((out, over), (err, _)) =
                futures::join!(read_bounded(stdout), read_bounded(stderr));
            if over {
                return Err(CliError::Failed("stdout maxBuffer exceeded".to_owned()));
            }
            let status = child
                .wait()
                .await
                .map_err(|error| CliError::Failed(error.to_string()))?;
            if !status.success() {
                let err = String::from_utf8_lossy(&err);
                let err = err.trim();
                return Err(CliError::Failed(if err.is_empty() {
                    format!("{} exited with {status}", self.0)
                } else {
                    err.to_owned()
                }));
            }
            Ok(String::from_utf8_lossy(&out).into_owned())
        };
        tokio::time::timeout(TIMEOUT, run)
            .await
            .unwrap_or_else(|_| Err(CliError::Failed(format!("{} command timed out", self.0))))
    }
}

/// How one CLI lists and prints its skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliSkillSource {
    AgentBrowser,
    BrowserValet,
}

impl CliSkillSource {
    pub fn command(self) -> &'static str {
        match self {
            Self::AgentBrowser => "agent-browser",
            Self::BrowserValet => "bvl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AgentBrowser => "Agent Browser",
            Self::BrowserValet => "Browser Valet",
        }
    }

    fn list_args(self) -> &'static [&'static str] {
        match self {
            Self::AgentBrowser => &["skills", "--json"],
            Self::BrowserValet => &["skills", "list"],
        }
    }

    /// Guidance tied to one service or hosted environment is left out; `agent-browser skills
    /// get <name>` still prints it.
    fn hidden(self, name: &str) -> bool {
        self == Self::AgentBrowser
            && matches!(
                name,
                "agentcore"
                    | "poppy"
                    | "protected-vercel-deployments"
                    | "slack"
                    | "vercel"
                    | "vercel-sandbox"
            )
    }

    /// Browser Valet mirrors Agent Browser's names, so they get a prefix.
    fn skill_name(self, cli_name: &str) -> String {
        match self {
            Self::AgentBrowser => cli_name.to_owned(),
            Self::BrowserValet => format!("bvl-{cli_name}"),
        }
    }

    /// `(name, description)` pairs of the list output.
    fn parse_list(self, output: &str) -> Result<Vec<(String, String)>, String> {
        match self {
            Self::AgentBrowser => {
                let parsed: serde_json::Value =
                    serde_json::from_str(output).map_err(|error| error.to_string())?;
                let data = parsed
                    .get("data")
                    .ok_or_else(|| "Invalid Agent Browser skill catalog response".to_owned())?;
                let data = data
                    .as_array()
                    .ok_or_else(|| "Invalid Agent Browser skill catalog data".to_owned())?;
                data.iter()
                    .map(|value| {
                        let text = |key: &str| value[key].as_str().map(str::to_owned);
                        text("name")
                            .zip(text("description"))
                            .ok_or_else(|| "Invalid Agent Browser skill catalog entry".to_owned())
                    })
                    .collect()
            }
            Self::BrowserValet => output
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| {
                    let (name, description) = line
                        .split_once('\t')
                        .ok_or_else(|| "Invalid Browser Valet skill list entry".to_owned())?;
                    Ok((name.trim().to_owned(), description.trim().to_owned()))
                })
                .collect(),
        }
    }
}

/// Replaces the `name:` line of the leading frontmatter block.
fn rename_frontmatter(content: &str, name: &str) -> String {
    if !content.starts_with("---\n") && !content.starts_with("---\r\n") {
        return content.to_owned();
    }
    let Some(end) = content[3..].find("\n---").map(|at| at + 3 + 4) else {
        return content.to_owned();
    };
    let mut done = false;
    let block: String = content[..end]
        .split_inclusive('\n')
        .map(|line| {
            if done || !line.starts_with("name:") {
                return line.to_owned();
            }
            done = true;
            let newline = &line[line.trim_end_matches(['\r', '\n']).len()..];
            format!("name: {name}{newline}")
        })
        .collect();
    format!("{block}{}", &content[end..])
}

#[derive(Default)]
struct Staged {
    skills: Vec<Skill>,
    folder: Option<tempfile::TempDir>,
}

/// One CLI's catalog.
pub struct CliSkillCatalog {
    source: CliSkillSource,
    runner: Arc<dyn CliRunner>,
    staged: Mutex<Staged>,
    started: tokio::sync::OnceCell<()>,
}

impl CliSkillCatalog {
    pub fn new(source: CliSkillSource, runner: Arc<dyn CliRunner>) -> Self {
        Self {
            source,
            runner,
            staged: Mutex::default(),
            started: tokio::sync::OnceCell::new(),
        }
    }

    pub fn system(source: CliSkillSource) -> Self {
        Self::new(source, Arc::new(PathRunner(source.command())))
    }

    pub fn source(&self) -> CliSkillSource {
        self.source
    }

    pub fn skills(&self) -> Vec<Skill> {
        self.staged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .skills
            .clone()
    }

    /// Stages the skills once; all or nothing. Never fails.
    pub async fn start(&self) {
        self.started
            .get_or_init(async || match self.stage().await {
                Ok(staged) => {
                    let count = staged.skills.len();
                    if count > 0 {
                        tracing::info!(count, "{} skills initialized", self.source.label());
                    }
                    *self.staged.lock().unwrap_or_else(PoisonError::into_inner) = staged;
                }
                Err(CliError::Missing) => {}
                Err(CliError::Failed(error)) => {
                    tracing::warn!(%error, "{} skill discovery failed", self.source.label());
                }
            })
            .await;
    }

    async fn stage(&self) -> Result<Staged, CliError> {
        let source = self.source;
        let label = source.label();
        let listed = self.runner.run(source.list_args()).await?;
        let entries: Vec<(String, String, String)> = source
            .parse_list(&listed)
            .map_err(CliError::Failed)?
            .into_iter()
            .filter(|(name, _)| !source.hidden(name))
            .map(|(cli_name, description)| (source.skill_name(&cli_name), cli_name, description))
            .collect();
        let mut names = std::collections::HashSet::new();
        for (name, _, description) in &entries {
            let invalid =
                |what: &str| CliError::Failed(format!("Invalid {label} skill {what}: {name}"));
            if !validate_name(name, name).is_empty() {
                return Err(invalid("name"));
            }
            if validate_description(Some(description)).is_some() {
                return Err(invalid("description"));
            }
            if !names.insert(name.clone()) {
                return Err(CliError::Failed(format!("Duplicate {label} skill names")));
            }
        }
        if entries.is_empty() {
            return Ok(Staged::default());
        }
        let failed = |error: std::io::Error| CliError::Failed(error.to_string());
        // Dropped, and with it removed, on any failure below.
        let folder = tempfile::Builder::new()
            .prefix(&format!("nerve-{}-skills-", source.command()))
            .tempdir()
            .map_err(failed)?;
        let root: &Path = folder.path();
        let stages = entries.iter().map(|(name, cli_name, _)| async move {
            let args = ["skills", "get", cli_name.as_str(), "--full"];
            let content = self.runner.run(&args).await?;
            let content = if name == cli_name {
                content
            } else {
                rename_frontmatter(&content, name)
            };
            let dir = root.join(name);
            tokio::fs::create_dir(&dir).await.map_err(failed)?;
            tokio::fs::write(dir.join("SKILL.md"), content)
                .await
                .map_err(failed)
        });
        for result in futures::future::join_all(stages).await {
            result?;
        }
        let loaded = load_skills(&[root.to_path_buf()]);
        let mut skills = Vec::new();
        let mut problems: Vec<String> = loaded
            .diagnostics
            .iter()
            .map(|d| format!("{}: {}", d.path.display(), d.message))
            .collect();
        for (name, ..) in &entries {
            match loaded.skills.iter().find(|skill| skill.name == *name) {
                Some(skill) => skills.push(skill.clone()),
                None => problems.push(format!("missing staged skill: {name}")),
            }
        }
        if !problems.is_empty() {
            return Err(CliError::Failed(format!(
                "Could not load staged {label} skills: {}",
                problems.join("; ")
            )));
        }
        Ok(Staged {
            skills,
            folder: Some(folder),
        })
    }

    /// Empties the catalog and removes the staged folder.
    pub fn close(&self) {
        let staged =
            std::mem::take(&mut *self.staged.lock().unwrap_or_else(PoisonError::into_inner));
        drop(staged.folder);
    }
}

#[cfg(test)]
#[path = "tests/cli.rs"]
mod tests;
