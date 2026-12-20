use super::is_opus;

#[test]
fn opus_is_found_by_extension_or_ogg_head() {
    assert!(is_opus("opus", b""));
    assert!(is_opus("weba", b""));
    let mut ogg = b"OggS\0\x02".to_vec();
    ogg.extend_from_slice(&[0; 20]);
    ogg.extend_from_slice(b"OpusHead\x01\x02");
    assert!(is_opus("ogg", &ogg));
    let vorbis = b"OggS\0\x02\0\0\0\0\0\0\0\0\x01vorbis";
    assert!(!is_opus("ogg", vorbis));
    assert!(!is_opus("mp3", b"ID3"));
}
