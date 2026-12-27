use super::*;

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    out
}

fn header() -> Vec<u8> {
    frame(1, br#"{"sampleRate":24000,"channels":1,"format":"s16le"}"#)
}

fn mark(start: u32, end: u32) -> Vec<u8> {
    frame(5, &[start.to_le_bytes(), end.to_le_bytes()].concat())
}

fn pcm(samples: &[i16]) -> Vec<u8> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    frame(2, &bytes)
}

/// Reads `body` in parts of `size` bytes.
fn read(text: &str, body: &[u8], size: usize) -> (Result<()>, Vec<SpeechChunk>, bool) {
    let mut out = Vec::new();
    let mut reader = ChunkReader::new(text);
    let mut result = Ok(());
    for part in body.chunks(size) {
        match reader.push(part, &mut |chunk| {
            out.push(chunk);
            ControlFlow::Continue(())
        }) {
            Ok(ControlFlow::Continue(())) => {}
            Ok(ControlFlow::Break(())) => break,
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    (result, out, reader.ended)
}

#[test]
fn chunks_do_not_depend_on_how_the_body_is_split() {
    // Marks count UTF-16 units: the emoji is two, "é" is one.
    let text = "Hé 😀. Then more.";
    let body = [
        header(),
        mark(0, 6),
        pcm(&[1, -2, i16::MIN]),
        mark(7, 17),
        pcm(&[4]),
        frame(4, &[]),
    ]
    .concat();
    for size in [1, 3, 7, body.len()] {
        let (result, chunks, ended) = read(text, &body, size);
        result.unwrap();
        assert!(ended);
        let spoken: Vec<_> = chunks
            .iter()
            .map(|c| &text[c.range.clone().unwrap()])
            .collect();
        assert_eq!(spoken, ["Hé 😀.", "Then more."]);
        assert_eq!(chunks[0].samples, [1, -2, i16::MIN]);
        assert_eq!(chunks[0].sample_rate, 24000);
    }
}

#[test]
fn marks_count_from_the_trimmed_text() {
    let text = "  Hi.";
    let body = [header(), mark(0, 3), pcm(&[0])].concat();
    let (_, chunks, ended) = read(text, &body, 64);
    assert_eq!(&text[chunks[0].range.clone().unwrap()], "Hi.");
    assert!(!ended);
}

#[test]
fn an_error_frame_keeps_its_code() {
    let body = [
        header(),
        pcm(&[0]),
        frame(3, br#"{"code":"SPEECH_BUSY","message":"Busy."}"#),
    ]
    .concat();
    let (result, chunks, _) = read("Hi.", &body, 64);
    assert_eq!(chunks.len(), 1);
    let error = result.unwrap_err();
    assert_eq!(error.to_string(), "Busy.");
    let error = error.downcast_ref::<HttpError>().unwrap();
    assert_eq!(error.code.as_deref(), Some("SPEECH_BUSY"));
}

#[test]
fn malformed_frames_are_refused() {
    for body in [
        frame(9, &[]),
        frame(2, &[1]),
        frame(5, &[0; 4]),
        vec![2, 255, 255, 255, 255],
        pcm(&[1]),
    ] {
        assert!(read("Hi.", &body, 64).0.is_err());
    }
}

#[test]
fn a_break_stops_the_reading() {
    let body = [header(), pcm(&[1]), pcm(&[2])].concat();
    let mut seen = 0;
    let flow = ChunkReader::new("Hi.")
        .push(&body, &mut |_| {
            seen += 1;
            ControlFlow::Break(())
        })
        .unwrap();
    assert!(flow.is_break());
    assert_eq!(seen, 1);
}
