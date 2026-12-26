use super::*;
use serde_json::json;

#[test]
fn hashes_and_hmacs_match_the_published_values() {
    let hex = |bytes: Vec<u8>| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let digest = hash(&json!("md5"), &json!("abc")).unwrap();
    assert_eq!(hex(digest), "900150983cd24fb0d6963f7d28e17f72");
    let mac = hmac(
        &json!("sha1"),
        &json!("Jefe"),
        &json!("what do ya want for nothing?"),
    );
    assert_eq!(
        hex(mac.unwrap()),
        "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
    );
}

#[test]
fn refuses_what_is_out_of_bounds() {
    let message = |result: Result<Vec<u8>, ExtensionError>| result.unwrap_err().message;
    assert_eq!(
        message(hash(&json!("sha3"), &json!(""))),
        "Unsupported hash algorithm. Use sha256, sha384, sha512, sha1, md5."
    );
    assert_eq!(
        message(random_bytes(&json!(0))),
        "length must be an integer from 1 to 1024."
    );
    let request = json!({ "algorithm": "RS256", "privateKey": "nope", "data": "x" });
    assert_eq!(
        message(sign(&request)),
        "privateKey is not a valid PEM private key."
    );
}

/// An Ed25519 key of RFC 8410.
#[test]
fn signs_with_a_key_of_the_right_type_only() {
    let pem = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEINTuctv5E1hK1bbY8fdp+K06/nwoy/HU++CXqI9EdVhC\n-----END PRIVATE KEY-----\n";
    let request = json!({ "algorithm": "EdDSA", "privateKey": pem, "data": "x" });
    assert_eq!(sign(&request).unwrap().len(), 64);
    let request = json!({ "algorithm": "ES256", "privateKey": pem, "data": "x" });
    assert_eq!(sign(&request).unwrap_err().message, "ES256 needs a EC key.");
}
