use super::*;

/// Sealed by the released `sealCredential` for `acct-1` under the key `AA..` (32 bytes of 7).
const FROM_NODE: &str = r#"
const { createCipheriv } = require("node:crypto");
const key = Buffer.alloc(32, 7);
const iv = Buffer.alloc(12, 1);
const cipher = createCipheriv("aes-256-gcm", key, iv);
cipher.setAAD(Buffer.from("acct-1", "utf8"));
const data = Buffer.concat([cipher.update(JSON.stringify(
  { v: 1, secrets: { secret: "hunter2" }, state: { b: 1, a: 2 }, grantedScopes: ["x"] }), "utf8"),
  cipher.final()]);
process.stdout.write(Buffer.concat([Buffer.from([1]), iv, cipher.getAuthTag(), data]));
"#;

async fn key(byte: u8) -> (tempfile::TempDir, MasterKey) {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("secrets")).unwrap();
    let encoded = nerve_compat::base64::encode(&[byte; 32]);
    std::fs::write(home.path().join("secrets/master.key"), encoded).unwrap();
    let key = MasterKey::load(home.path()).await.unwrap();
    (home, key)
}

#[tokio::test]
async fn opens_what_the_reference_sealed_and_is_bound_to_the_account() {
    let (_home, seven) = key(7).await;
    let node = std::process::Command::new("node")
        .args(["-e", FROM_NODE])
        .output()
        .unwrap();
    let blob = open_credential(&seven, "acct-1", &node.stdout).unwrap();
    assert_eq!(blob.secrets["secret"], "hunter2");
    assert_eq!(blob.granted_scopes, Some(vec!["x".to_owned()]));
    assert!(open_credential(&seven, "acct-2", &node.stdout).is_err());
    let (_other, eight) = key(8).await;
    assert!(open_credential(&eight, "acct-1", &node.stdout).is_err());

    let sealed = seal_credential(&seven, "acct-1", &blob).unwrap();
    assert_ne!(sealed, seal_credential(&seven, "acct-1", &blob).unwrap());
    assert_eq!(open_credential(&seven, "acct-1", &sealed), Ok(blob));
    let mut altered = sealed.clone();
    *altered.last_mut().unwrap() ^= 1;
    assert!(open_credential(&seven, "acct-1", &altered).is_err());
    assert_eq!(
        open_credential(&seven, "acct-1", &[2; 40]).unwrap_err().0,
        "Unsupported account credential format."
    );
}
