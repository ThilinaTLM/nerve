//! Skill roots, approval and precedence. Port of the skill half of `resource-loader.ts`.

use std::path::{Path, PathBuf};

use nerve_contracts::{TrustState, TrustedResourceKind};
use nerve_storage::paths::{normalize, user_home};

use super::digest::{MAX_FILES, SkillFile, skill_digest, skill_files};
use super::loader::{Loaded, Skill, load_skills};
use crate::error::Result;
use crate::trust::{TrustStore, state_of};

/// Where the skills of one request are found.
#[derive(Debug, Clone)]
pub struct SkillRoots {
    pub project: Vec<PathBuf>,
    pub user: Vec<PathBuf>,
}

/// `<project>/.nerve/skills` and every `.agents/skills` from the project upward, then the
/// user roots. The user's own `.agents/skills` is never a project root.
pub fn skill_roots(project: Option<&Path>, nerve_home: &Path) -> SkillRoots {
    skill_roots_in(project, nerve_home, &user_home())
}

pub fn skill_roots_in(project: Option<&Path>, nerve_home: &Path, home: &Path) -> SkillRoots {
    let user_agents = normalize(&home.join(".agents").join("skills"));
    let project = project.map_or_else(Vec::new, |directory| {
        let directory = normalize(&std::path::absolute(directory).unwrap_or(directory.into()));
        let mut roots = vec![directory.join(".nerve").join("skills")];
        roots.extend(
            directory
                .ancestors()
                .map(|ancestor| ancestor.join(".agents").join("skills"))
                .filter(|candidate| candidate.exists() && *candidate != user_agents),
        );
        roots
    });
    SkillRoots {
        project,
        user: vec![nerve_home.join("agent").join("skills"), user_agents],
    }
}

/// The first skill of each name wins.
pub fn deduplicate(skills: impl IntoIterator<Item = Skill>) -> Vec<Skill> {
    let mut seen = std::collections::HashSet::new();
    skills
        .into_iter()
        .filter(|skill| seen.insert(skill.name.clone()))
        .collect()
}

/// Both groups with their diagnostics, before precedence. Blocking file work.
pub fn load_groups(roots: &SkillRoots) -> (Loaded, Loaded) {
    (load_skills(&roots.project), load_skills(&roots.user))
}

/// What the user decided about a skill folder, and what is in it.
#[derive(Debug, Clone)]
pub struct SkillApproval {
    pub folder: PathBuf,
    pub content_digest: String,
    pub files: Vec<SkillFile>,
    pub trust_state: TrustState,
    /// A decision exists and the folder differs from what it was made on.
    pub changed_since_decision: bool,
}

/// Blocking file work.
pub fn review_skill(
    trust: &TrustStore,
    project_id: Option<&str>,
    skill: &Skill,
) -> Result<SkillApproval> {
    let folder = skill
        .file_path
        .parent()
        .unwrap_or(&skill.file_path)
        .to_path_buf();
    let mut files = skill_files(&folder)?;
    let content_digest = skill_digest(&folder, &files)?;
    let row = trust.find(
        TrustedResourceKind::Skill,
        project_id,
        &folder.to_string_lossy(),
    )?;
    let mut trust_state = state_of(row.as_ref(), &content_digest);
    // A folder too large to hash is never trusted, but a decline of it stays.
    if files.len() > MAX_FILES && trust_state == TrustState::Trusted {
        trust_state = TrustState::NeedsReview;
    }
    files.truncate(MAX_FILES);
    Ok(SkillApproval {
        folder,
        changed_since_decision: row.is_some_and(|row| row.content_digest != content_digest),
        content_digest,
        files,
        trust_state,
    })
}

fn approved(
    trust: &TrustStore,
    project_id: Option<&str>,
    skills: Vec<Skill>,
) -> Result<Vec<Skill>> {
    let mut kept = Vec::new();
    for skill in skills {
        if review_skill(trust, project_id, &skill)?.trust_state == TrustState::Trusted {
            kept.push(skill);
        }
    }
    Ok(kept)
}

/// Which skills a capture offers.
#[derive(Debug, Clone, Default)]
pub struct SkillSelection {
    pub disabled: Vec<String>,
    /// `None` allows every file skill.
    pub enabled_file: Option<Vec<String>>,
    pub enabled_nerve: Vec<String>,
    pub enabled_agent_browser: Vec<String>,
    pub enabled_browser_valet: Vec<String>,
}

/// The catalogs that come with Nerve and the browser CLIs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Catalogs<'a> {
    pub nerve: &'a [Skill],
    pub agent_browser: &'a [Skill],
    pub browser_valet: &'a [Skill],
}

/// Project and user skills that are approved (with `trust`), then the catalogs; the first
/// name wins. Duplicates within a group are removed before approval. Blocking file work.
pub fn effective_skills(
    roots: &SkillRoots,
    trust: Option<(&TrustStore, &str)>,
    selection: &SkillSelection,
    catalogs: Catalogs<'_>,
) -> Result<Vec<Skill>> {
    let (project, user) = load_groups(roots);
    let mut project = deduplicate(project.skills);
    let mut user = deduplicate(user.skills);
    if let Some((trust, project_id)) = trust {
        project = approved(trust, Some(project_id), project)?;
        user = approved(trust, None, user)?;
    }
    let file = deduplicate(project.into_iter().chain(user))
        .into_iter()
        .filter(|skill| {
            !selection.disabled.contains(&skill.name)
                && selection
                    .enabled_file
                    .as_ref()
                    .is_none_or(|enabled| enabled.contains(&skill.name))
        });
    let chosen = |skills: &[Skill], names: &[String]| {
        skills
            .iter()
            .filter(|skill| names.contains(&skill.name))
            .cloned()
            .collect::<Vec<_>>()
    };
    Ok(deduplicate(
        file.chain(chosen(catalogs.nerve, &selection.enabled_nerve))
            .chain(chosen(
                catalogs.agent_browser,
                &selection.enabled_agent_browser,
            ))
            .chain(chosen(
                catalogs.browser_valet,
                &selection.enabled_browser_valet,
            )),
    ))
}
