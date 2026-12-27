//! Base64, URL encoding and file system error messages against Node.

mod common;

use common::{assert_none, golden};
#[cfg(target_os = "linux")]
use nerve_compat::fs_error;
use nerve_compat::{base64, url};
use serde::Deserialize;

type Pairs = Vec<(String, String)>;

#[derive(Deserialize)]
struct Encoding {
    decode: Vec<(String, Vec<u8>)>,
    encode: Vec<(Vec<u8>, String, String)>,
    uri: Vec<(String, String, String, Option<String>)>,
    params: Vec<(Pairs, String, String, Pairs)>,
}

#[test]
fn base64_and_urls() {
    let cases: Encoding = golden(include_str!("golden/encoding.golden"));
    let mut failures = Vec::new();
    for (text, expected) in cases.decode {
        let actual = base64::decode(&text);
        if actual != expected {
            failures.push(format!("decode {text:?}: {actual:?} != {expected:?}"));
        }
    }
    for (bytes, standard, safe) in cases.encode {
        let actual = (base64::encode(&bytes), base64::encode_url(&bytes));
        if actual != (standard, safe) {
            failures.push(format!("encode {bytes:?}: {actual:?}"));
        }
    }
    for (text, component, whole, decoded) in cases.uri {
        let actual = (
            url::encode_uri_component(&text),
            url::encode_uri(&text),
            url::decode_uri_component(&text),
        );
        if actual != (component.clone(), whole.clone(), decoded.clone()) {
            failures.push(format!(
                "{text:?}: {actual:?} != {:?}",
                (component, whole, decoded)
            ));
        }
    }
    for (pairs, serialized, query, parsed) in cases.params {
        let actual =
            url::serialize_search_params(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        if actual != serialized {
            failures.push(format!("params {pairs:?}: {actual} != {serialized}"));
        }
        let actual = url::parse_search_params(&query);
        if actual != parsed {
            failures.push(format!("query {query:?}: {actual:?} != {parsed:?}"));
        }
    }
    assert_none(failures);
}

#[cfg(target_os = "linux")]
#[test]
fn file_system_errors() {
    let node: Vec<(i32, String, String)> = golden(include_str!("golden/fs_error.golden"));
    for (name, text) in fs_error::CODES {
        let Some((errno, _, expected)) = node.iter().find(|(_, code, _)| code == name) else {
            panic!("Node has no {name}");
        };
        let error = std::io::Error::from_raw_os_error(*errno);
        assert_eq!(
            fs_error::node_error(&error),
            Some((*name, expected.as_str()))
        );
        assert_eq!(*text, expected);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn file_system_error_messages() {
    let error = |errno| std::io::Error::from_raw_os_error(errno);
    assert_eq!(
        fs_error::node_fs_error(&error(2), "open", Some("/x"), None),
        "ENOENT: no such file or directory, open '/x'"
    );
    assert_eq!(
        fs_error::node_fs_error(&error(18), "rename", Some("/a"), Some("/b")),
        "EXDEV: cross-device link not permitted, rename '/a' -> '/b'"
    );
    assert_eq!(
        fs_error::node_fs_error(&error(122), "write", None, None),
        "Unknown system error -122: Unknown system error -122, write"
    );
}
