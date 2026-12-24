use super::*;

#[test]
fn samples_are_clamped_and_scaled() {
    assert_eq!(to_i16(0.0), 0);
    assert_eq!(to_i16(1.0), 32767);
    assert_eq!(to_i16(-3.0), -32767);
    assert_eq!(to_i16(0.5), 16384);
}

#[test]
fn voice_ids_cannot_escape_the_voices_folder() {
    assert!(valid_voice_id("af_heart"));
    assert!(!valid_voice_id("../af_heart"));
    assert!(!valid_voice_id("a/b"));
    assert!(!valid_voice_id(""));
    assert!(!valid_voice_id("AF"));
}

#[test]
fn voice_files_must_hold_whole_style_rows() {
    assert!(parse_voice(&[0; 1024]).is_ok());
    assert_eq!(parse_voice(&[0; 1023]), Err("unexpected size"));
    assert!(parse_voice(&[]).is_err());
    let mut bytes = vec![0u8; 1024];
    bytes[..4].copy_from_slice(&1.5f32.to_le_bytes());
    assert_eq!(parse_voice(&bytes).unwrap()[0], 1.5);
}
