//! `secrets/vapid-keys.json`: the pair web-push wrote, base64url without padding.

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nerve_storage::files::{self, Durability, WriteOptions};
use serde::{Deserialize, Serialize};
use web_push_native::jwt_simple::algorithms::{ECDSAP256PublicKeyLike, ES256KeyPair};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    public_key: String,
    private_key: String,
}

pub struct VapidKeys {
    /// What a browser subscribes with.
    pub public_key: String,
    pub pair: ES256KeyPair,
}

fn from_stored(bytes: &[u8]) -> Option<VapidKeys> {
    let stored: Stored = serde_json::from_slice(bytes).ok()?;
    let secret = URL_SAFE_NO_PAD
        .decode(stored.private_key.trim_end_matches('='))
        .ok()?;
    Some(VapidKeys {
        public_key: stored.public_key,
        pair: ES256KeyPair::from_bytes(&secret).ok()?,
    })
}

/// Reads the pair, or makes one on first use. A damaged file is replaced: that
/// only drops subscriptions, which the apps make again when they open.
pub async fn load_or_create(path: &Path) -> std::io::Result<VapidKeys> {
    if let Ok(bytes) = tokio::fs::read(path).await
        && let Some(keys) = from_stored(&bytes)
    {
        return Ok(keys);
    }
    let pair = ES256KeyPair::generate();
    let point = pair.public_key().public_key().to_bytes_uncompressed();
    let stored = Stored {
        public_key: URL_SAFE_NO_PAD.encode(point),
        private_key: URL_SAFE_NO_PAD.encode(pair.to_bytes()),
    };
    let mut bytes = nerve_compat::json::stringify_pretty(&stored).map(String::into_bytes)?;
    bytes.push(b'\n');
    let options = WriteOptions {
        mode: Some(0o600),
        durability: Durability::Directory,
    };
    files::atomic_write(path, bytes, options).await?;
    Ok(VapidKeys {
        public_key: stored.public_key,
        pair,
    })
}
