//! Files, previews, project icons and the programs that open a project: their
//! operations, their HTTP routes and what the status route says about them.

use std::path::Path;
use std::sync::Arc;

use nerve_contracts::{ExternalEditorStatuses, ExternalTerminalStatus};
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_protocol::ports::{OperationRegistry, RegisterError};
use nerve_storage::paths::HomePaths;
use nerve_workspace::badges::Badges;
use nerve_workspace::files::listing::ProjectListings;
use nerve_workspace::files::search::PathIndexes;
use nerve_workspace::handlers::files::FileHandlers;
use nerve_workspace::handlers::projects::ProjectOpenHandlers;
use nerve_workspace::ports::Projects;
use nerve_workspace::preview::HtmlPreviews;
use nerve_workspace::projects::{ProjectEditors, ProjectIcons, ProjectTerminals};

use super::routes;
use crate::http::routes::status::DesktopTools;

#[derive(Clone)]
struct Desktop {
    editors: ProjectEditors,
    terminals: ProjectTerminals,
}

impl DesktopTools for Desktop {
    fn editors(&self) -> ExternalEditorStatuses {
        self.editors.status_snapshot()
    }

    fn terminal(&self) -> ExternalTerminalStatus {
        self.terminals.status_snapshot()
    }
}

pub struct Surface {
    routes: routes::Routes,
    desktop: Desktop,
}

impl Surface {
    /// `indexes` are the ones `@` completions read, so that file search shares them.
    pub fn start(
        registry: &mut dyn OperationRegistry,
        home: &Path,
        projects: Arc<dyn Projects>,
        indexes: PathIndexes,
    ) -> Result<Self, RegisterError> {
        FileHandlers {
            projects: projects.clone(),
            listings: ProjectListings::default(),
            indexes,
        }
        .register(registry)?;
        let desktop = Desktop {
            editors: ProjectEditors::new(projects.clone()),
            terminals: ProjectTerminals::new(projects.clone()),
        };
        ProjectOpenHandlers {
            editors: desktop.editors.clone(),
            terminals: desktop.terminals.clone(),
        }
        .register(registry)?;
        Ok(Self {
            routes: routes::Routes {
                images: HomePaths::new(home).images,
                previews: HtmlPreviews::new(projects.clone()),
                icons: ProjectIcons::new(projects.clone()),
                badges: Badges::new(UrlGuard::default(), NetworkSettings::process()),
                projects,
            },
            desktop,
        })
    }

    pub fn routes(&self) -> axum::Router {
        routes::router(self.routes.clone())
    }

    pub fn desktop_tools(&self) -> Arc<dyn DesktopTools> {
        Arc::new(self.desktop.clone())
    }
}
