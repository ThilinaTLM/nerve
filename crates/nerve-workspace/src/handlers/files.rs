//! `filesystem.*`, without the monitor operations, which the server registers
//! beside the monitor.

use std::path::PathBuf;
use std::sync::Arc;

use nerve_contracts::ApiError;
use nerve_contracts::operations::*;
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};
use serde_json::json;

use super::{failed, shaped};
use crate::files::search::{PathIndexes, search_content, search_entries};
use crate::files::{browser, listing::ProjectListings, mutations, project_directory};
use crate::ports::Projects;

#[derive(Clone)]
pub struct FileHandlers {
    pub projects: Arc<dyn Projects>,
    pub listings: ProjectListings,
    pub indexes: PathIndexes,
}

impl FileHandlers {
    fn directory(&self, project_id: &str) -> Result<PathBuf, ApiError> {
        project_directory(self.projects.as_ref(), project_id).map_err(failed)
    }

    pub fn register(&self, registry: &mut dyn OperationRegistry) -> Result<(), RegisterError> {
        macro_rules! on {
            ($operation:ty, |$held:ident, $ctx:ident, $params:ident| $body:expr) => {{
                let services = self.clone();
                registry.handle::<$operation, _, _>(move |$ctx, $params| {
                    let $held = services.clone();
                    async move {
                        let _ = (&$ctx, &$held, &$params);
                        shaped($body)
                    }
                })?;
            }};
        }
        on!(FilesystemLocationsGet, |s, ctx, p| {
            browser::filesystem_locations().await.map_err(failed)?
        });
        on!(FilesystemDirectoriesCreate, |s, ctx, p| {
            browser::create_directory(p.parent, p.name)
                .await
                .map_err(failed)?
        });
        on!(FilesystemDirectoriesList, |s, ctx, p| {
            let hidden = p.show_hidden.unwrap_or_default();
            browser::directory_listing(p.path, hidden)
                .await
                .map_err(failed)?
        });
        on!(FilesystemProjectEntriesList, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            s.listings.page(directory, p).await.map_err(failed)?
        });
        on!(FilesystemProjectEntriesCreate, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            let entry = mutations::create_entry(directory, p).await;
            json!({ "entry": entry.map_err(failed)? })
        });
        on!(FilesystemProjectEntriesMove, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            let entry = mutations::move_entry(directory, p.from, p.to).await;
            json!({ "entry": entry.map_err(failed)? })
        });
        on!(FilesystemProjectEntriesCopy, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            let entry = mutations::copy_entry(directory, p.from, p.to).await;
            json!({ "entry": entry.map_err(failed)? })
        });
        on!(FilesystemProjectEntriesDelete, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            let deleted = mutations::delete_entries(directory, p.paths).await;
            json!({ "deleted": deleted.map_err(failed)? })
        });
        on!(FilesystemProjectEntriesTrash, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            let deleted = mutations::trash_entries(directory, p.paths).await;
            json!({ "deleted": deleted.map_err(failed)? })
        });
        on!(FilesystemProjectPathsSearch, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            s.indexes.search(directory, p).await.map_err(failed)?
        });
        on!(FilesystemProjectContentSearch, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            search_content(directory, p, &ctx.cancel)
                .await
                .map_err(failed)?
        });
        on!(FilesystemProjectEntriesSearch, |s, ctx, p| {
            let directory = s.directory(&p.project_id)?;
            search_entries(directory, p, &ctx.cancel)
                .await
                .map_err(failed)?
        });
        Ok(())
    }
}
