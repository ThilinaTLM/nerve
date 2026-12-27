use super::*;

fn fixtures() -> Vec<Value> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/nerve-pi/sidecar/protocol/fixtures/encoded.json"
    );
    let text = std::fs::read_to_string(path).unwrap();
    nerve_compat::json::parse(&text)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn decodes_and_encodes_the_sidecar_bytes() {
    for fixture in fixtures() {
        let name = fixture["name"].as_str().unwrap();
        let bytes = nerve_compat::base64::decode(fixture["base64"].as_str().unwrap());
        let json = u32::from_be_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let (frame, binaries) = decode(&bytes[8..8 + json], &bytes[8 + json..]).unwrap();
        // A lone surrogate is read as U+FFFD, so that frame cannot be written back.
        if name == "image block" {
            let content = &frame["p"]["context"]["messages"][0]["content"];
            assert_eq!(content[0]["text"], "é \u{fffd}");
            assert_eq!(content[1]["data"], "aGVsbG8=");
            continue;
        }
        assert_eq!(encode(frame, &binaries).unwrap(), bytes, "{name}");
    }
}

#[test]
fn detaches_image_data_and_binaries_in_document_order() {
    let frame = json!({
        "k": "req",
        "p": {
            "content": [{ "type": "image", "data": "abc", "mimeType": "image/png" }],
            "audio": null,
            "arguments": { "data": "stays", "none": null },
        }
    });
    let audio = Binary::new(["p", "audio"], vec![0, 255]);
    let bytes = encode(frame.clone(), std::slice::from_ref(&audio)).unwrap();
    assert!(bytes.ends_with(b"abc\x00\xff"));
    let json = u32::from_be_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let (decoded, binaries) = decode(&bytes[8..8 + json], &bytes[8 + json..]).unwrap();
    assert_eq!(decoded, frame);
    assert_eq!(binaries, [audio]);
}

#[tokio::test]
async fn refuses_oversized_and_inconsistent_frames() {
    let mut header = Vec::new();
    header.extend_from_slice(&(MAX_FRAME_BYTES as u32).to_be_bytes());
    header.extend_from_slice(&1u32.to_be_bytes());
    assert!(matches!(
        read(&mut header.as_slice()).await,
        Err(FrameError::TooLarge)
    ));
    assert!(decode(br#"{"a":null,"att":[{"at":["a"],"len":3}]}"#, b"ab").is_err());
    assert!(decode(br#"{"a":null}"#, b"ab").is_err());
    assert!(read(&mut [].as_slice()).await.unwrap().is_none());
}
