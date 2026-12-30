//! The four home documents, their health, reset and startup loading. Port of
//! `home-configuration.ts`; all of one home's saves share one queue.

pub mod application;
pub mod defaults;
pub mod merge;
pub mod resources;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use nerve_contracts::{
    DaemonConfig, PermissionOverlayDocument, ProvidersConfig, Settings, UiConfig,
};
use nerve_storage::files::{Durability, WriteOptions, atomic_write, with_path_lock};
use nerve_storage::paths::HomePaths;
use serde_json::{Value, json};

use crate::error::{ConfigError, Result};
use crate::fence::Counter;
use crate::schema;
use merge::merge_preserving_unknown;

/// One of the four documents, in the order they are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HomeDocument {
    Daemon,
    Ui,
    Permissions,
    Providers,
}

impl HomeDocument {
    pub const ALL: [Self; 4] = [Self::Daemon, Self::Ui, Self::Permissions, Self::Providers];

    pub fn id(self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::Ui => "ui",
            Self::Permissions => "permissions",
            Self::Providers => "providers",
        }
    }

    pub fn parse(id: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|document| document.id() == id)
            .ok_or_else(|| ConfigError::msg(format!("Not a Nerve configuration document: {id}")))
    }

    fn decode(self, value: &Value) -> std::result::Result<Value, schema::Issues> {
        match self {
            Self::Daemon => schema::normalize::<DaemonConfig>(&without_retired(value)),
            Self::Ui => schema::normalize::<UiConfig>(value),
            Self::Permissions => schema::normalize::<PermissionOverlayDocument>(value),
            Self::Providers => schema::normalize::<ProvidersConfig>(value),
        }
    }
}

/// The daemon document without the settings of earlier versions that no longer exist,
/// which its strict schema would refuse. The next save drops them from the file.
fn without_retired(value: &Value) -> Value {
    let mut value = value.clone();
    if let Some(document) = value.as_object_mut() {
        document.remove("diagnostics");
        if let Some(logging) = document.get_mut("logging").and_then(Value::as_object_mut) {
            logging.remove("level");
            logging.remove("maxBufferedLogs");
        }
        if let Some(network) = document.get_mut("network").and_then(Value::as_object_mut) {
            convert_remote_access(network);
        }
    }
    value
}

/// Up to 0.47 the Tailscale tunnel and the local network had switches of their own. Whoever
/// used one of them keeps it as the chosen method. A server that listens on the network for
/// another reason, such as a reverse proxy, stays as it is.
fn convert_remote_access(network: &mut serde_json::Map<String, Value>) {
    network.remove("iroh");
    let tunnel = network.remove("tunnel").unwrap_or_default();
    if network.contains_key("remoteAccess") {
        return;
    }
    let is_on = |key: &str| network.get(key) == Some(&Value::Bool(true));
    let tailscale = tunnel["enabled"] == true;
    let lan = !tailscale
        && is_on("allowRemote")
        && is_on("mobileHttps")
        && !network.contains_key("publicUrl")
        && matches!(
            network.get("host").and_then(Value::as_str),
            Some("0.0.0.0" | "::" | "127.0.0.1" | "localhost")
        );
    if !lan && !tunnel.is_object() {
        return;
    }
    let mut remote = json!({
        "enabled": tailscale || lan,
        "method": if tailscale { "tailscale" } else { "lan" },
    });
    if let Value::Object(mut tunnel) = tunnel {
        tunnel.remove("enabled");
        remote["tailscale"] = tunnel.into();
    }
    if lan {
        network.insert("host".into(), "127.0.0.1".into());
        network.insert("allowRemote".into(), false.into());
        network.insert("mobileHttps".into(), false.into());
    }
    network.insert("remoteAccess".into(), remote);
}

/// An invalid document; it reads as its default until it is reset or explicitly reloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub id: HomeDocument,
    pub path: PathBuf,
    pub reason: String,
}

/// The values of the four documents.
#[derive(Debug, Clone, PartialEq)]
pub struct UserDocuments(pub BTreeMap<HomeDocument, Value>);

impl UserDocuments {
    pub fn defaults() -> Self {
        Self(
            HomeDocument::ALL
                .into_iter()
                .map(|id| (id, defaults::USER_CONFIGURATION[id.id()].clone()))
                .collect(),
        )
    }

    pub fn get(&self, id: HomeDocument) -> &Value {
        &self.0[&id]
    }

    /// The runtime settings projected from the daemon and UI documents.
    pub fn settings(&self) -> Result<Settings> {
        let daemon = self.get(HomeDocument::Daemon);
        let ui = self.get(HomeDocument::Ui);
        let mut settings = defaults::SETTINGS.clone();
        settings["application"] = json!({
            "network": daemon["network"],
            "daemon": daemon["process"],
            "electron": daemon["electron"],
        });
        settings["ui"] = ui["appearance"].clone();
        for name in [
            "desktop",
            "notifications",
            "conversationTitles",
            "transcription",
            "speech",
        ] {
            settings[name] = ui[name].clone();
        }
        // Older homes do not have it and keep the default.
        if ui["checkIns"].is_object() {
            settings["checkIns"] = ui["checkIns"].clone();
        }
        settings["logging"] = daemon["logging"].clone();
        settings["permissions"] = json!({"exceptions": []});
        Ok(schema::decode(&settings)?)
    }

    /// These documents with `settings` applied; fields the settings do not know survive.
    pub fn with_settings(&self, settings: &Settings) -> Result<Self> {
        let parsed =
            serde_json::to_value(settings).map_err(|error| ConfigError::msg(error.to_string()))?;
        let application = &parsed["application"];
        let daemon = json!({
            "version": 1,
            "network": application["network"],
            "process": application["daemon"],
            "logging": parsed["logging"],
            "electron": application["electron"],
        });
        let mut ui = json!({
            "version": 1,
            "appearance": parsed["ui"],
            "desktop": parsed["desktop"],
            "notifications": parsed["notifications"],
            "conversationTitles": parsed["conversationTitles"],
            "transcription": parsed["transcription"],
            "speech": parsed["speech"],
        });
        if parsed["checkIns"].is_object() {
            ui["checkIns"] = parsed["checkIns"].clone();
        }
        let mut next = self.clone();
        for (id, value) in [(HomeDocument::Daemon, daemon), (HomeDocument::Ui, ui)] {
            let merged = merge_preserving_unknown(self.get(id), &value);
            next.0.insert(id, id.decode(&merged)?);
        }
        Ok(next)
    }
}

struct State {
    paths: HomePaths,
    invalid: Mutex<BTreeMap<HomeDocument, String>>,
    current: RwLock<UserDocuments>,
    /// Raised whenever the current documents change.
    generation: Counter,
}

/// The home documents of one home. Cloning shares them.
#[derive(Clone)]
pub struct HomeSettings {
    state: Arc<State>,
}

const MODE: u32 = 0o600;

async fn write_json(path: &Path, value: &Value) -> Result<()> {
    let mut text = nerve_compat::json::stringify_pretty(value)
        .map_err(|error| ConfigError::msg(error.to_string()))?;
    text.push('\n');
    let options = WriteOptions {
        mode: Some(MODE),
        durability: Durability::File,
    };
    atomic_write(path, text.into_bytes(), options).await?;
    Ok(())
}

/// Windows has no modes; errors are ignored.
async fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = std::fs::Permissions::from_mode(MODE);
        let _ = tokio::fs::set_permissions(path, permissions).await;
    }
    #[cfg(not(unix))]
    let _ = path;
}

impl HomeSettings {
    pub fn new(paths: HomePaths) -> Self {
        Self {
            state: Arc::new(State {
                paths,
                invalid: Mutex::default(),
                current: RwLock::new(UserDocuments::defaults()),
                generation: Counter::default(),
            }),
        }
    }

    pub fn path(&self, id: HomeDocument) -> &Path {
        let paths = &self.state.paths;
        match id {
            HomeDocument::Daemon => &paths.daemon_config,
            HomeDocument::Ui => &paths.ui_config,
            HomeDocument::Permissions => &paths.permissions_config,
            HomeDocument::Providers => &paths.providers_config,
        }
    }

    pub fn generation(&self) -> &Counter {
        &self.state.generation
    }

    /// The documents in force, from memory.
    pub fn current(&self) -> UserDocuments {
        self.state
            .current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_current(&self, documents: UserDocuments) {
        let mut current = self
            .state
            .current
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if *current != documents {
            *current = documents;
            self.state.generation.bump();
        }
    }

    fn invalid(&self) -> MutexGuard<'_, BTreeMap<HomeDocument, String>> {
        self.state
            .invalid
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_invalid(&self, id: HomeDocument) -> bool {
        self.invalid().contains_key(&id)
    }

    /// Runs `work` in the one queue of this home's settings, to its end even if the caller
    /// stops waiting. Provider edits and health resolution share it with saves.
    pub async fn serialize<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Result<T> {
        let mut key = self.state.paths.home.clone().into_os_string();
        key.push(".settings-mutations");
        tokio::spawn(with_path_lock(Path::new(&key), work))
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?
    }

    /// The decoded document, or why it cannot be used.
    async fn read(&self, id: HomeDocument) -> std::result::Result<Value, String> {
        let bytes = match tokio::fs::read(self.path(id)).await {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err("The file is missing".to_owned());
            }
            Err(error) => return Err(error.to_string()),
        };
        let text = nerve_compat::text::decode_utf8(&bytes);
        let value = nerve_compat::json::parse(&text).map_err(|error| error.to_string())?;
        id.decode(&value).map_err(|issues| match issues.0.first() {
            Some(issue) if issue.path.is_empty() => issue.message.clone(),
            Some(issue) => format!("{}: {}", issue.path.join("."), issue.message),
            None => "The file is invalid".to_owned(),
        })
    }

    /// Reads all four, so one failure does not hide another. A failing document stays on
    /// disk, reads as its default and is marked invalid.
    pub async fn read_all(&self) -> UserDocuments {
        let mut documents = UserDocuments::defaults();
        for id in HomeDocument::ALL {
            let result = self.read(id).await;
            let mut invalid = self.invalid();
            match result {
                Err(reason) => {
                    invalid.insert(id, reason);
                }
                Ok(value) if !invalid.contains_key(&id) => {
                    documents.0.insert(id, value);
                }
                Ok(_) => {}
            }
        }
        documents
    }

    /// Reads every document again; one that is marked invalid now reads as its default.
    pub async fn reread(&self) {
        let documents = self.read_all().await;
        self.set_current(documents);
    }

    /// The read before the listener binds: a current home reads its documents, any other
    /// takes the defaults. Creates and writes nothing.
    pub async fn initialize_settings(&self, current_home: bool) -> Result<Settings> {
        let documents = if current_home {
            self.read_all().await
        } else {
            UserDocuments::defaults()
        };
        let settings = documents.settings()?;
        self.set_current(documents);
        Ok(settings)
    }

    /// Rereads only the documents already marked invalid; a migration may have repaired them.
    pub async fn revalidate_after_migration(&self) {
        for id in HomeDocument::ALL {
            if self.is_invalid(id) {
                self.reload(id).await;
            }
        }
    }

    /// The load after the migration; a fresh home first gets the missing documents.
    pub async fn load(&self, fresh_home: bool) -> Result<UserDocuments> {
        if fresh_home {
            tokio::fs::create_dir_all(&self.state.paths.config).await?;
            for id in HomeDocument::ALL {
                let path = self.path(id);
                if !tokio::fs::try_exists(path).await? {
                    write_json(path, &defaults::USER_CONFIGURATION[id.id()]).await?;
                }
                restrict(path).await;
            }
        }
        let documents = self.read_all().await;
        self.set_current(documents.clone());
        Ok(documents)
    }

    /// Explicit reload: the only way a repaired file loses its invalid mark.
    pub async fn reload(&self, id: HomeDocument) {
        match self.read(id).await {
            Ok(value) => {
                self.invalid().remove(&id);
                let mut documents = self.current();
                documents.0.insert(id, value);
                self.set_current(documents);
            }
            Err(reason) => {
                self.invalid().insert(id, reason);
            }
        }
    }

    /// Never rewrites a byte.
    pub async fn health(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        for id in HomeDocument::ALL {
            let result = self.read(id).await;
            let mut invalid = self.invalid();
            if let Err(reason) = result {
                invalid.insert(id, reason);
            }
            if let Some(reason) = invalid.get(&id) {
                problems.push(Problem {
                    id,
                    path: self.path(id).to_path_buf(),
                    reason: reason.clone(),
                });
            }
        }
        problems
    }

    pub async fn assert_writable(&self, ids: &[HomeDocument]) -> Result<()> {
        let problems: Vec<String> = self
            .health()
            .await
            .into_iter()
            .filter(|problem| ids.contains(&problem.id))
            .map(|problem| format!("{}: {}", problem.id.id(), problem.reason))
            .collect();
        if problems.is_empty() {
            return Ok(());
        }
        Err(ConfigError::msg(format!(
            "Cannot save invalid settings: {}. Reset to defaults or fix the file and Reload first.",
            problems.join("; ")
        )))
    }

    /// Checks every touched document, then writes only changed ones. `permissions` is never
    /// written here. Call inside [`HomeSettings::serialize`].
    pub async fn write(
        &self,
        next: &UserDocuments,
        touched: &[HomeDocument],
    ) -> Result<UserDocuments> {
        let mut parsed = UserDocuments::defaults();
        for id in HomeDocument::ALL {
            parsed.0.insert(id, id.decode(next.get(id))?);
        }
        let current = self.read_all().await;
        self.assert_writable(touched).await?;
        let mut written = current.clone();
        for id in HomeDocument::ALL {
            if id == HomeDocument::Permissions
                || !touched.contains(&id)
                || current.get(id) == parsed.get(id)
            {
                continue;
            }
            write_json(self.path(id), parsed.get(id)).await?;
            restrict(self.path(id)).await;
            written.0.insert(id, parsed.get(id).clone());
            self.set_current(written.clone());
        }
        Ok(written)
    }

    /// Saves runtime settings into the daemon and UI documents.
    pub async fn save_settings(&self, settings: Settings) -> Result<UserDocuments> {
        let home = self.clone();
        self.serialize(async move {
            let next = home.read_all().await.with_settings(&settings)?;
            home.write(&next, &[HomeDocument::Daemon, HomeDocument::Ui])
                .await
        })
        .await
    }

    /// Applies a client's settings patch: top-level and `ui` keys replace, the
    /// `application` sections merge. Port of `applySettingsPatch`.
    pub async fn patch_settings(&self, patch: Value) -> Result<Settings> {
        let home = self.clone();
        self.serialize(async move {
            let current = home.read_all().await;
            let saved = serde_json::to_value(current.settings()?)
                .map_err(|error| ConfigError::msg(error.to_string()))?;
            let next = schema::decode::<Settings>(&patched(&saved, &patch))?;
            let documents = current.with_settings(&next)?;
            home.write(&documents, &[HomeDocument::Daemon, HomeDocument::Ui])
                .await?;
            Ok(next)
        })
        .await
    }

    /// `providers.json`, for the model catalog.
    pub async fn save_providers(&self, providers: Value) -> Result<()> {
        let home = self.clone();
        self.serialize(async move {
            let mut next = home.read_all().await;
            next.0.insert(HomeDocument::Providers, providers);
            home.write(&next, &[HomeDocument::Providers]).await?;
            Ok(())
        })
        .await
    }

    /// Replaces a still-invalid document with its default; the original is kept in
    /// quarantine.
    pub async fn reset(&self, id: HomeDocument) -> Result<()> {
        let home = self.clone();
        self.serialize(async move { home.reset_now(id).await })
            .await
    }

    async fn reset_now(&self, id: HomeDocument) -> Result<()> {
        let Some(problem) = self.health().await.into_iter().find(|p| p.id == id) else {
            return Err(ConfigError::msg(format!(
                "{} settings are no longer invalid. Reload first.",
                id.id()
            )));
        };
        let path = self.path(id).to_path_buf();
        let root = self.state.paths.home.join("quarantine").join("settings");
        create_private_dirs(&root, true).await?;
        let random = crate::ids::create_id("q");
        let hash = &crate::store::digest_bytes(random.as_bytes())[..12];
        let entry = root.join(format!("configuration-{}-{hash}", id.id()));
        create_private_dirs(&entry, false).await?;
        let payload = entry.join("payload");
        create_private_dirs(&payload, false).await?;
        let source = path.to_string_lossy();
        let now = nerve_compat::date::to_iso_string(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as i64),
        );
        write_json(
            &entry.join("reason.json"),
            &json!({
                "kind": "configuration",
                "id": source,
                "title": format!("{}.json", id.id()),
                "reason": problem.reason,
                "originalPath": source,
                "quarantinedAt": now.unwrap_or_default(),
            }),
        )
        .await?;
        if tokio::fs::try_exists(&path).await? {
            let target = payload.join(path.file_name().unwrap_or_default());
            if let Err(error) = tokio::fs::rename(&path, &target).await {
                if error.kind() != std::io::ErrorKind::CrossesDevices {
                    return Err(error.into());
                }
                tokio::fs::copy(&path, &target).await?;
                tokio::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&target)
                    .await?
                    .sync_all()
                    .await?;
                tokio::fs::remove_file(&path).await?;
            }
        }
        write_json(&path, &defaults::USER_CONFIGURATION[id.id()]).await?;
        self.invalid().remove(&id);
        let mut documents = self.current();
        documents
            .0
            .insert(id, defaults::USER_CONFIGURATION[id.id()].clone());
        self.set_current(documents);
        Ok(())
    }
}

async fn create_private_dirs(path: &Path, recursive: bool) -> Result<()> {
    let mut builder = tokio::fs::DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path).await?;
    Ok(())
}

fn overlay(base: &mut Value, patch: &Value) {
    let Some(patch) = patch.as_object() else {
        return;
    };
    if !base.is_object() {
        *base = Value::Object(serde_json::Map::new());
    }
    for (key, value) in patch {
        base[key.as_str()] = value.clone();
    }
}

fn patched(saved: &Value, patch: &Value) -> Value {
    let mut next = saved.clone();
    for (key, value) in patch.as_object().into_iter().flatten() {
        if key != "application" {
            next[key.as_str()] = value.clone();
        }
    }
    // Sections merge member by member over what is saved; other keys replace it.
    for key in [
        "ui",
        "desktop",
        "notifications",
        "transcription",
        "speech",
        "logging",
    ] {
        next[key] = saved[key].clone();
        overlay(&mut next[key], &patch[key]);
    }
    let events = &patch["notifications"]["events"];
    if events.is_object() {
        next["notifications"]["events"] = saved["notifications"]["events"].clone();
        overlay(&mut next["notifications"]["events"], events);
    }
    let application = &patch["application"];
    for key in ["diagnostics", "daemon", "electron"] {
        overlay(&mut next["application"][key], &application[key]);
    }
    for (key, value) in application.as_object().into_iter().flatten() {
        if !["network", "diagnostics", "daemon", "electron"].contains(&key.as_str()) {
            next["application"][key.as_str()] = value.clone();
        }
    }
    let network = &mut next["application"]["network"];
    let before = network.clone();
    overlay(network, &application["network"]);
    let changed = &application["network"]["remoteAccess"];
    if changed.is_object() {
        network["remoteAccess"] = merge_preserving_unknown(&before["remoteAccess"], changed);
    }
    // An empty string clears the saved public URL.
    if network["publicUrl"].as_str().is_none_or(str::is_empty)
        && let Some(network) = network.as_object_mut()
    {
        network.shift_remove("publicUrl");
    }
    next
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
