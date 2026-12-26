//! Per connection: what it wants, and the monitor watches that follow from it.

use std::collections::HashMap;
use std::sync::Arc;

use super::policy::{Demand, ProjectDemand};

/// In the order the connections and their projects appeared.
#[derive(Default)]
pub(crate) struct Demands {
    owners: Vec<(String, Vec<(String, Demand)>)>,
    /// The repositories last sent to the monitor, by owner and project.
    pub sent: HashMap<(String, String), Vec<String>>,
    /// Orders the monitor updates of one project.
    pub tails: HashMap<String, Arc<tokio::sync::Mutex<()>>>,
}

impl Demands {
    pub fn set(&mut self, owner: &str, project_id: &str, demand: Demand) {
        let hint = demand.hint.as_deref().is_some_and(|hint| !hint.is_empty());
        if !demand.visible && demand.detail.is_empty() && !hint {
            self.clear(owner, Some(project_id));
            return;
        }
        let at = self
            .owners
            .iter()
            .position(|(name, _)| name == owner)
            .unwrap_or_else(|| {
                self.owners.push((owner.to_owned(), Vec::new()));
                self.owners.len() - 1
            });
        let projects = &mut self.owners[at].1;
        match projects.iter_mut().find(|(id, _)| id == project_id) {
            Some((_, old)) => *old = demand,
            None => projects.push((project_id.to_owned(), demand)),
        }
    }

    pub fn clear(&mut self, owner: &str, project_id: Option<&str>) {
        for (name, projects) in &mut self.owners {
            if name == owner {
                projects.retain(|(id, _)| project_id.is_some_and(|gone| gone != id));
            }
        }
        self.owners.retain(|(_, projects)| !projects.is_empty());
    }

    /// Forgets what was sent for an owner, or for one of its projects.
    pub fn forget_sent(&mut self, owner: &str, project_id: Option<&str>) {
        self.sent
            .retain(|(o, p), _| o != owner || project_id.is_some_and(|gone| gone != p));
    }

    pub fn projects_of(&self, owner: &str) -> Vec<String> {
        self.owners
            .iter()
            .filter(|(name, _)| name == owner)
            .flat_map(|(_, projects)| projects.iter().map(|(id, _)| id.clone()))
            .collect()
    }

    fn all<'a>(&'a self, project_id: &'a str) -> impl Iterator<Item = (&'a str, &'a Demand)> {
        self.owners.iter().filter_map(move |(owner, projects)| {
            projects
                .iter()
                .find(|(id, _)| id == project_id)
                .map(|(_, demand)| (owner.as_str(), demand))
        })
    }

    pub fn of_project(&self, project_id: &str) -> ProjectDemand {
        ProjectDemand::of(self.all(project_id).map(|(_, demand)| demand))
    }

    pub fn watched(&self, project_id: &str) -> bool {
        self.all(project_id).next().is_some()
    }

    pub fn owners_of(&self, project_id: &str) -> Vec<String> {
        self.all(project_id)
            .map(|(owner, _)| owner.to_owned())
            .collect()
    }

    pub fn of_owner(&self, owner: &str, project_id: &str) -> ProjectDemand {
        ProjectDemand::of(
            self.all(project_id)
                .filter(|(name, _)| *name == owner)
                .map(|(_, demand)| demand),
        )
    }

    pub fn reset(&mut self) {
        self.owners.clear();
        self.sent.clear();
    }
}
