use super::*;

/// Encrypts as the UI does, with WebCrypto.
const CLIENT: &str = r#"
const [publicKey, secret] = process.argv.slice(1);
const { subtle } = crypto;
const rsa = await subtle.importKey("spki", Buffer.from(publicKey, "base64"),
  { name: "RSA-OAEP", hash: "SHA-256" }, false, ["encrypt"]);
const aes = await subtle.generateKey({ name: "AES-GCM", length: 256 }, true, ["encrypt"]);
const iv = crypto.getRandomValues(new Uint8Array(12));
const base64 = (bytes) => Buffer.from(bytes).toString("base64");
console.log(JSON.stringify({
  encryptedKey: base64(await subtle.encrypt({ name: "RSA-OAEP" }, rsa,
    await subtle.exportKey("raw", aes))),
  iv: base64(iv),
  ciphertext: base64(await subtle.encrypt({ name: "AES-GCM", iv }, aes,
    new TextEncoder().encode(secret))),
}));
"#;

fn seal(key: &CredentialKey, secret: &str) -> SecretEnvelope {
    let output = std::process::Command::new("node")
        .args([
            "--input-type=module",
            "-e",
            CLIENT,
            &key.public().public_key,
            secret,
        ])
        .output()
        .unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["keyId"] = key.public().key_id.clone().into();
    serde_json::from_value(value).unwrap()
}

#[test]
fn opens_what_webcrypto_seals_and_refuses_the_rest() {
    let key = CredentialKey::generate().unwrap();
    assert!(key.public().key_id.starts_with("credkey_"));
    assert_eq!(key.public().key_id.len(), "credkey_".len() + 26);
    let envelope = seal(&key, "sk-sécret");
    assert_eq!(key.decrypt(&envelope).unwrap(), "sk-sécret");
    assert_eq!(key.decrypt(&seal(&key, "")), Err(EnvelopeError::Decrypt));
    let mut altered = envelope.clone();
    altered.iv = base64::encode(&[0; 12]);
    assert_eq!(key.decrypt(&altered), Err(EnvelopeError::Decrypt));
    altered.key_id = "credkey_old".into();
    assert_eq!(key.decrypt(&altered), Err(EnvelopeError::Stale));
}
