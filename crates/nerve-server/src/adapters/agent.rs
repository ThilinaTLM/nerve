//! Builds the agent configuration over what permissions and tools already share.

use std::path::Path;
use std::sync::Arc;

use nerve_config::agent::creation::Creation;
use nerve_config::agent::transitions::ProfileTransitions;
use nerve_config::capture::{Captures, SkillSources, TurnBuilder};
use nerve_config::extensions::ExtensionSettings;
use nerve_config::fence::Counter;
use nerve_config::skills::builtin::load_builtin_skills;
use nerve_config::skills::cli::{CliSkillCatalog, CliSkillSource};
use nerve_tools::catalog::Catalog;

use super::configuration::AgentConfiguration;
use super::facts::CatalogTools;
use super::resources::{NoExtensions, NoRuntimes, NoTurnTools};
use super::tool_ports::ToolPorts;

/// Today in the machine's time zone, as the system prompt states it.
fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    #[cfg(unix)]
    let now = {
        let seconds = now as libc::time_t;
        // SAFETY: `tm` is plain data that `localtime_r` fills; both pointers are valid.
        let offset = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&seconds, &mut tm);
            tm.tm_gmtoff
        };
        now + i64::from(offset)
    };
    let date = nerve_compat::date::to_iso_string(now * 1000).unwrap_or_default();
    date.chars().take(10).collect()
}

/// `resources` is raised when accounts or credentials change.
pub async fn agent_configuration(
    home: &Path,
    skills: &Path,
    tools: &ToolPorts,
    catalog: Arc<Catalog>,
    resources: Counter,
) -> anyhow::Result<AgentConfiguration> {
    let agent_browser = Arc::new(CliSkillCatalog::system(CliSkillSource::AgentBrowser));
    let browser_valet = Arc::new(CliSkillCatalog::system(CliSkillSource::BrowserValet));
    for cli in [agent_browser.clone(), browser_valet.clone()] {
        tokio::spawn(async move { cli.start().await });
    }
    let nerve = load_builtin_skills(skills).unwrap_or_else(|error| {
        tracing::warn!(%error, "the built-in skills cannot be read");
        Vec::new()
    });
    let extensions = ExtensionSettings::new(tools.files.clone(), Arc::new(NoExtensions));
    let agents = tools.agents.clone();
    for problem in agents.initialize().await? {
        tracing::warn!(%problem, "a configuration document has a problem");
    }
    let builder = TurnBuilder {
        home: home.to_owned(),
        agents: agents.clone(),
        extensions: extensions.clone(),
        builtin: Arc::new(CatalogTools(catalog)),
        turn: Arc::new(NoTurnTools),
        skills: SkillSources {
            builtin_root: skills.to_owned(),
            nerve: Arc::new(nerve),
            agent_browser,
            browser_valet,
        },
        today: Arc::new(today),
    };
    let captures = Captures::new(
        builder,
        tools.facts.clone(),
        Arc::new(NoRuntimes),
        resources,
    );
    // Admissions record the generations of the request a call came from.
    let _ = tools.captures.set(captures.clone());
    Ok(AgentConfiguration {
        captures,
        creation: Creation::new(
            agents.clone(),
            Some(extensions),
            Arc::new(tools.source.clone()),
        ),
        transitions: ProfileTransitions::new(agents.clone()),
        agents,
        facts: tools.facts.clone(),
    })
}
