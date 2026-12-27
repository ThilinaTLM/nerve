use super::*;

#[test]
fn every_bundled_tone_decodes() {
    for (name, bytes) in TONES {
        assert!(decode(bytes).is_some(), "{name}");
    }
}
