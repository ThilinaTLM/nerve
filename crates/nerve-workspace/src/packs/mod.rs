//! The pack catalog, what of it is installed and its downloads under `<home>/packs`.

mod activity;
mod download;

use nerve_compat::json::WholeNumber as _;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nerve_contracts::{
    InstalledPackManifest, PackDefinition, PackFile, PackInstallStatus, PackState, PackVariant,
};
use nerve_media::archive;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

pub use activity::PackActivity;

use self::download::{DownloadError, download};
use crate::ServiceError;
use crate::launches::logs::now_iso;
use crate::voice::PackFiles;

const MANIFEST_FILE: &str = "pack.json";
const STAGING_PREFIX: &str = ".staging-";
const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;

/// The packs Nerve offers; nothing else is ever downloaded.
pub fn pack_catalog() -> Vec<PackDefinition> {
    serde_json::from_str(include_str!("../../assets/pack-catalog.json")).unwrap_or_default()
}

/// `linux-x64`, `darwin-arm64`, `win32-x64`, as the catalog names platforms.
pub fn current_platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}

#[async_trait]
pub trait PackListener: Send + Sync {
    /// Progress is throttled by the service.
    fn changed(&self, packs: &Packs, state: PackState);
    /// Called before a pack folder is deleted, so that engines release its files.
    async fn before_remove(&self, pack_id: &str) -> Result<(), ServiceError>;
}

pub struct PacksOptions {
    pub packs_path: PathBuf,
    pub catalog: Vec<PackDefinition>,
    pub platform: String,
    pub progress_interval: Duration,
    pub download_attempts: u32,
    /// Multiplied by the try number.
    pub retry_delay: Duration,
    pub stall_timeout: Duration,
}

impl PacksOptions {
    pub fn new(packs_path: PathBuf) -> Self {
        Self {
            packs_path,
            catalog: pack_catalog(),
            platform: current_platform(),
            progress_interval: Duration::from_millis(250),
            download_attempts: 5,
            retry_delay: Duration::from_secs(1),
            stall_timeout: Duration::from_secs(60),
        }
    }
}

struct Installed {
    directory: PathBuf,
    disk_bytes: u64,
}

struct Active {
    plan: Vec<String>,
    cancel: CancellationToken,
    total_bytes: u64,
    received_bytes: u64,
    done: watch::Receiver<bool>,
}

#[derive(Default)]
struct State {
    installed: HashMap<String, Installed>,
    failures: HashMap<String, String>,
    active: Option<Active>,
    last_progress: Option<Instant>,
}

struct Inner {
    options: PacksOptions,
    state: Mutex<State>,
    listener: OnceLock<Arc<dyn PackListener>>,
}

#[derive(Clone)]
pub struct Packs(Arc<Inner>);

fn variant_bytes(variant: &PackVariant) -> u64 {
    variant.files.iter().map(|file| file.size).sum()
}

async fn hash_file(path: PathBuf) -> Result<(String, u64), String> {
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(path)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        let mut size = 0;
        loop {
            let read = std::io::Read::read(&mut file, &mut buffer)?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
            size += read as u64;
        }
        let digest = hash.finalize();
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok::<_, std::io::Error>((hex, size))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())
}

/// A version folder is installed when `pack.json` is its own and every file has its size.
async fn read_installed(directory: &Path, id: &str, version: &str) -> Option<Installed> {
    let text = tokio::fs::read_to_string(directory.join(MANIFEST_FILE))
        .await
        .ok()?;
    let manifest: InstalledPackManifest = serde_json::from_str(&text).ok()?;
    if manifest.id != id || manifest.version != version {
        return None;
    }
    let mut disk_bytes = 0;
    for file in &manifest.files {
        let metadata = tokio::fs::metadata(directory.join(&file.path)).await.ok()?;
        if metadata.len() != file.size {
            return None;
        }
        disk_bytes += file.size;
    }
    Some(Installed {
        directory: directory.to_owned(),
        disk_bytes,
    })
}

async fn remove_tree(path: &Path) -> std::io::Result<()> {
    let result = tokio::fs::remove_dir_all(path).await;
    let result = match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {
            tokio::fs::remove_file(path).await
        }
        other => other,
    };
    match result {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

async fn names(directory: &Path) -> std::io::Result<Vec<String>> {
    let mut entries = tokio::fs::read_dir(directory).await?;
    let mut names = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

fn busy(message: impl Into<String>) -> ServiceError {
    ServiceError::new(409, "PACK_INSTALL_BUSY", message)
}

impl Packs {
    pub fn new(options: PacksOptions) -> Self {
        Self(Arc::new(Inner {
            options,
            state: Mutex::default(),
            listener: OnceLock::new(),
        }))
    }

    /// The listener depends on services that read packs, so it is set once after them.
    pub fn listen(&self, listener: Arc<dyn PackListener>) {
        let _ = self.0.listener.set(listener);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emit(&self, state: PackState) {
        if let Some(listener) = self.0.listener.get() {
            listener.changed(self, state);
        }
    }

    /// Reads what is installed and removes interrupted installs and damaged folders.
    /// Never fails: what cannot be read counts as not installed.
    pub async fn scan(&self) {
        let root = &self.0.options.packs_path;
        self.lock().installed.clear();
        let Ok(packs) = names(root).await else {
            return;
        };
        for name in packs {
            let directory = root.join(&name);
            if name.starts_with(STAGING_PREFIX) {
                if let Err(error) = remove_tree(&directory).await {
                    tracing::warn!("Pack scan failed: {error}");
                }
                continue;
            }
            let Ok(versions) = names(&directory).await else {
                continue;
            };
            let current = self.definition(&name).ok().map(|pack| pack.version.clone());
            for version in versions {
                let folder = directory.join(&version);
                match read_installed(&folder, &name, &version).await {
                    Some(installed) if current.as_ref() == Some(&version) => {
                        self.lock().installed.insert(name.clone(), installed);
                    }
                    Some(_) => {}
                    None => {
                        if let Err(error) = remove_tree(&folder).await {
                            tracing::warn!("Pack scan failed: {error}");
                        }
                    }
                }
            }
        }
    }

    fn definition(&self, id: &str) -> Result<&PackDefinition, ServiceError> {
        self.0
            .options
            .catalog
            .iter()
            .find(|pack| pack.id == id)
            .ok_or_else(|| ServiceError::new(404, "PACK_NOT_FOUND", format!("Unknown pack: {id}")))
    }

    fn variant<'a>(&self, pack: &'a PackDefinition) -> Option<&'a PackVariant> {
        let find = |platform: &str| {
            pack.variants
                .iter()
                .find(|variant| variant.platform.as_str() == platform)
        };
        find(&self.0.options.platform).or_else(|| find("any"))
    }

    pub fn list(&self) -> Vec<PackState> {
        let state = self.lock();
        self.0
            .options
            .catalog
            .iter()
            .filter_map(|pack| self.state_of(&state, pack))
            .collect()
    }

    pub fn get(&self, id: &str) -> Result<PackState, ServiceError> {
        let pack = self.definition(id)?;
        self.state_of(&self.lock(), pack)
            .ok_or_else(|| ServiceError::internal("Invalid pack definition"))
    }

    fn missing_bytes(&self, state: &State, id: &str, seen: &mut HashSet<String>) -> u64 {
        if seen.contains(id) || state.installed.contains_key(id) {
            return 0;
        }
        seen.insert(id.to_owned());
        let Ok(pack) = self.definition(id) else {
            return 0;
        };
        let own = self.variant(pack).map_or(0, variant_bytes);
        own + pack
            .requires
            .iter()
            .map(|id| self.missing_bytes(state, id, seen))
            .sum::<u64>()
    }

    fn state_of(&self, state: &State, pack: &PackDefinition) -> Option<PackState> {
        let variant = self.variant(pack);
        let installed = state.installed.get(&pack.id);
        // A plan member that finished while the rest downloads reports installed.
        let active = state
            .active
            .as_ref()
            .filter(|active| active.plan.contains(&pack.id) && installed.is_none());
        let failure = state.failures.get(&pack.id);
        let status = if variant.is_none() {
            PackInstallStatus::Unsupported
        } else if active.is_some() {
            PackInstallStatus::Downloading
        } else if installed.is_some() {
            PackInstallStatus::Installed
        } else if failure.is_some() {
            PackInstallStatus::Failed
        } else {
            PackInstallStatus::NotInstalled
        };
        let total = match active {
            // While downloading, progress covers the whole plan.
            Some(active) => active.total_bytes,
            None if variant.is_some() => self.missing_bytes(state, &pack.id, &mut HashSet::new()),
            None => 0,
        };
        let mut value = json!({
            "id": pack.id,
            "kind": pack.kind,
            "title": pack.title,
            "description": pack.description,
            "license": pack.license,
            "source": pack.source,
            "version": pack.version,
            "requires": pack.requires,
            "status": status,
            "downloadBytes": variant.map_or(0, variant_bytes),
            "totalDownloadBytes": total,
        });
        if let Some(active) = active {
            value["receivedBytes"] = json!(active.received_bytes);
        }
        if let Some(installed) = installed.filter(|_| status == PackInstallStatus::Installed) {
            value["diskBytes"] = json!(installed.disk_bytes);
        }
        if let Some(failure) = failure.filter(|_| status == PackInstallStatus::Failed) {
            value["error"] = Value::from(failure.as_str());
        }
        if let Some(speech) = &pack.speech {
            value["voices"] = json!(speech.voices);
            value["defaultVoice"] = json!(speech.default_voice);
        }
        if let Some(transcription) = &pack.transcription {
            value["languages"] = json!(transcription.languages);
        }
        serde_json::from_value(value).ok()
    }

    /// Requirements first, then the pack; installed packs are skipped.
    fn plan<'a>(
        &'a self,
        state: &State,
        pack: &'a PackDefinition,
        trail: &mut Vec<String>,
        plan: &mut Vec<&'a PackDefinition>,
    ) -> Result<(), ServiceError> {
        if plan.iter().any(|other| other.id == pack.id) || state.installed.contains_key(&pack.id) {
            return Ok(());
        }
        if trail.contains(&pack.id) {
            return Err(ServiceError::internal(format!(
                "Pack requirements form a cycle at {}",
                pack.id
            )));
        }
        if self.variant(pack).is_none() {
            return Err(ServiceError::new(
                400,
                "PACK_UNSUPPORTED",
                format!(
                    "{} is not available for this platform ({}).",
                    pack.title, self.0.options.platform
                ),
            ));
        }
        trail.push(pack.id.clone());
        for required in &pack.requires {
            self.plan(state, self.definition(required)?, trail, plan)?;
        }
        trail.pop();
        plan.push(pack);
        Ok(())
    }

    fn publish_plan(&self, force: bool) {
        let states: Vec<_> = {
            let mut state = self.lock();
            let due = state
                .last_progress
                .is_none_or(|at| at.elapsed() >= self.0.options.progress_interval);
            if !force && !due {
                return;
            }
            state.last_progress = Some(Instant::now());
            let Some(active) = &state.active else {
                return;
            };
            active
                .plan
                .iter()
                .filter_map(|id| self.definition(id).ok())
                .filter_map(|pack| self.state_of(&state, pack))
                .collect()
        };
        for state in states {
            self.emit(state);
        }
    }

    /// Starts downloading a pack and its missing requirements; returns at once.
    pub fn install(&self, id: &str) -> Result<PackState, ServiceError> {
        let pack = self.definition(id)?;
        let (plan, cancel, done) = {
            let mut state = self.lock();
            let current = |state: &State| {
                self.state_of(state, pack)
                    .ok_or_else(|| ServiceError::internal("Invalid pack definition"))
            };
            if let Some(active) = &state.active {
                if active.plan.iter().any(|other| other == id) {
                    return current(&state);
                }
                return Err(busy(
                    "Another download is in progress. Wait for it to finish or cancel it.",
                )
                .retryable());
            }
            if state.installed.contains_key(id) {
                return current(&state);
            }
            let mut plan = Vec::new();
            self.plan(&state, pack, &mut Vec::new(), &mut plan)?;
            let total_bytes = plan
                .iter()
                .map(|pack| self.variant(pack).map_or(0, variant_bytes))
                .sum();
            let plan: Vec<String> = plan.iter().map(|pack| pack.id.clone()).collect();
            for id in &plan {
                state.failures.remove(id);
            }
            let cancel = CancellationToken::new();
            let (done, finished) = watch::channel(false);
            state.active = Some(Active {
                plan: plan.clone(),
                cancel: cancel.clone(),
                total_bytes,
                received_bytes: 0,
                done: finished,
            });
            (plan, cancel, done)
        };
        self.publish_plan(true);
        let service = self.clone();
        tokio::spawn(async move {
            service.run(&plan, &cancel).await;
            service.lock().active = None;
            for id in &plan {
                if let Ok(state) = service.get(id) {
                    service.emit(state);
                }
            }
            let _ = done.send(true);
        });
        self.get(id)
    }

    /// Aborts the running install this pack belongs to.
    pub fn cancel(&self, id: &str) -> Result<PackState, ServiceError> {
        self.definition(id)?;
        if let Some(active) = &self.lock().active
            && active.plan.iter().any(|other| other == id)
        {
            active.cancel.cancel();
        }
        self.get(id)
    }

    pub async fn remove(&self, id: &str) -> Result<PackState, ServiceError> {
        let pack = self.definition(id)?;
        {
            let state = self.lock();
            if let Some(active) = &state.active {
                if active.plan.iter().any(|other| other == id) {
                    return Err(busy("This pack is downloading. Cancel the download first."));
                }
                let needs = active
                    .plan
                    .iter()
                    .filter_map(|other| self.definition(other).ok())
                    .find(|other| other.requires.iter().any(|required| required == id));
                if let Some(other) = needs {
                    return Err(busy(format!(
                        "{} is downloading and needs {}. Cancel the download first.",
                        other.title, pack.title
                    )));
                }
            }
            let dependent = self.0.options.catalog.iter().find(|other| {
                other.requires.iter().any(|required| required == id)
                    && state.installed.contains_key(&other.id)
            });
            if let Some(dependent) = dependent {
                return Err(ServiceError::new(
                    409,
                    "PACK_REQUIRED",
                    format!(
                        "{} needs {}. Remove {} first.",
                        dependent.title, pack.title, dependent.title
                    ),
                ));
            }
        }
        if let Some(listener) = self.0.listener.get() {
            listener.before_remove(id).await?;
        }
        // Renaming first is all-or-nothing: Windows refuses to rename a folder with a
        // loaded library. The leftover is swept by the next scan.
        let root = &self.0.options.packs_path;
        let trash = root.join(format!("{STAGING_PREFIX}removed-{id}"));
        let renamed = match remove_tree(&trash).await {
            Ok(()) => tokio::fs::rename(root.join(id), &trash).await,
            Err(error) => Err(error),
        };
        if renamed.is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound) {
            return Err(ServiceError::new(
                409,
                "PACK_IN_USE",
                format!(
                    "{} is still in use and could not be removed. Restart Nerve and try again.",
                    pack.title
                ),
            )
            .retryable());
        }
        {
            let mut state = self.lock();
            state.installed.remove(id);
            state.failures.remove(id);
        }
        if let Err(error) = remove_tree(&trash).await {
            tracing::warn!("Pack folder cleanup failed: {error}");
        }
        let state = self.get(id)?;
        self.emit(state.clone());
        Ok(state)
    }

    /// Cancels a running install and waits for it to stop.
    pub async fn dispose(&self) {
        let done = self.lock().active.as_ref().map(|active| {
            active.cancel.cancel();
            active.done.clone()
        });
        if let Some(mut done) = done {
            let _ = done.wait_for(|done| *done).await;
        }
    }

    fn staging(&self, pack: &PackDefinition) -> PathBuf {
        self.0
            .options
            .packs_path
            .join(format!("{STAGING_PREFIX}{}-{}", pack.id, pack.version))
    }

    async fn run(&self, plan: &[String], cancel: &CancellationToken) {
        let mut failed = None;
        for id in plan {
            let Ok(pack) = self.definition(id) else {
                continue;
            };
            if let Err(message) = self.install_pack(pack, cancel).await {
                if !cancel.is_cancelled() {
                    tracing::warn!("Pack install of {id} failed: {message}");
                    failed = Some((pack, message));
                }
                break;
            }
        }
        if cancel.is_cancelled() {
            for pack in plan.iter().filter_map(|id| self.definition(id).ok()) {
                if let Err(error) = remove_tree(&self.staging(pack)).await {
                    tracing::warn!("Pack staging cleanup failed: {error}");
                }
            }
        }
        if let Some((pack, message)) = failed {
            let mut state = self.lock();
            for id in plan {
                if !state.installed.contains_key(id) {
                    let text = if *id == pack.id {
                        message.clone()
                    } else {
                        format!("{} could not be downloaded: {message}", pack.title)
                    };
                    state.failures.insert(id.clone(), text);
                }
            }
        }
    }

    async fn install_pack(
        &self,
        pack: &PackDefinition,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let text = |error: std::io::Error| match download::local_error(&error) {
            DownloadError::Local(message) => message.to_owned(),
            _ => error.to_string(),
        };
        let variant = self.variant(pack).ok_or("No build for this platform")?;
        let staging = self.staging(pack);
        tokio::fs::create_dir_all(&staging).await.map_err(text)?;
        let mut files = Vec::new();
        for file in &variant.files {
            if cancel.is_cancelled() {
                return Err("Cancelled".to_owned());
            }
            files.push(self.fetch_file(file, &staging, cancel).await?);
        }
        if cancel.is_cancelled() {
            return Err("Cancelled".to_owned());
        }
        let disk_bytes = files
            .iter()
            .filter_map(|file| file["size"].whole_u64())
            .sum();
        let manifest = json!({
            "id": pack.id,
            "version": pack.version,
            "platform": variant.platform,
            "installedAt": now_iso(),
            "files": files,
        });
        let manifest =
            nerve_compat::json::stringify_pretty(&manifest).map_err(|error| error.to_string())?;
        tokio::fs::write(staging.join(MANIFEST_FILE), format!("{manifest}\n"))
            .await
            .map_err(text)?;
        let root = self.0.options.packs_path.join(&pack.id);
        let target = root.join(&pack.version);
        tokio::fs::create_dir_all(&root).await.map_err(text)?;
        // Versions live in separate folders, so an install never renames over a
        // folder whose library may be loaded.
        remove_tree(&target).await.map_err(text)?;
        tokio::fs::rename(&staging, &target).await.map_err(text)?;
        for entry in names(&root).await.map_err(text)? {
            if entry != pack.version
                && let Err(error) = remove_tree(&root.join(&entry)).await
            {
                tracing::warn!("Old pack version {entry} could not be removed: {error}");
            }
        }
        let mut state = self.lock();
        state.installed.insert(
            pack.id.clone(),
            Installed {
                directory: target,
                disk_bytes,
            },
        );
        state.failures.remove(&pack.id);
        Ok(())
    }

    fn add_received(&self, bytes: u64) {
        if let Some(active) = &mut self.lock().active {
            active.received_bytes += bytes;
        }
        self.publish_plan(false);
    }

    /// Downloads, resuming a partial file, verifies and extracts one archive entry.
    /// Returns the manifest entry.
    async fn fetch_file(
        &self,
        file: &PackFile,
        staging: &Path,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        let final_path = staging.join(&file.path);
        if let Some(parent) = final_path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| error.to_string())?;
        }
        if file.extract.is_none() && download::file_size(&final_path).await > 0 {
            let (sha256, size) = hash_file(final_path.clone()).await?;
            if sha256 == file.sha256 {
                self.add_received(file.size);
                return Ok(json!({ "path": file.path, "sha256": sha256, "size": size }));
            }
        }
        let part = match file.extract {
            Some(_) => format!("{}.archive.part", file.path),
            None => format!("{}.part", file.path),
        };
        let part = staging.join(part);
        self.download_with_retries(file, &part, cancel).await?;
        let (sha256, size) = hash_file(part.clone()).await?;
        if size != file.size || sha256 != file.sha256 {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(format!(
                "Downloaded file {} failed verification (expected sha256 {}…, got {}…).",
                file.path,
                &file.sha256[..12.min(file.sha256.len())],
                &sha256[..12.min(sha256.len())],
            ));
        }
        if cancel.is_cancelled() {
            return Err("Cancelled".to_owned());
        }
        if let Some(extract) = &file.extract {
            let request = archive::ExtractEntry {
                archive: part.clone(),
                format: archive::Format::parse(extract.format.as_str())?,
                entry: extract.entry.clone(),
                destination: final_path.clone(),
                max_bytes: MAX_EXTRACTED_BYTES,
            };
            archive::extract(request, cancel).await?;
            let _ = tokio::fs::remove_file(&part).await;
        } else {
            tokio::fs::rename(&part, &final_path)
                .await
                .map_err(|error| error.to_string())?;
        }
        let (sha256, size) = hash_file(final_path).await?;
        Ok(json!({ "path": file.path, "sha256": sha256, "size": size }))
    }

    /// A dropped connection resumes from the partial file a few times. HTTP errors,
    /// local failures and cancellation are not retried.
    async fn download_with_retries(
        &self,
        file: &PackFile,
        path: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let received = || self.lock().active.as_ref().map_or(0, |a| a.received_bytes);
        let base = received();
        let options = &self.0.options;
        let mut attempt = 1;
        loop {
            // Each attempt recounts this file from what is on disk.
            if let Some(active) = &mut self.lock().active {
                active.received_bytes = base;
            }
            let result = download(
                &file.url,
                file.size,
                path,
                options.stall_timeout,
                cancel,
                &|bytes| self.add_received(bytes),
            )
            .await;
            let message = match result {
                Ok(()) => return Ok(()),
                Err(DownloadError::Cancelled) => return Err("Cancelled".to_owned()),
                Err(DownloadError::Http(status)) => {
                    return Err(format!("Download failed with HTTP {status}."));
                }
                Err(DownloadError::Local(message)) => return Err(message.to_owned()),
                Err(DownloadError::Interrupted(message)) => message,
            };
            if attempt >= options.download_attempts {
                return Err(message);
            }
            tracing::warn!(
                "Pack download of {} interrupted, resuming (attempt {attempt}): {message}",
                file.path
            );
            tokio::select! {
                () = cancel.cancelled() => return Err("Cancelled".to_owned()),
                () = tokio::time::sleep(options.retry_delay * attempt) => {}
            }
            attempt += 1;
        }
    }
}

impl PackFiles for Packs {
    fn catalog(&self) -> &[PackDefinition] {
        &self.0.options.catalog
    }

    fn status(&self, pack_id: &str) -> PackInstallStatus {
        self.get(pack_id)
            .map_or(PackInstallStatus::Unsupported, |state| state.status)
    }

    fn directory(&self, pack_id: &str) -> Option<PathBuf> {
        let state = self.lock();
        let installed = state.installed.get(pack_id)?;
        Some(installed.directory.clone())
    }

    fn runtime_library(&self, pack_id: &str) -> Option<PathBuf> {
        let directory = self.directory(pack_id)?;
        let pack = self.definition(pack_id).ok()?;
        Some(directory.join(self.variant(pack)?.library.as_ref()?))
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
