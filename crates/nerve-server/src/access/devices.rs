//! Paired devices in `secrets/devices.json`. Secrets exist only as SHA-256
//! hashes. A secret older than a day is rotated; the old one stays valid for a
//! minute, for requests already on their way.

use std::path::PathBuf;
use std::sync::Mutex;

use nerve_contracts::{
    Device, DeviceKind, DeviceMethod, DeviceView, DeviceViewStatus, PushSubscription,
};
use nerve_storage::files::{self, Durability, WriteOptions};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::clock::Clock;
use super::random::{self, RandomError};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const ABSOLUTE_LIFETIME_MS: i64 = 180 * DAY_MS;
const IDLE_LIFETIME_MS: i64 = 30 * DAY_MS;
const ROTATE_AFTER_MS: i64 = DAY_MS;
const PREVIOUS_GRACE_MS: i64 = 60_000;
/// `lastSeenAt` alone is written at most this often.
const FLUSH_INTERVAL_MS: i64 = 5 * 60_000;
const PREFIX: &str = "nd_";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    device: Device,
    /// SHA-256 of the current secret, in hex.
    secret_hash: String,
    #[serde(serialize_with = "number")]
    secret_issued_at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_until: Option<f64>,
    /// The public key of an app paired over iroh. Its credential works with this
    /// key only, and the credential of any other device never over iroh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    iroh_key: Option<String>,
    /// Stays on the server; never part of `device`.
    #[serde(skip_serializing_if = "Option::is_none")]
    push_subscription: Option<PushSubscription>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DevicesFile {
    version: f64,
    devices: Vec<Record>,
}

/// Whole milliseconds are written without a decimal point, as JavaScript does.
fn number<S: serde::Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_i64(*value as i64)
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Random(#[from] RandomError),
}

pub struct NewDevice<'a> {
    pub name: &'a str,
    pub kind: DeviceKind,
    pub method: DeviceMethod,
    pub ip: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub iroh_key: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Ok {
        device: Box<Device>,
        /// A new credential the client must adopt.
        rotated: Option<String>,
    },
    Malformed,
    Unknown,
    Expired,
}

struct Loaded {
    records: Vec<Record>,
    /// Since when `lastSeenAt` changes wait to be written.
    dirty_since: Option<i64>,
}

pub struct DeviceStore {
    path: PathBuf,
    now: Clock,
    state: Mutex<Loaded>,
    /// Held while a snapshot is written, so writes keep their order.
    writing: tokio::sync::Mutex<()>,
}

fn take_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn matches(stored: &str, secret: &str) -> bool {
    stored.as_bytes().ct_eq(hash(secret).as_bytes()).into()
}

fn parse_credential(credential: &str) -> Option<(&str, &str)> {
    let (id, secret) = credential.strip_prefix(PREFIX)?.split_once('.')?;
    let digits = id.strip_prefix("dev_")?;
    let valid = digits.len() == 16
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && secret.len() >= 20;
    valid.then_some((id, secret))
}

/// `false` once the absolute or idle lifetime ended.
fn is_active(device: &Device, now: i64) -> bool {
    (now as f64) < device.expires_at && now as f64 - device.last_seen_at < IDLE_LIFETIME_MS as f64
}

impl DeviceStore {
    /// Reads the file. A missing one is empty; a damaged one too, which revokes
    /// every device rather than blocking the start.
    pub async fn open(path: PathBuf, now: Clock) -> Result<Self, DeviceError> {
        let records = match tokio::fs::read(&path).await {
            Ok(bytes) => serde_json::from_slice::<DevicesFile>(&bytes)
                .ok()
                .filter(|file| file.version == 1.0)
                .map(|file| file.devices)
                .unwrap_or_else(|| {
                    tracing::warn!("devices.json is damaged; every device must pair again");
                    Vec::new()
                }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        Ok(DeviceStore {
            path,
            now,
            state: Mutex::new(Loaded {
                records,
                dirty_since: None,
            }),
            writing: tokio::sync::Mutex::new(()),
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, Loaded> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn persist(&self) -> Result<(), DeviceError> {
        let _writing = self.writing.lock().await;
        let text = {
            let mut state = self.state();
            state.dirty_since = None;
            let file = DevicesFile {
                version: 1.0,
                devices: state.records.clone(),
            };
            let mut text = nerve_compat::json::stringify_pretty(&file)?;
            text.push('\n');
            text
        };
        let options = WriteOptions {
            mode: Some(0o600),
            durability: Durability::Directory,
        };
        files::atomic_write(&self.path, text.into_bytes(), options).await?;
        Ok(())
    }

    /// Writes pending `lastSeenAt` changes, at shutdown.
    pub async fn flush(&self) -> Result<(), DeviceError> {
        if self.state().dirty_since.is_some() {
            self.persist().await?;
        }
        let _written = self.writing.lock().await;
        Ok(())
    }

    /// The new device and its credential.
    pub async fn create(&self, new: NewDevice<'_>) -> Result<(Device, String), DeviceError> {
        let now = (self.now)();
        let id = format!("dev_{}", random::hex::<8>()?);
        let secret = random::secret()?;
        let device = Device {
            id: id.clone(),
            name: take_chars(new.name, 80),
            kind: new.kind,
            created_at: now as f64,
            last_seen_at: now as f64,
            last_seen_ip: new.ip.map(str::to_owned),
            user_agent: new.user_agent.map(|agent| take_chars(agent, 200)),
            method: new.method,
            expires_at: (now + ABSOLUTE_LIFETIME_MS) as f64,
        };
        self.state().records.push(Record {
            device: device.clone(),
            secret_hash: hash(&secret),
            secret_issued_at: now as f64,
            previous_hash: None,
            previous_until: None,
            iroh_key: new.iroh_key.map(str::to_owned),
            push_subscription: None,
        });
        self.persist().await?;
        Ok((device, format!("{PREFIX}{id}.{secret}")))
    }

    /// Verifies a credential, applies the lifetimes and rotates an old secret.
    pub async fn authenticate(
        &self,
        credential: &str,
        ip: Option<&str>,
        user_agent: Option<&str>,
        iroh_key: Option<&str>,
        allow_rotation: bool,
    ) -> Result<Verdict, DeviceError> {
        let Some((id, secret)) = parse_credential(credential) else {
            return Ok(Verdict::Malformed);
        };
        let now = (self.now)();
        let (device, rotated, persist) = {
            let mut state = self.state();
            let Some(record) = state.records.iter_mut().find(|r| r.device.id == id) else {
                return Ok(Verdict::Unknown);
            };
            let current = matches(&record.secret_hash, secret);
            let previous = !current
                && record
                    .previous_until
                    .is_some_and(|until| until > now as f64)
                && record
                    .previous_hash
                    .as_deref()
                    .is_some_and(|hash| matches(hash, secret));
            if (!current && !previous) || record.iroh_key.as_deref() != iroh_key {
                return Ok(Verdict::Unknown);
            }
            if !is_active(&record.device, now) {
                return Ok(Verdict::Expired);
            }
            record.device.last_seen_at = now as f64;
            if let Some(ip) = ip.filter(|ip| !ip.is_empty()) {
                record.device.last_seen_ip = Some(ip.to_owned());
            }
            if let Some(agent) = user_agent.filter(|agent| !agent.is_empty()) {
                record.device.user_agent = Some(take_chars(agent, 200));
            }
            let mut rotated = None;
            if current
                && allow_rotation
                && now as f64 - record.secret_issued_at > ROTATE_AFTER_MS as f64
            {
                let secret = random::secret()?;
                record.previous_hash =
                    Some(std::mem::replace(&mut record.secret_hash, hash(&secret)));
                record.previous_until = Some((now + PREVIOUS_GRACE_MS) as f64);
                record.secret_issued_at = now as f64;
                rotated = Some(format!("{PREFIX}{id}.{secret}"));
            } else if record
                .previous_until
                .is_some_and(|until| until <= now as f64)
            {
                record.previous_hash = None;
                record.previous_until = None;
            }
            let device = record.device.clone();
            let since = *state.dirty_since.get_or_insert(now);
            let persist = rotated.is_some() || now - since >= FLUSH_INTERVAL_MS;
            (device, rotated, persist)
        };
        if persist {
            // A new secret must be on disk before the client learns it.
            let written = self.persist().await;
            if rotated.is_some() {
                written?;
            } else if let Err(error) = written {
                tracing::warn!(%error, "could not write devices.json");
            }
        }
        Ok(Verdict::Ok {
            device: Box::new(device),
            rotated,
        })
    }

    pub fn get(&self, id: &str) -> Option<Device> {
        self.state()
            .records
            .iter()
            .find(|r| r.device.id == id)
            .map(|r| r.device.clone())
    }

    /// Most recently seen first. Expired devices stay listed until dismissed.
    pub fn list(&self, current: Option<&str>) -> Vec<DeviceView> {
        let now = (self.now)();
        let mut views: Vec<DeviceView> = self
            .state()
            .records
            .iter()
            .map(|Record { device, .. }| DeviceView {
                id: device.id.clone(),
                name: device.name.clone(),
                kind: device.kind,
                created_at: device.created_at,
                last_seen_at: device.last_seen_at,
                last_seen_ip: device.last_seen_ip.clone(),
                user_agent: device.user_agent.clone(),
                method: device.method,
                expires_at: device.expires_at,
                status: if is_active(device, now) {
                    DeviceViewStatus::Active
                } else {
                    DeviceViewStatus::Expired
                },
                idle_expires_at: device.last_seen_at + IDLE_LIFETIME_MS as f64,
                current: current == Some(device.id.as_str()),
            })
            .collect();
        views.sort_by(|a, b| b.last_seen_at.total_cmp(&a.last_seen_at));
        views
    }

    /// Whether an app with this key is paired and its access has not expired.
    pub fn knows_iroh_key(&self, key: &str) -> bool {
        let now = (self.now)();
        let state = self.state();
        let mut records = state.records.iter();
        records.any(|r| r.iroh_key.as_deref() == Some(key) && is_active(&r.device, now))
    }

    pub fn active_count(&self) -> usize {
        let now = (self.now)();
        self.state()
            .records
            .iter()
            .filter(|r| is_active(&r.device, now))
            .count()
    }

    pub async fn rename(&self, id: &str, name: &str) -> Result<Option<Device>, DeviceError> {
        let renamed = {
            let mut state = self.state();
            let record = state.records.iter_mut().find(|r| r.device.id == id);
            record.map(|record| {
                record.device.name = take_chars(name, 80);
                record.device.clone()
            })
        };
        if renamed.is_some() {
            self.persist().await?;
        }
        Ok(renamed)
    }

    pub async fn revoke(&self, id: &str) -> Result<Option<Device>, DeviceError> {
        let removed = {
            let mut state = self.state();
            let index = state.records.iter().position(|r| r.device.id == id);
            index.map(|index| state.records.remove(index).device)
        };
        if removed.is_some() {
            self.persist().await?;
        }
        Ok(removed)
    }

    pub async fn revoke_all(&self, keep: Option<&str>) -> Result<Vec<Device>, DeviceError> {
        let removed: Vec<Device> = {
            let mut state = self.state();
            let (kept, removed): (Vec<_>, Vec<_>) = std::mem::take(&mut state.records)
                .into_iter()
                .partition(|r| keep == Some(r.device.id.as_str()));
            state.records = kept;
            removed.into_iter().map(|r| r.device).collect()
        };
        if !removed.is_empty() {
            self.persist().await?;
        }
        Ok(removed)
    }

    /// Replaces or removes the push subscription. `false` for an unknown device.
    pub async fn set_push_subscription(
        &self,
        id: &str,
        subscription: Option<PushSubscription>,
    ) -> Result<bool, DeviceError> {
        let changed = {
            let mut state = self.state();
            match state.records.iter_mut().find(|r| r.device.id == id) {
                Some(record) => {
                    let changed = record.push_subscription != subscription;
                    record.push_subscription = subscription;
                    changed.then_some(true)
                }
                None => Some(false),
            }
        };
        match changed {
            Some(true) => self.persist().await.map(|()| true),
            Some(false) => Ok(false),
            None => Ok(true),
        }
    }

    pub fn push_subscription(&self, id: &str) -> Option<PushSubscription> {
        self.state()
            .records
            .iter()
            .find(|r| r.device.id == id)
            .and_then(|r| r.push_subscription.clone())
    }

    /// Subscriptions of the devices whose credentials still work.
    pub fn subscribed(&self) -> Vec<(String, PushSubscription)> {
        let now = (self.now)();
        self.state()
            .records
            .iter()
            .filter(|r| is_active(&r.device, now))
            .filter_map(|r| Some((r.device.id.clone(), r.push_subscription.clone()?)))
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/devices.rs"]
mod tests;
