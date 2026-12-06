use super::chunk::{SAMPLE_RATE, split};
use super::decode::{JointOutput, greedy};
use super::vocab::Vocab;
use crate::core::onnx::init_runtime;
use ort::session::Session;
use ort::value::Tensor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Longest clip the runner takes (the app records at most 8 minutes), plus a little tolerance.
pub(crate) const MAX_SECONDS: usize = 8 * 60 + 5;
/// Duration classes of the TDT joint (frame skips 0..=4); the joint's output is the token logits
/// followed by this many duration logits.
pub(crate) const DURATIONS: usize = 5;
/// Chunks shorter than this (100 ms) hold no speech worth encoding.
const MIN_CHUNK_SAMPLES: usize = SAMPLE_RATE / 10;

pub(crate) struct LoadOptions {
    pub runtime_library: PathBuf,
    pub encoder: PathBuf,
    pub decoder_joint: PathBuf,
    pub preprocessor: PathBuf,
    pub vocab: PathBuf,
    pub threads: usize,
}

/// Recurrent decoder state: the two `[layers, 1, hidden]` tensors of the prediction network.
#[derive(Clone)]
struct DecoderState {
    shape: Vec<i64>,
    first: Vec<f32>,
    second: Vec<f32>,
}

pub(crate) struct Engine {
    preprocessor: Session,
    encoder: Session,
    decoder_joint: Session,
    vocab: Vocab,
    state_shape: Vec<i64>,
}

fn mismatch(width: usize, vocab: usize) -> String {
    format!(
        "The decoder model and vocabulary do not match: the decoder outputs {width} values per step, expected {vocab} tokens plus {DURATIONS} durations"
    )
}

fn err(e: ort::Error) -> String {
    format!("Transcription failed: {e}")
}

fn session(
    env: &ort::environment::Environment,
    path: &PathBuf,
    threads: usize,
    what: &str,
) -> Result<Session, String> {
    let build = || -> ort::Result<Session> {
        let mut builder = Session::builder(env)?
            .with_intra_threads(threads)?
            .with_inter_threads(1)?
            .with_parallel_execution(false)?
            .with_memory_pattern(false)?;
        builder.commit_from_file(path)
    };
    build().map_err(|e| format!("Cannot load the {what} model: {e}"))
}

fn require(session: &Session, what: &str, inputs: &[&str], outputs: &[&str]) -> Result<(), String> {
    for name in inputs {
        if !session.inputs().iter().any(|i| i.name() == *name) {
            return Err(format!("The {what} model has no input named {name}"));
        }
    }
    for name in outputs {
        if !session.outputs().iter().any(|o| o.name() == *name) {
            return Err(format!("The {what} model has no output named {name}"));
        }
    }
    Ok(())
}

impl Engine {
    pub(crate) fn load(options: &LoadOptions, cancelled: &AtomicBool) -> Result<Self, String> {
        for (what, path) in [
            ("ONNX Runtime library", &options.runtime_library),
            ("encoder", &options.encoder),
            ("decoder", &options.decoder_joint),
            ("preprocessor", &options.preprocessor),
            ("vocabulary", &options.vocab),
        ] {
            if !path.is_absolute() || !path.is_file() {
                return Err(format!("The {what} file was not found: {}", path.display()));
            }
        }
        let vocab_text = std::fs::read_to_string(&options.vocab)
            .map_err(|e| format!("Cannot read the vocabulary: {e}"))?;
        let vocab = Vocab::parse(&vocab_text)?;
        let env = init_runtime(&options.runtime_library)?;
        let threads = options.threads.max(1);
        let stop = || cancelled.load(Ordering::Acquire);
        let preprocessor = session(&env, &options.preprocessor, threads, "preprocessor")?;
        require(
            &preprocessor,
            "preprocessor",
            &["waveforms", "waveforms_lens"],
            &["features", "features_lens"],
        )?;
        if stop() {
            return Err("cancelled".into());
        }
        let encoder = session(&env, &options.encoder, threads, "encoder")?;
        require(
            &encoder,
            "encoder",
            &["audio_signal", "length"],
            &["outputs", "encoded_lengths"],
        )?;
        if stop() {
            return Err("cancelled".into());
        }
        let decoder_joint = session(&env, &options.decoder_joint, threads, "decoder")?;
        require(
            &decoder_joint,
            "decoder",
            &[
                "encoder_outputs",
                "targets",
                "target_length",
                "input_states_1",
                "input_states_2",
            ],
            &["outputs", "output_states_1", "output_states_2"],
        )?;
        let state_shape = decoder_joint
            .inputs()
            .iter()
            .find(|i| i.name() == "input_states_1")
            .and_then(|i| i.dtype().tensor_shape().map(|s| s.to_vec()))
            .filter(|s| s.len() == 3)
            .map(|s| vec![s[0].max(1), 1, s[2].max(1)])
            .ok_or("The decoder model has unexpected state inputs")?;
        let width = vocab.len() + DURATIONS;
        let declared = decoder_joint
            .outputs()
            .iter()
            .find(|o| o.name() == "outputs")
            .and_then(|o| o.dtype().tensor_shape().and_then(|s| s.last().copied()))
            .filter(|w| *w > 0);
        if let Some(declared) = declared
            && declared as usize != width
        {
            return Err(mismatch(declared as usize, vocab.len()));
        }
        if stop() {
            return Err("cancelled".into());
        }
        Ok(Self {
            preprocessor,
            encoder,
            decoder_joint,
            vocab,
            state_shape,
        })
    }

    /// Transcribes 16 kHz mono PCM16. `cancelled` is checked between chunks and decode steps.
    pub(crate) fn transcribe(
        &mut self,
        samples: &[i16],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        if samples.len() > MAX_SECONDS * SAMPLE_RATE {
            return Err("The clip is longer than 8 minutes".into());
        }
        let audio: Vec<f32> = samples.iter().map(|s| f32::from(*s) / 32768.0).collect();
        let mut parts: Vec<String> = Vec::new();
        for chunk in split(&audio) {
            if cancelled() {
                return Err("cancelled".into());
            }
            if chunk.len() < MIN_CHUNK_SAMPLES {
                continue;
            }
            let text = self.transcribe_chunk(chunk, cancelled)?;
            if !text.is_empty() {
                parts.push(text);
            }
        }
        // Cuts land in the quietest 100 ms frame, so a plain space joins the chunk texts.
        Ok(parts.join(" "))
    }

    fn transcribe_chunk(
        &mut self,
        chunk: &[f32],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let n = chunk.len() as i64;
        let outputs = self
            .preprocessor
            .run(ort::inputs![
                "waveforms" => Tensor::from_array((vec![1_i64, n], chunk.to_vec())).map_err(err)?,
                "waveforms_lens" => Tensor::from_array((vec![1_i64], vec![n])).map_err(err)?,
            ])
            .map_err(err)?;
        let (shape, features) = outputs["features"]
            .try_extract_tensor::<f32>()
            .map_err(err)?;
        let (_, feature_lens) = outputs["features_lens"]
            .try_extract_tensor::<i64>()
            .map_err(err)?;
        let feature_shape = shape.to_vec();
        let feature_len = feature_lens.first().copied().unwrap_or(0);
        let features = features.to_vec();
        drop(outputs);
        if cancelled() {
            return Err("cancelled".into());
        }

        let outputs = self
            .encoder
            .run(ort::inputs![
                "audio_signal" => Tensor::from_array((feature_shape, features)).map_err(err)?,
                "length" => Tensor::from_array((vec![1_i64], vec![feature_len])).map_err(err)?,
            ])
            .map_err(err)?;
        let (shape, encoded) = outputs["outputs"]
            .try_extract_tensor::<f32>()
            .map_err(err)?;
        let (_, encoded_lens) = outputs["encoded_lengths"]
            .try_extract_tensor::<i64>()
            .map_err(err)?;
        if shape.len() != 3 {
            return Err("The encoder returned an unexpected shape".into());
        }
        let (dim, steps) = (shape[1] as usize, shape[2] as usize);
        let frames = (encoded_lens.first().copied().unwrap_or(0).max(0) as usize).min(steps);
        // [1, D, T] → one contiguous row per frame.
        let mut rows = vec![0.0f32; frames * dim];
        for d in 0..dim {
            for t in 0..frames {
                rows[t * dim + d] = encoded[d * steps + t];
            }
        }
        drop(outputs);

        let vocab_size = self.vocab.len();
        let blank = self.vocab.blank;
        let elems: usize = self.state_shape.iter().product::<i64>() as usize;
        let initial = DecoderState {
            shape: self.state_shape.clone(),
            first: vec![0.0; elems],
            second: vec![0.0; elems],
        };
        let decoder = &mut self.decoder_joint;
        let ids = greedy(
            frames,
            vocab_size,
            blank,
            initial,
            cancelled,
            |t, previous, state| {
                let frame = rows[t * dim..(t + 1) * dim].to_vec();
                let outputs = decoder
                    .run(ort::inputs![
                        "encoder_outputs" => Tensor::from_array((vec![1_i64, dim as i64, 1], frame)).map_err(err)?,
                        "targets" => Tensor::from_array((vec![1_i64, 1], vec![previous as i32])).map_err(err)?,
                        "target_length" => Tensor::from_array((vec![1_i64], vec![1_i32])).map_err(err)?,
                        "input_states_1" => Tensor::from_array((state.shape.clone(), state.first.clone())).map_err(err)?,
                        "input_states_2" => Tensor::from_array((state.shape.clone(), state.second.clone())).map_err(err)?,
                    ])
                    .map_err(err)?;
                let (_, logits) = outputs["outputs"]
                    .try_extract_tensor::<f32>()
                    .map_err(err)?;
                let (_, first) = outputs["output_states_1"]
                    .try_extract_tensor::<f32>()
                    .map_err(err)?;
                let (_, second) = outputs["output_states_2"]
                    .try_extract_tensor::<f32>()
                    .map_err(err)?;
                if logits.len() != vocab_size + DURATIONS {
                    return Err(mismatch(logits.len(), vocab_size));
                }
                Ok(JointOutput {
                    logits: logits.to_vec(),
                    state: DecoderState {
                        shape: state.shape.clone(),
                        first: first.to_vec(),
                        second: second.to_vec(),
                    },
                })
            },
        )?;
        Ok(self.vocab.detokenize(&ids))
    }
}
