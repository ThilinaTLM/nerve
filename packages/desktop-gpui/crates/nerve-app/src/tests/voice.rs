use super::*;

#[test]
fn resamples_length_and_values() {
    let input: Vec<f32> = (0..480).map(|i| i as f32 / 480.0).collect();
    let out = resample_linear(&input, 48_000, 16_000);
    assert_eq!(out.len(), 160);
    assert!((out[1] - input[3]).abs() < 1e-6);
    assert_eq!(resample_linear(&input, 16_000, 16_000), input);
}

#[test]
fn wav_header_and_clamping() {
    let wav = encode_wav(&[0.0, 1.0, -1.0, 2.0], 16_000);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 8);
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
    assert_eq!(wav.len(), 44 + 8);
    let pcm: Vec<i16> = wav[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(pcm, [0, 32767, -32768, 32767]);
}
