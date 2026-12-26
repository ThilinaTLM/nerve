//! `secrets/`: the master key, the encrypted credential store, and the sealing other areas
//! use with that key. Both formats are released and frozen.
//!
//! `master.key` is the base64 of 32 bytes. `credentials.enc` is
//! `{version:1, algorithm:"A256GCM", iv, tag, data}`: a JSON object of strings under
//! AES-256-GCM, without associated data. Only this module writes either file.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit};
use serde::Serialize;
use serde_json::Value;

use crate::files::{self, WriteOptions};
use crate::paths::HomePaths;

const IV_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("Invalid Nerve master key.")]
    MasterKey,
    #[error("Invalid encrypted credential envelope.")]
    Envelope,
    #[error("Invalid encrypted credential nonce or tag.")]
    NonceOrTag,
    /// The wrong key, other associated data, or altered bytes. Node's wording.
    #[error("Unsupported state or unable to authenticate data")]
    Authentication,
    #[error("Invalid encrypted credential payload.")]
    Payload,
    #[error("Invalid encrypted credential value.")]
    Value,
    #[error("Nerve encrypted credential storage is incomplete.")]
    Incomplete,
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// The key of the home (`secrets/master.key`). Account credentials are sealed with it too.
#[derive(Clone)]
pub struct MasterKey([u8; 32]);

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(..)")
    }
}

impl MasterKey {
    /// Reads the key, creating it on first use.
    pub async fn load_or_create(home: &Path) -> Result<MasterKey, SecretError> {
        let path = HomePaths::new(home).master_key;
        tokio::task::spawn_blocking(move || Self::load_or_create_now(&path))
            .await
            .map_err(io::Error::other)?
    }

    /// Reads the key of a home that must have one.
    pub async fn load(home: &Path) -> Result<MasterKey, SecretError> {
        let path = HomePaths::new(home).master_key;
        tokio::task::spawn_blocking(move || Self::read(&path))
            .await
            .map_err(io::Error::other)?
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The first creator wins, so every caller gets the key that is on disk.
    fn load_or_create_now(path: &Path) -> Result<MasterKey, SecretError> {
        if !files::path_exists(path)? {
            let mut key = [0_u8; 32];
            crate::random::fill(&mut key);
            let encoded = nerve_compat::base64::encode(&key);
            files::create_if_missing_now(path, encoded.as_bytes(), Some(0o600), Some(0o700))?;
        }
        Self::read(path)
    }

    fn read(path: &Path) -> Result<MasterKey, SecretError> {
        let bytes = fs::read(path)?;
        let text = nerve_compat::text::decode_utf8(&bytes);
        // Lenient, as `Buffer.from(.., "base64")`.
        let key = nerve_compat::base64::decode(nerve_compat::text::trim(&text));
        key.try_into()
            .map(MasterKey)
            .map_err(|_| SecretError::MasterKey)
    }
}

/// What [`seal`] returns. The released formats place the tag apart from or before the data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    pub iv: [u8; IV_BYTES],
    pub tag: [u8; TAG_BYTES],
    pub ciphertext: Vec<u8>,
}

/// AES-256-GCM with a random 12-byte iv.
pub fn seal(key: &MasterKey, associated: &[u8], plaintext: &[u8]) -> Result<Sealed, SecretError> {
    let mut iv = [0_u8; IV_BYTES];
    crate::random::fill(&mut iv);
    let mut ciphertext = plaintext.to_vec();
    let tag = Aes256Gcm::new(&key.0.into())
        .encrypt_inout_detached(&iv.into(), associated, ciphertext.as_mut_slice().into())
        .map_err(|_| SecretError::Authentication)?;
    Ok(Sealed {
        iv,
        tag: tag.into(),
        ciphertext,
    })
}

pub fn open(
    key: &MasterKey,
    associated: &[u8],
    iv: &[u8],
    tag: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, SecretError> {
    let iv: [u8; IV_BYTES] = iv.try_into().map_err(|_| SecretError::NonceOrTag)?;
    let tag: [u8; TAG_BYTES] = tag.try_into().map_err(|_| SecretError::NonceOrTag)?;
    let mut plaintext = ciphertext.to_vec();
    Aes256Gcm::new(&key.0.into())
        .decrypt_inout_detached(
            &iv.into(),
            associated,
            plaintext.as_mut_slice().into(),
            &tag.into(),
        )
        .map_err(|_| SecretError::Authentication)?;
    Ok(plaintext)
}

#[derive(Serialize)]
struct Envelope {
    version: u8,
    algorithm: &'static str,
    iv: String,
    tag: String,
    data: String,
}

type Values = BTreeMap<String, String>;

/// The names and values in `credentials.enc`. Changes are applied in call order, also between
/// clones and separate stores of one home in this process.
#[derive(Debug, Clone)]
pub struct SecretStore {
    paths: Arc<Paths>,
}

#[derive(Debug)]
struct Paths {
    key: PathBuf,
    store: PathBuf,
}

impl SecretStore {
    pub fn new(home: &Path) -> Self {
        let paths = HomePaths::new(home);
        SecretStore {
            paths: Arc::new(Paths {
                key: paths.master_key,
                store: paths.credentials,
            }),
        }
    }

    pub async fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        Ok(self.snapshot().await?.remove(name))
    }

    /// The names, in JavaScript's sort order.
    pub async fn list(&self) -> Result<Vec<String>, SecretError> {
        let mut names: Vec<String> = self.snapshot().await?.into_keys().collect();
        names.sort_by(|a, b| nerve_compat::order::compare_code_units(a, b));
        Ok(names)
    }

    /// Queued at the call.
    pub fn set(
        &self,
        name: &str,
        value: &str,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + 'static + use<> {
        let (name, value) = (name.to_owned(), value.to_owned());
        self.change(move |values| {
            values.insert(name, value);
        })
    }

    /// Queued at the call. Removing an absent name still rewrites the store.
    pub fn delete(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + 'static + use<> {
        let name = name.to_owned();
        self.change(move |values| {
            values.remove(&name);
        })
    }

    /// For a fresh home: creates the key and an empty store where they are missing.
    pub fn initialize(
        &self,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + 'static + use<> {
        let paths = Arc::clone(&self.paths);
        let turn = files::in_turn(&self.paths.store, move |_| {
            MasterKey::load_or_create_now(&paths.key)?;
            if !files::path_exists(&paths.store)? {
                write(&paths, &Values::new())?;
            }
            let _ = files::set_mode(&paths.store, 0o600);
            Ok(())
        });
        async move { turn.await? }
    }

    /// For an existing home: both files must be there and decrypt. A lost key is never
    /// papered over.
    pub fn validate(
        &self,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + 'static + use<> {
        let paths = Arc::clone(&self.paths);
        let turn = files::in_turn(&self.paths.store, move |_| {
            if !files::path_exists(&paths.key)? || !files::path_exists(&paths.store)? {
                return Err(SecretError::Incomplete);
            }
            read(&paths).map(drop)
        });
        async move { turn.await? }
    }

    /// Under the home lock, after `Home::prepare`: initialize an unfinished home, else
    /// validate.
    pub async fn initialize_or_validate(&self, unfinished: bool) -> Result<(), SecretError> {
        if unfinished {
            self.initialize().await
        } else {
            self.validate().await
        }
    }

    /// The store as it is now. Writes are atomic renames, so a read needs no queue.
    async fn snapshot(&self) -> Result<Values, SecretError> {
        let paths = Arc::clone(&self.paths);
        tokio::task::spawn_blocking(move || read(&paths))
            .await
            .map_err(io::Error::other)?
    }

    fn change<F: FnOnce(&mut Values) + Send + 'static>(
        &self,
        change: F,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + 'static + use<F> {
        let paths = Arc::clone(&self.paths);
        let turn = files::in_turn(&self.paths.store, move |_| {
            let mut values = read(&paths)?;
            change(&mut values);
            write(&paths, &values)
        });
        async move { turn.await? }
    }
}

/// A missing store is empty.
fn read(paths: &Paths) -> Result<Values, SecretError> {
    let bytes = match fs::read(&paths.store) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Values::new()),
        Err(error) => return Err(error.into()),
    };
    let envelope: Value = serde_json::from_str(&nerve_compat::text::decode_utf8(&bytes))?;
    let text = |key: &str| envelope.get(key).and_then(Value::as_str);
    let version = envelope.get("version").and_then(Value::as_f64);
    let (Some(iv), Some(tag), Some(data)) = (text("iv"), text("tag"), text("data")) else {
        return Err(SecretError::Envelope);
    };
    if version != Some(1.0) || text("algorithm") != Some("A256GCM") {
        return Err(SecretError::Envelope);
    }
    let key = MasterKey::load_or_create_now(&paths.key)?;
    let plaintext = open(
        &key,
        &[],
        &nerve_compat::base64::decode(iv),
        &nerve_compat::base64::decode(tag),
        &nerve_compat::base64::decode(data),
    )?;
    let value = nerve_compat::json::parse(&nerve_compat::text::decode_utf8(&plaintext))?;
    let Value::Object(object) = value else {
        return Err(SecretError::Payload);
    };
    object
        .into_iter()
        .map(|(name, value)| match value {
            Value::String(value) => Ok((name, value)),
            _ => Err(SecretError::Value),
        })
        .collect()
}

/// The caller holds the queue of the store.
fn write(paths: &Paths, values: &Values) -> Result<(), SecretError> {
    let key = MasterKey::load_or_create_now(&paths.key)?;
    let plaintext = nerve_compat::json::stringify(values)?;
    let sealed = seal(&key, &[], plaintext.as_bytes())?;
    let envelope = Envelope {
        version: 1,
        algorithm: "A256GCM",
        iv: nerve_compat::base64::encode(&sealed.iv),
        tag: nerve_compat::base64::encode(&sealed.tag),
        data: nerve_compat::base64::encode(&sealed.ciphertext),
    };
    let mut text = nerve_compat::json::stringify_pretty(&envelope)?;
    text.push('\n');
    files::replace_now(
        &paths.store,
        text.as_bytes(),
        WriteOptions::private(),
        0o700,
    )?;
    let _ = files::set_mode(&paths.store, 0o600);
    Ok(())
}

#[cfg(test)]
#[path = "tests/secrets.rs"]
mod tests;
