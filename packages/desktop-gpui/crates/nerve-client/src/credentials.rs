//! Account secrets and sign-in flows: the `/api/auth` routes. A secret leaves
//! the client only as an envelope encrypted with the daemon's public key, as
//! the web app's `encryptApiKey` builds it.

use aes_gcm::aead::{Aead as _, AeadCore as _, KeyInit as _, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nerve_contracts::{CredentialKey, EncryptedSecretEnvelope};
use rsa::pkcs8::DecodePublicKey as _;
use rsa::{Oaep, RsaPublicKey};

/// Encrypts one secret: a fresh AES key for the text, wrapped with the
/// daemon's RSA key.
pub fn encrypt_secret(key: &CredentialKey, secret: &str) -> Result<EncryptedSecretEnvelope> {
    let der = STANDARD
        .decode(key.public_key.as_str())
        .context("reading the credential key")?;
    let public = RsaPublicKey::from_public_key_der(&der).context("reading the credential key")?;
    let content_key = Aes256Gcm::generate_key(&mut OsRng);
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = Aes256Gcm::new(&content_key)
        .encrypt(Nonce::from_slice(&nonce), secret.as_bytes())
        .map_err(|_| anyhow!("could not encrypt the secret"))?;
    let encrypted_key = public
        .encrypt(&mut OsRng, Oaep::new::<sha2::Sha256>(), &content_key)
        .context("wrapping the content key")?;
    serde_json::from_value(serde_json::json!({
        "keyId": key.key_id,
        "encryptedKey": STANDARD.encode(encrypted_key),
        "iv": STANDARD.encode(nonce),
        "ciphertext": STANDARD.encode(ciphertext),
    }))
    .context("building the secret envelope")
}

#[cfg(test)]
#[path = "tests/credentials.rs"]
mod tests;
