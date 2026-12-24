use super::engine::LoadOptions;
use super::*;
use std::path::PathBuf;
use std::time::Instant;

fn rss_peak_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .map_or(0, |kb| kb / 1024)
}

fn read_wav(path: &str) -> Vec<i16> {
    let bytes = std::fs::read(path).expect("wav");
    let data = bytes
        .windows(4)
        .position(|w| w == b"data")
        .expect("data chunk")
        + 8;
    bytes[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

/// Opt-in: NERVE_PARAKEET_E2E_DIR (pack folder with encoder-model.int8.onnx,
/// decoder_joint-model.int8.onnx, nemo80.onnx|nemo128.onnx, vocab.txt),
/// NERVE_PARAKEET_E2E_RUNTIME (libonnxruntime), NERVE_PARAKEET_E2E_WAV (16 kHz mono
/// PCM16 WAV, comma separated) and optionally NERVE_PARAKEET_E2E_EXPECT (lowercase
/// text that the first clip must contain). Prints load time, RTF and peak RSS.
#[test]
fn real_pack_transcribes_a_clip() {
    let (Ok(dir), Ok(runtime), Ok(wavs)) = (
        std::env::var("NERVE_PARAKEET_E2E_DIR"),
        std::env::var("NERVE_PARAKEET_E2E_RUNTIME"),
        std::env::var("NERVE_PARAKEET_E2E_WAV"),
    ) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let preprocessor = ["nemo128.onnx", "nemo80.onnx"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
        .expect("preprocessor");
    let options = LoadOptions {
        runtime_library: PathBuf::from(runtime),
        encoder: dir.join("encoder-model.int8.onnx"),
        decoder_joint: dir.join("decoder_joint-model.int8.onnx"),
        preprocessor,
        vocab: dir.join("vocab.txt"),
        threads: crate::core::onnx::default_threads(),
    };
    let started = Instant::now();
    let shared = Shared::load(&options, &AtomicBool::new(false)).expect("load");
    println!(
        "load {:.2}s, rss peak {} MB",
        started.elapsed().as_secs_f64(),
        rss_peak_mb()
    );
    for (i, wav) in wavs.split(',').enumerate() {
        let samples = read_wav(wav);
        let seconds = samples.len() as f64 / 16_000.0;
        let started = Instant::now();
        let text = shared
            .transcribe(&samples, &AtomicBool::new(false))
            .expect("transcribe");
        let took = started.elapsed().as_secs_f64();
        println!(
            "{wav}: {seconds:.1}s audio, {took:.2}s, RTF {:.3}, rss peak {} MB\n{text}",
            took / seconds,
            rss_peak_mb()
        );
        if i == 0
            && let Ok(expect) = std::env::var("NERVE_PARAKEET_E2E_EXPECT")
        {
            assert!(text.to_lowercase().contains(&expect), "got: {text}");
        }
    }
}
