//! The two sides of one changed file.

use nerve_contracts::{
    GitChangeArea, GitFileDiffGetResult, GitFileDiffGetResultVariant0,
    GitFileDiffGetResultVariant1, lit,
};
use nerve_git::git::{DocumentSource, DocumentSourceKind};
use nerve_git::lanes::GitCtx;

use super::{Error, GitService};

impl GitService {
    pub async fn file_diff(
        &self,
        ctx: &GitCtx,
        project_id: &str,
        relative_path: &str,
        path: &str,
        area: GitChangeArea,
    ) -> Result<GitFileDiffGetResult, Error> {
        let dir = self.resolve_repo_dir(project_id, relative_path).await?;
        let snapshot = self.reads().snapshot(ctx, &dir, false).await?;
        let file = snapshot
            .files
            .iter()
            .find(|file| file.path == path || file.renamed_from.as_deref() == Some(path));
        let resolved = file.map_or(path, |file| &file.path).to_string();
        let renamed_from = file.and_then(|file| file.renamed_from.clone());
        let original_path = renamed_from.clone().unwrap_or_else(|| resolved.clone());
        let staged = area == GitChangeArea::Staged;
        let original = if file.is_some_and(|f| if staged { f.index == "A" } else { f.untracked }) {
            DocumentSourceKind::Empty
        } else if staged {
            DocumentSourceKind::Revision("HEAD".to_string())
        } else {
            DocumentSourceKind::Index
        };
        let modified = if file.is_some_and(|f| {
            if staged {
                f.index == "D"
            } else {
                f.worktree == "D"
            }
        }) {
            DocumentSourceKind::Empty
        } else if staged {
            DocumentSourceKind::Index
        } else {
            DocumentSourceKind::Worktree
        };
        let source = |kind, path: &str| DocumentSource {
            kind,
            path: path.to_string(),
        };
        let original = source(original, &original_path);
        let modified = source(modified, &resolved);
        let documents = self
            .reads()
            .file_diff(ctx, &dir, original, modified)
            .await?;
        Ok(if documents.original.binary || documents.modified.binary {
            GitFileDiffGetResultVariant1 {
                path: resolved,
                renamed_from,
                area,
                binary: lit::True,
            }
            .into()
        } else {
            GitFileDiffGetResultVariant0 {
                path: resolved,
                renamed_from,
                area,
                binary: lit::False,
                original: documents.original.content.unwrap_or_default(),
                modified: documents.modified.content.unwrap_or_default(),
            }
            .into()
        })
    }
}
