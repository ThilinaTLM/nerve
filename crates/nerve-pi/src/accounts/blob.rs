//! What `account.credential` holds: `version(1) | iv(12) | tag(16) | ciphertext`, AES-256-GCM
//! under the master key with the account id as associated data, so a blob cannot be moved to
//! another row. Port of `domains/accounts/credential-blob.ts`.

use nerve_compat::{json as compat_json, text};
use nerve_storage::secrets::{MasterKey, open, seal};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const VERSION: u8 = 1;
const IV_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct BlobError(pub String);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialBlob {
    pub v: u8,
    /// Typed-in secrets by name.
    pub secrets: BTreeMap<String, String>,
    /// Provider state (tokens); opaque to the vault.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub state: Option<Value>,
    /// Short non-secret strings the provider reported about the account.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub identity: Option<BTreeMap<String, String>>,
    /// The last failure, as the user sees it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub granted_scopes: Option<Vec<String>>,
    /// Hash of the credential code that wrote this blob.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub code_hash: Option<String>,
}

impl CredentialBlob {
    pub fn new(secrets: BTreeMap<String, String>) -> CredentialBlob {
        CredentialBlob {
            v: VERSION,
            secrets,
            ..CredentialBlob::default()
        }
    }
}

fn failed(error: impl std::fmt::Display) -> BlobError {
    BlobError(error.to_string())
}

pub fn seal_credential(
    key: &MasterKey,
    account_id: &str,
    blob: &CredentialBlob,
) -> Result<Vec<u8>, BlobError> {
    let plaintext = compat_json::stringify(blob).map_err(failed)?;
    let sealed = seal(key, account_id.as_bytes(), plaintext.as_bytes()).map_err(failed)?;
    let mut bytes = vec![VERSION];
    bytes.extend(sealed.iv);
    bytes.extend(sealed.tag);
    bytes.extend(sealed.ciphertext);
    Ok(bytes)
}

/// Fails when the blob was sealed for another account or with another key, or was altered.
pub fn open_credential(
    key: &MasterKey,
    account_id: &str,
    sealed: &[u8],
) -> Result<CredentialBlob, BlobError> {
    if sealed.first() != Some(&VERSION) || sealed.len() < 1 + IV_BYTES + TAG_BYTES {
        return Err(BlobError("Unsupported account credential format.".into()));
    }
    let (iv, rest) = sealed[1..].split_at(IV_BYTES);
    let (tag, data) = rest.split_at(TAG_BYTES);
    let plaintext = open(key, account_id.as_bytes(), iv, tag, data).map_err(failed)?;
    let value = compat_json::parse(&text::decode_utf8(&plaintext)).map_err(failed)?;
    serde_json::from_value::<CredentialBlob>(value)
        .ok()
        .filter(|blob| blob.v == VERSION)
        .ok_or_else(|| BlobError("Invalid account credential.".into()))
}

#[cfg(test)]
#[path = "tests/blob.rs"]
mod tests;
