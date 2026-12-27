//! The host side of `ctx.crypto`: hash, HMAC, random bytes and JWS-style signatures.
//! Port of `tools/src/extension-host/credential-crypto.ts`.

use super::error::ExtensionError;
use super::wire;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{self as sig, EcdsaKeyPair, Ed25519KeyPair, RsaKeyPair};
use hmac::{Hmac, KeyInit, Mac};
use nerve_compat::base64;
use serde_json::Value;
use sha2::{Digest, Sha256, Sha384, Sha512};

const HASH_ALGORITHMS: [&str; 5] = ["sha256", "sha384", "sha512", "sha1", "md5"];
const SIGN_ALGORITHMS: [&str; 8] = [
    "RS256", "RS384", "RS512", "PS256", "ES256", "ES384", "ES512", "EdDSA",
];

/// Largest input of `hash` and `hmac`; a request body is digested by the host, not passed in.
const MAX_HASH_BYTES: usize = 16 * 1024 * 1024;
const MAX_SIGN_BYTES: usize = 1024 * 1024;
const MAX_KEY_BYTES: usize = 16 * 1024;
const MAX_RANDOM_BYTES: u64 = 1024;

fn input(value: &Value, what: &str, limit: usize) -> Result<Vec<u8>, ExtensionError> {
    let data = match value.as_str() {
        Some(text) => Some(text.as_bytes().to_vec()),
        None => wire::as_bytes(value),
    };
    let data =
        data.ok_or_else(|| ExtensionError::bad(format!("{what} must be a string or bytes.")))?;
    if data.len() > limit {
        return Err(ExtensionError::bad(format!(
            "{what} is larger than {limit} bytes."
        )));
    }
    Ok(data)
}

pub fn hash_algorithm(value: &Value) -> Result<&'static str, ExtensionError> {
    HASH_ALGORITHMS
        .into_iter()
        .find(|known| value == known)
        .ok_or_else(|| {
            ExtensionError::bad(format!(
                "Unsupported hash algorithm. Use {}.",
                HASH_ALGORITHMS.join(", ")
            ))
        })
}

/// The digest of `data` under an algorithm that [`hash_algorithm`] accepted.
pub fn digest(algorithm: &str, data: &[u8]) -> Vec<u8> {
    match algorithm {
        "sha256" => Sha256::digest(data).to_vec(),
        "sha384" => Sha384::digest(data).to_vec(),
        "sha512" => Sha512::digest(data).to_vec(),
        "sha1" => sha1::Sha1::digest(data).to_vec(),
        _ => md5::Md5::digest(data).to_vec(),
    }
}

pub fn hash(algorithm: &Value, data: &Value) -> Result<Vec<u8>, ExtensionError> {
    let algorithm = hash_algorithm(algorithm)?;
    Ok(digest(algorithm, &input(data, "data", MAX_HASH_BYTES)?))
}

pub fn hmac(algorithm: &Value, key: &Value, data: &Value) -> Result<Vec<u8>, ExtensionError> {
    let algorithm = hash_algorithm(algorithm)?;
    let key = input(key, "key", MAX_KEY_BYTES)?;
    let data = input(data, "data", MAX_HASH_BYTES)?;
    macro_rules! mac {
        ($hash:ty) => {{
            let mut mac = <Hmac<$hash>>::new_from_slice(&key)
                .map_err(|error| ExtensionError::plain(error.to_string()))?;
            mac.update(&data);
            mac.finalize().into_bytes().to_vec()
        }};
    }
    Ok(match algorithm {
        "sha256" => mac!(Sha256),
        "sha384" => mac!(Sha384),
        "sha512" => mac!(Sha512),
        "sha1" => mac!(sha1::Sha1),
        _ => mac!(md5::Md5),
    })
}

pub fn random_bytes(length: &Value) -> Result<Vec<u8>, ExtensionError> {
    let length = length
        .as_f64()
        .filter(|n| n.fract() == 0.0 && *n >= 1.0 && *n <= MAX_RANDOM_BYTES as f64)
        .ok_or_else(|| {
            ExtensionError::bad(format!(
                "length must be an integer from 1 to {MAX_RANDOM_BYTES}."
            ))
        })?;
    let mut bytes = vec![0; length as usize];
    getrandom::fill(&mut bytes).map_err(|error| ExtensionError::plain(error.to_string()))?;
    Ok(bytes)
}

enum Key {
    Rsa(RsaKeyPair),
    /// The key pair and the curve's name in Node.
    Ec(EcdsaKeyPair, &'static str),
    Ed25519(Ed25519KeyPair),
}

/// The DER of the first PEM block that holds a private key, and its label.
fn pem_key(pem: &str) -> Option<(&str, Vec<u8>)> {
    let start = pem.find("-----BEGIN ")? + "-----BEGIN ".len();
    let label = &pem[start..start + pem[start..].find("-----")?];
    let body = &pem[start + label.len() + 5..];
    let body = &body[..body.find(&format!("-----END {label}-----"))?];
    let text: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    label
        .ends_with("PRIVATE KEY")
        .then(|| (label, base64::decode(&text)))
}

fn read_key(label: &str, der: &[u8]) -> Option<Key> {
    let rsa = match label {
        "RSA PRIVATE KEY" => RsaKeyPair::from_der(der),
        _ => RsaKeyPair::from_pkcs8(der),
    };
    if let Ok(key) = rsa {
        return Some(Key::Rsa(key));
    }
    for (algorithm, curve) in [
        (&sig::ECDSA_P256_SHA256_FIXED_SIGNING, "prime256v1"),
        (&sig::ECDSA_P384_SHA384_FIXED_SIGNING, "secp384r1"),
        (&sig::ECDSA_P521_SHA512_FIXED_SIGNING, "secp521r1"),
    ] {
        if let Ok(key) = EcdsaKeyPair::from_private_key_der(algorithm, der) {
            return Some(Key::Ec(key, curve));
        }
    }
    Ed25519KeyPair::from_pkcs8_maybe_unchecked(der)
        .ok()
        .map(Key::Ed25519)
}

/// `{ algorithm, privateKey, data }`.
pub fn sign(request: &Value) -> Result<Vec<u8>, ExtensionError> {
    let algorithm = SIGN_ALGORITHMS
        .into_iter()
        .find(|known| request["algorithm"] == *known)
        .ok_or_else(|| {
            ExtensionError::bad(format!(
                "Unsupported signature algorithm. Use {}.",
                SIGN_ALGORITHMS.join(", ")
            ))
        })?;
    let pem = request["privateKey"]
        .as_str()
        .filter(|pem| pem.len() <= MAX_KEY_BYTES)
        .ok_or_else(|| ExtensionError::bad("privateKey must be a PEM string."))?;
    let key = pem_key(pem)
        .and_then(|(label, der)| read_key(label, &der))
        .ok_or_else(|| ExtensionError::bad("privateKey is not a valid PEM private key."))?;
    let expected = match algorithm {
        "EdDSA" => "ED25519",
        name if name.starts_with("ES") => "EC",
        _ => "RSA",
    };
    let curve = match algorithm {
        "ES256" => "prime256v1",
        "ES384" => "secp384r1",
        _ => "secp521r1",
    };
    let wrong_type = || {
        ExtensionError::bad(match algorithm {
            "PS256" => "PS256 needs an RSA key.".to_owned(),
            _ => format!("{algorithm} needs a {expected} key."),
        })
    };
    match (expected, &key) {
        ("RSA", Key::Rsa(_)) | ("EC", Key::Ec(..)) | ("ED25519", Key::Ed25519(_)) => {}
        _ => return Err(wrong_type()),
    }
    if let Key::Ec(_, actual) = &key
        && *actual != curve
    {
        return Err(ExtensionError::bad(format!(
            "{algorithm} needs a {curve} key."
        )));
    }
    let data = input(&request["data"], "data", MAX_SIGN_BYTES)?;
    let failed = |_| ExtensionError::plain("Signing failed.");
    let random = SystemRandom::new();
    Ok(match key {
        Key::Rsa(key) => {
            let padding: &dyn sig::RsaEncoding = match algorithm {
                "RS256" => &sig::RSA_PKCS1_SHA256,
                "RS384" => &sig::RSA_PKCS1_SHA384,
                "RS512" => &sig::RSA_PKCS1_SHA512,
                _ => &sig::RSA_PSS_SHA256,
            };
            let mut signature = vec![0; key.public_modulus_len()];
            key.sign(padding, &random, &data, &mut signature)
                .map_err(failed)?;
            signature
        }
        Key::Ec(key, _) => key.sign(&random, &data).map_err(failed)?.as_ref().to_vec(),
        Key::Ed25519(key) => key.sign(&data).as_ref().to_vec(),
    })
}

#[cfg(test)]
#[path = "tests/crypto.rs"]
mod tests;
