//! Port of `domains/auth/credential-key.service.ts`: an RSA-OAEP key pair in memory, new in
//! every process. A client encrypts the secret with a random AES-256-GCM key and wraps that
//! key, so the secret is not readable in request bodies and logs. It does not replace TLS.

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
use aws_lc_rs::rsa::{
    KeySize, OAEP_SHA256_MGF1SHA256, OaepPrivateDecryptingKey, PrivateDecryptingKey,
};
use nerve_compat::{base64, text};
use serde::{Deserialize, Serialize};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvelopeError {
    #[error("Credential key is stale. Refetch the public key and retry.")]
    Stale,
    #[error("Could not decrypt the credential envelope.")]
    Decrypt,
}

impl EnvelopeError {
    pub fn code(self) -> &'static str {
        match self {
            EnvelopeError::Stale => "CREDENTIAL_KEY_STALE",
            EnvelopeError::Decrypt => "CREDENTIAL_DECRYPT_FAILED",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicCredentialKey {
    pub key_id: String,
    pub algorithm: &'static str,
    /// SPKI DER, base64.
    pub public_key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretEnvelope {
    pub key_id: String,
    pub encrypted_key: String,
    pub iv: String,
    /// Ciphertext followed by the 16-byte tag, as WebCrypto writes it.
    pub ciphertext: String,
}

pub struct CredentialKey {
    public: PublicCredentialKey,
    private: OaepPrivateDecryptingKey,
}

/// `createId("credkey")`: a ULID after the prefix.
fn key_id() -> Option<String> {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    let mut random = [0u8; 16];
    aws_lc_rs::rand::fill(&mut random).ok()?;
    let mut id = String::from("credkey_");
    let time = (0..10).rev().map(|digit| (millis >> (digit * 5)) as usize);
    let tail = random.iter().map(|byte| usize::from(*byte));
    id.extend(
        time.chain(tail)
            .map(|value| char::from(ALPHABET[value % 32])),
    );
    Some(id)
}

impl CredentialKey {
    /// Takes a moment: a 2048-bit key pair is made.
    pub fn generate() -> Result<CredentialKey, String> {
        let failed = |_| "Could not create the credential key.".to_owned();
        let private = PrivateDecryptingKey::generate(KeySize::Rsa2048).map_err(failed)?;
        let der: PublicKeyX509Der = private.public_key().as_der().map_err(failed)?;
        let public = PublicCredentialKey {
            key_id: key_id().ok_or("Could not create the credential key.")?,
            algorithm: "RSA-OAEP-256+A256GCM",
            public_key: base64::encode(der.as_ref()),
        };
        let private = OaepPrivateDecryptingKey::new(private).map_err(failed)?;
        Ok(CredentialKey { public, private })
    }

    pub fn public(&self) -> &PublicCredentialKey {
        &self.public
    }

    pub fn decrypt(&self, envelope: &SecretEnvelope) -> Result<String, EnvelopeError> {
        if envelope.key_id != self.public.key_id {
            return Err(EnvelopeError::Stale);
        }
        let wrapped = base64::decode(&envelope.encrypted_key);
        let mut key = vec![0; self.private.min_output_size()];
        let key = self
            .private
            .decrypt(&OAEP_SHA256_MGF1SHA256, &wrapped, &mut key, None)
            .map_err(|_| EnvelopeError::Decrypt)?;
        let key = UnboundKey::new(&AES_256_GCM, key).map_err(|_| EnvelopeError::Decrypt)?;
        // The clients use 12-byte IVs.
        let nonce = Nonce::try_assume_unique_for_key(&base64::decode(&envelope.iv))
            .map_err(|_| EnvelopeError::Decrypt)?;
        let mut data = base64::decode(&envelope.ciphertext);
        let plaintext = LessSafeKey::new(key)
            .open_in_place(nonce, Aad::empty(), &mut data)
            .map_err(|_| EnvelopeError::Decrypt)?;
        if plaintext.is_empty() {
            return Err(EnvelopeError::Decrypt);
        }
        Ok(text::decode_utf8(plaintext).into_owned())
    }
}

#[cfg(test)]
#[path = "tests/envelope.rs"]
mod tests;
