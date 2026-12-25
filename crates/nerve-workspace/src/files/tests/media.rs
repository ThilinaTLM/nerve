use tokio::io::AsyncReadExt;

use super::*;

#[test]
fn single_ranges_are_parsed_and_others_ignored() {
    let bytes = |start, end| RangeRequest::Bytes { start, end };
    let parse = |header| parse_byte_range(Some(header), 100);
    assert_eq!(parse("bytes=0-9"), bytes(0, 9));
    assert_eq!(parse("bytes=90-"), bytes(90, 99));
    assert_eq!(parse("bytes=-10"), bytes(90, 99));
    assert_eq!(parse("bytes=-500"), bytes(0, 99));
    assert_eq!(parse("bytes=50-500"), bytes(50, 99));
    assert_eq!(parse_byte_range(None, 100), RangeRequest::Full);
    for header in [
        "",
        "bytes=0-1,5-6",
        "bytes=-",
        "bytes=a-b",
        "items=0-1",
        "bytes=9-3",
    ] {
        assert_eq!(parse(header), RangeRequest::Full, "{header:?}");
    }
    assert_eq!(parse("bytes=100-"), RangeRequest::Unsatisfiable);
    assert_eq!(parse("bytes=-0"), RangeRequest::Unsatisfiable);
    assert_eq!(
        parse_byte_range(Some("bytes=0-"), 0),
        RangeRequest::Unsatisfiable
    );
}

fn header(response: &MediaResponse, name: &str) -> Option<String> {
    response
        .headers
        .iter()
        .find(|(held, _)| *held == name)
        .map(|(_, value)| value.clone())
}

async fn body(response: &MediaResponse) -> Vec<u8> {
    let mut bytes = Vec::new();
    let part = response.body.as_ref().unwrap();
    part.open()
        .await
        .unwrap()
        .read_to_end(&mut bytes)
        .await
        .unwrap();
    bytes
}

#[tokio::test]
async fn media_is_served_whole_partly_or_not_again() {
    let root = tempfile::tempdir().unwrap();
    let wav: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(root.path().join("tone.wav"), &wav).unwrap();
    std::fs::write(root.path().join("page.html"), "<h1>x</h1>").unwrap();
    std::fs::create_dir(root.path().join("dir.mp4")).unwrap();
    let get = |path: &'static str, range: Option<&'static str>, tag: Option<String>| {
        let directory = root.path().to_path_buf();
        async move { media_response(directory, path, range, tag.as_deref()).await }
    };

    let full = get("tone.wav", None, None).await.unwrap();
    assert_eq!(full.status, 200);
    for (name, value) in [
        ("content-type", "audio/wav"),
        ("accept-ranges", "bytes"),
        ("content-length", "1000"),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "private, no-cache"),
    ] {
        assert_eq!(header(&full, name).as_deref(), Some(value), "{name}");
    }
    assert_eq!(body(&full).await, wav);

    let part = get("tone.wav", Some("bytes=10-19"), None).await.unwrap();
    assert_eq!(part.status, 206);
    assert_eq!(
        header(&part, "content-range").as_deref(),
        Some("bytes 10-19/1000")
    );
    assert_eq!(header(&part, "content-length").as_deref(), Some("10"));
    assert_eq!(body(&part).await, &wav[10..20]);

    let beyond = get("tone.wav", Some("bytes=2000-"), None).await.unwrap();
    assert_eq!(beyond.status, 416);
    assert_eq!(
        header(&beyond, "content-range").as_deref(),
        Some("bytes */1000")
    );

    let cached = get("tone.wav", None, header(&full, "etag")).await.unwrap();
    assert_eq!(cached.status, 304);
    assert!(cached.body.is_none());

    for path in ["page.html", "dir.mp4", "missing.mp4"] {
        let error = get(path, None, None).await.unwrap_err();
        assert_eq!(error.status, 404, "{path}");
    }
}
