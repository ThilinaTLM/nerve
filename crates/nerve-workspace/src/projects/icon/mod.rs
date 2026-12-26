//! The icon of a project: pinned by the user or discovered, normalized and
//! cached for a day.

mod declarations;
mod discovery;
mod image;
mod vocabulary;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures::future::{BoxFuture, FutureExt, Shared};
use nerve_media::image::{Format, Options, prepare_async};
use sha2::{Digest, Sha256};

use crate::ServiceError;
use crate::files::project_directory;
use crate::ports::Projects;

pub use discovery::{IconCandidate, rank_icon_candidates};
pub use image::{dimension_score, icon_mime_type, is_plausible_image};

const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const CACHED: usize = 256;
const MAX_DIMENSION: u32 = 96;
const MAX_BASE64_BYTES: usize = 8_000_000;
/// Top-ranked loadable candidates scored again once their shape is known.
const SHORTLIST: usize = 12;
/// A project pins its icon with one of these, which wins over every candidate.
const OVERRIDES: [&str; 6] = [
    ".nerve/icon.svg",
    ".nerve/icon.png",
    ".nerve/icon.webp",
    ".nerve/icon.jpg",
    ".nerve/icon.jpeg",
    ".nerve/icon.ico",
];

#[derive(Debug, PartialEq, Eq)]
pub struct ProjectIcon {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub etag: String,
}

type Found = Shared<BoxFuture<'static, Option<Arc<ProjectIcon>>>>;

struct Cached {
    project_id: String,
    until: Instant,
    icon: Found,
}

#[derive(Clone)]
pub struct ProjectIcons {
    projects: Arc<dyn Projects>,
    /// Least recently used first.
    cache: Arc<Mutex<Vec<Cached>>>,
}

fn load(root: &Path, path: &str) -> Option<(Vec<u8>, &'static str)> {
    let mime = icon_mime_type(path)?;
    let bytes = discovery::read_contained(root, path, image::max_icon_bytes(path))?;
    is_plausible_image(&bytes, path).then_some((bytes, mime))
}

async fn loaded(root: &Path, path: &str) -> Option<(Vec<u8>, &'static str)> {
    let (root, path) = (root.to_path_buf(), path.to_string());
    tokio::task::spawn_blocking(move || load(&root, &path))
        .await
        .ok()
        .flatten()
}

async fn normalize((bytes, mime): (Vec<u8>, &'static str)) -> ProjectIcon {
    let mut options = Options::new(MAX_DIMENSION, MAX_BASE64_BYTES);
    options.accepted_formats = vec![Format::Png, Format::Jpeg, Format::Gif, Format::Webp];
    // SVG, ICO and unusual images the normalizer does not read stay as they are.
    let (bytes, mime_type) = match prepare_async(bytes.clone(), options).await {
        Ok(prepared) => (prepared.data, prepared.format.mime().to_string()),
        Err(_) => (bytes, mime.to_string()),
    };
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .take(12)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    ProjectIcon {
        etag: format!("\"{digest}\""),
        bytes,
        mime_type,
    }
}

async fn discover(directory: PathBuf) -> Option<Arc<ProjectIcon>> {
    let root = tokio::fs::canonicalize(directory)
        .await
        .map(nerve_compat::path::plain)
        .ok()?;
    for path in OVERRIDES {
        if let Some(found) = loaded(&root, path).await {
            return Some(Arc::new(normalize(found).await));
        }
    }
    let mut best: Option<((Vec<u8>, &'static str), f64)> = None;
    let mut shortlisted = 0;
    for candidate in rank_icon_candidates(root.clone()).await {
        if shortlisted >= SHORTLIST {
            break;
        }
        let Some(found) = loaded(&root, &candidate.path).await else {
            continue;
        };
        shortlisted += 1;
        let score = candidate.score + dimension_score(&found.0, &candidate.path);
        if best.as_ref().is_none_or(|(_, held)| score > *held) {
            best = Some((found, score));
        }
    }
    let (found, _) = best?;
    Some(Arc::new(normalize(found).await))
}

impl ProjectIcons {
    pub fn new(projects: Arc<dyn Projects>) -> Self {
        Self {
            projects,
            cache: Arc::default(),
        }
    }

    fn cache(&self) -> MutexGuard<'_, Vec<Cached>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn get(&self, project_id: &str) -> Result<Option<Arc<ProjectIcon>>, ServiceError> {
        // Checked even when a cached entry outlived the project.
        let directory = project_directory(self.projects.as_ref(), project_id)?;
        let icon = {
            let mut cache = self.cache();
            let held = cache.iter().position(|c| c.project_id == project_id);
            let entry = held
                .map(|at| cache.remove(at))
                .filter(|cached| cached.until > Instant::now())
                .unwrap_or_else(|| Cached {
                    project_id: project_id.to_string(),
                    until: Instant::now() + CACHE_TTL,
                    icon: discover(directory).boxed().shared(),
                });
            let icon = entry.icon.clone();
            cache.push(entry);
            if cache.len() > CACHED {
                cache.remove(0);
            }
            icon
        };
        Ok(icon.await)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
