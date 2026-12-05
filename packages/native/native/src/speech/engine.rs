use super::phonemize::Phonemizer;
use super::tokens::{SOFT_CHUNK_TOKENS, chunk, encode};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const SAMPLE_RATE: u32 = 24_000;
pub(crate) const MAX_TEXT_CHARS: usize = 4_000;
/// Voice style tables kept in memory; the least recently used one is dropped.
const MAX_CACHED_VOICES: usize = 8;
const STYLE_DIM: usize = 256;
const MIN_SPEED: f32 = 0.25;
const MAX_SPEED: f32 = 4.0;

/// ONNX Runtime can be initialised once per process; later loads must use the same library.
static RUNTIME: Mutex<Option<(PathBuf, Environment)>> = Mutex::new(None);

pub(crate) struct LoadOptions {
    pub runtime_library: PathBuf,
    pub model: PathBuf,
    pub voices_dir: PathBuf,
    pub threads: usize,
}

pub struct Synthesis {
    pub sample_rate: u32,
    pub samples: Vec<i16>,
}

pub(crate) fn default_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    4.min(cores.div_ceil(2)).max(1)
}

fn init_runtime(library: &Path) -> Result<Environment, String> {
    let mut guard = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((path, env)) = guard.as_ref() {
        return if path == library {
            Ok(env.clone())
        } else {
            Err(format!(
                "ONNX Runtime is already loaded from {}; it cannot be switched to {} in this process",
                path.display(),
                library.display()
            ))
        };
    }
    let env = ort::init_from(library)
        .map_err(|e| format!("Cannot load ONNX Runtime from {}: {e}", library.display()))?
        .with_name("nerve-speech")
        .with_telemetry(false)
        .build()
        .map_err(|e| format!("Cannot initialise ONNX Runtime: {e}"))?;
    *guard = Some((library.to_path_buf(), env.clone()));
    Ok(env)
}

pub(crate) struct Engine {
    session: Session,
    voices_dir: PathBuf,
    voices: HashMap<String, Vec<f32>>,
    /// Cached voice ids, least recently used first.
    voice_order: Vec<String>,
    phonemizer: Phonemizer,
}

impl Engine {
    pub(crate) fn load(options: &LoadOptions, cancelled: &AtomicBool) -> Result<Self, String> {
        for (what, path) in [
            ("ONNX Runtime library", &options.runtime_library),
            ("model", &options.model),
        ] {
            if !path.is_absolute() || !path.is_file() {
                return Err(format!("The {what} file was not found: {}", path.display()));
            }
        }
        if !options.voices_dir.is_dir() {
            return Err(format!(
                "The voices folder was not found: {}",
                options.voices_dir.display()
            ));
        }
        let env = init_runtime(&options.runtime_library)?;
        if cancelled.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let build = || -> ort::Result<Session> {
            let mut builder = Session::builder(&env)?
                .with_intra_threads(options.threads.max(1))?
                .with_inter_threads(1)?
                .with_parallel_execution(false)?
                .with_memory_pattern(false)?;
            builder.commit_from_file(&options.model)
        };
        let session = build().map_err(|e| format!("Cannot load the speech model: {e}"))?;
        for name in ["input_ids", "style", "speed"] {
            if !session.inputs().iter().any(|i| i.name() == name) {
                return Err(format!("The speech model has no input named {name}"));
            }
        }
        if cancelled.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        Ok(Self {
            session,
            voices_dir: options.voices_dir.clone(),
            voices: HashMap::new(),
            voice_order: Vec::new(),
            phonemizer: Phonemizer::new(has_british_voice(&options.voices_dir)),
        })
    }

    fn voice(&mut self, id: &str) -> Result<&[f32], String> {
        if !valid_voice_id(id) {
            return Err(format!("Unknown voice: {id}"));
        }
        if self.voices.contains_key(id) {
            self.voice_order.retain(|v| v != id);
        } else {
            let path = self.voices_dir.join(format!("{id}.bin"));
            let bytes = std::fs::read(&path).map_err(|_| format!("Unknown voice: {id}"))?;
            let styles = parse_voice(&bytes).map_err(|e| format!("Voice {id} is damaged: {e}"))?;
            if self.voices.len() >= MAX_CACHED_VOICES && !self.voice_order.is_empty() {
                let oldest = self.voice_order.remove(0);
                self.voices.remove(&oldest);
            }
            self.voices.insert(id.to_string(), styles);
        }
        self.voice_order.push(id.to_string());
        Ok(&self.voices[id])
    }

    pub(crate) fn synthesize(
        &mut self,
        text: &str,
        voice: &str,
        speed: f32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Synthesis, String> {
        if text.chars().count() > MAX_TEXT_CHARS {
            return Err(format!("Text exceeds {MAX_TEXT_CHARS} characters"));
        }
        if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
            return Err("Speed must be between 0.25 and 4".into());
        }
        self.voice(voice)?;
        let british = voice.starts_with('b');
        let phonemes = self.phonemizer.phonemize(text, british)?;
        let mut samples: Vec<i16> = Vec::new();
        for piece in chunk(&phonemes, SOFT_CHUNK_TOKENS) {
            if cancelled() {
                return Err("cancelled".into());
            }
            let ids = encode(&piece);
            if ids.is_empty() {
                continue;
            }
            let styles = &self.voices[voice];
            let rows = styles.len() / STYLE_DIM;
            let row = ids.len().min(rows - 1);
            let style = styles[row * STYLE_DIM..(row + 1) * STYLE_DIM].to_vec();
            let mut input = Vec::with_capacity(ids.len() + 2);
            input.push(0);
            input.extend(ids);
            input.push(0);
            let shape = vec![1_i64, input.len() as i64];
            let inputs = ort::inputs![
                "input_ids" => Tensor::from_array((shape, input)).map_err(err)?,
                "style" => Tensor::from_array((vec![1_i64, STYLE_DIM as i64], style)).map_err(err)?,
                "speed" => Tensor::from_array((vec![1_i64], vec![speed])).map_err(err)?,
            ];
            let outputs = self.session.run(inputs).map_err(err)?;
            let (_, wave) = outputs[0].try_extract_tensor::<f32>().map_err(err)?;
            samples.extend(wave.iter().map(|s| to_i16(*s)));
        }
        Ok(Synthesis {
            sample_rate: SAMPLE_RATE,
            samples,
        })
    }
}

/// British voices are named `b*.bin`; only then is the British lexicon worth its memory.
fn has_british_voice(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with('b') && name.ends_with(".bin")
        })
    })
}

fn err(e: ort::Error) -> String {
    format!("Speech synthesis failed: {e}")
}

pub(super) fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

pub(super) fn valid_voice_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// onnx-community voice files: raw little-endian f32, shape [N, 1, 256].
pub(super) fn parse_voice(bytes: &[u8]) -> Result<Vec<f32>, &'static str> {
    let row_bytes = STYLE_DIM * 4;
    if bytes.is_empty() || !bytes.len().is_multiple_of(row_bytes) {
        return Err("unexpected size");
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

#[cfg(test)]
mod tests {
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
}
