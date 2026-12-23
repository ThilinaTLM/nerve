use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use rsa::pkcs8::EncodePublicKey as _;
use rsa::{Oaep, RsaPrivateKey};

use super::*;

/// The daemon's side of the envelope (`CredentialKeyService.decryptEnvelope`).
#[test]
fn the_daemon_can_open_an_envelope_and_the_secret_is_not_in_it() {
    let private = RsaPrivateKey::new(&mut OsRng, 2048).expect("a key");
    let public = private
        .to_public_key()
        .to_public_key_der()
        .expect("a public key");
    let key: CredentialKey = serde_json::from_value(serde_json::json!({
        "keyId": "credkey_1",
        "algorithm": "RSA-OAEP-256+A256GCM",
        "publicKey": STANDARD.encode(public.as_bytes()),
    }))
    .expect("a credential key");

    let envelope = encrypt_secret(&key, "s3cret-value").expect("encrypted");
    let json = serde_json::to_string(&envelope).expect("json");
    assert!(!json.contains("s3cret-value"));
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    let field = |name: &str| {
        STANDARD
            .decode(value[name].as_str().expect("a string"))
            .expect("base64")
    };
    assert_eq!(value["keyId"], "credkey_1");
    let content_key = private
        .decrypt(Oaep::new::<sha2::Sha256>(), &field("encryptedKey"))
        .expect("the content key");
    let iv = field("iv");
    assert_eq!(iv.len(), 12);
    let plain = Aes256Gcm::new_from_slice(&content_key)
        .expect("a 256-bit key")
        .decrypt(Nonce::from_slice(&iv), field("ciphertext").as_slice())
        .expect("opened");
    assert_eq!(plain, b"s3cret-value");
}
