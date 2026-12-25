use super::*;

#[test]
fn keeps_the_head_and_a_rolling_tail() {
    let mut capture = Capture::new(4, 4);
    capture.push(OutputStream::Stdout, b"abc".to_vec());
    capture.push(OutputStream::Stderr, b"defg".to_vec());
    capture.push(OutputStream::Stdout, b"hijklm".to_vec());
    let snapshot = capture.snapshot();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    assert_eq!(
        text(&snapshot.combined),
        "abcd\n[5 output bytes omitted by process retention]\njklm"
    );
    assert_eq!(
        text(&snapshot.stdout),
        "abc\n[5 output bytes omitted by process retention]\njklm"
    );
    assert_eq!(text(&snapshot.stderr), "d");
}
