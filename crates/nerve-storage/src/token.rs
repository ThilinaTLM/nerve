//! The local API token, resolved before migrations so lifecycle requests authenticate
//! during an upgrade. Migrations never move it.

use std::fs;
use std::io;
use std::path::Path;

use crate::StorageError;
use crate::files::{self, WriteOptions, atomic_write, create_if_missing, path_exists};
use crate::home::{HomeInspection, inspect_home, is_fresh_home};
use crate::paths::HomePaths;

/// Creates the token of a fresh home. Any other home must have it: a new identity is never
/// minted silently. An unsupported home is left untouched.
pub async fn ensure_local_token(home: &Path) -> Result<String, StorageError> {
    let path = HomePaths::new(home).local_token;
    let inspection = inspect_home(home)?;
    if let HomeInspection::Unsupported { kind, reason } = inspection {
        return Err(StorageError::HomeUnsupported { kind, reason });
    }
    // An interrupted first start of an earlier version can leave an empty file.
    if path_exists(&path)? && read_token(&path)?.is_empty() && is_fresh_home(home)? {
        fs::remove_file(&path)?;
    }
    if !path_exists(&path)? {
        if matches!(inspection, HomeInspection::Current(_)) {
            return Err(StorageError::TokenMissing);
        }
        if let Some(secrets) = path.parent() {
            files::create_directories(secrets, Some(0o700))?;
        }
        let contents = format!("{}\n", generate()).into_bytes();
        create_if_missing(&path, contents, Some(0o600)).await?;
    }
    let _ = files::set_mode(&path, 0o600);
    let token = read_token(&path)?;
    if token.is_empty() {
        return Err(StorageError::TokenEmpty(path));
    }
    Ok(token)
}

/// Replaces the token. Other processes read the file again.
pub async fn rotate_local_token(home: &Path) -> Result<String, StorageError> {
    let path = HomePaths::new(home).local_token;
    let token = generate();
    if let Some(secrets) = path.parent() {
        files::create_directories(secrets, Some(0o700))?;
    }
    let contents = format!("{token}\n").into_bytes();
    atomic_write(&path, contents, WriteOptions::private()).await?;
    Ok(token)
}

fn generate() -> String {
    let mut bytes = [0_u8; 32];
    crate::random::fill(&mut bytes);
    format!("nt_{}", nerve_compat::base64::encode_url(&bytes))
}

fn read_token(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    let text = nerve_compat::text::decode_utf8(&bytes);
    Ok(nerve_compat::text::trim(&text).to_owned())
}

#[cfg(test)]
#[path = "tests/token.rs"]
mod tests;
