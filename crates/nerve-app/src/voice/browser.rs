//! Microphone capture in a browser, with the interface of `recorder.rs`.
//!
//! The browser may first ask the user, so [`VoiceRecorder::start`] returns
//! before the microphone is open. A refusal ends the recording by itself
//! ([`VoiceRecorder::has_ended`]) and [`VoiceRecorder::stop`] reports it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AudioContext, AudioContextOptions, AudioProcessingEvent, MediaStream,
    MediaStreamAudioSourceNode, MediaStreamConstraints, MediaStreamTrack, MediaTrackConstraints,
    ScriptProcessorNode,
};

use super::Recording;
use super::wav::{self, MAX_DURATION, TARGET_SAMPLE_RATE};

/// Samples per callback. Callbacks run between frames, so a slow frame loses
/// audio only if it takes longer than this: a quarter of a second at 16 kHz.
const BUFFER: u32 = 4096;
/// The same for a browser that records at its own, higher rate.
const LARGE_BUFFER: u32 = 16_384;

#[derive(Default)]
struct Capture {
    /// Mono samples at the context's rate.
    samples: Vec<f32>,
    level: f32,
    failed: Option<String>,
    /// The recording is over; a microphone that opens now is closed again.
    over: bool,
    microphone: Option<Microphone>,
}

/// The open microphone; dropping it turns it off.
struct Microphone {
    stream: MediaStream,
    source: MediaStreamAudioSourceNode,
    processor: ScriptProcessorNode,
    _on_audio: Closure<dyn FnMut(AudioProcessingEvent)>,
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.processor.set_onaudioprocess(None);
        let _ = self.processor.disconnect();
        let _ = self.source.disconnect();
        close(&self.stream);
    }
}

fn close(stream: &MediaStream) {
    for track in stream.get_tracks().iter() {
        track.unchecked_into::<MediaStreamTrack>().stop();
    }
}

pub struct VoiceRecorder {
    capture: Rc<RefCell<Capture>>,
    context: AudioContext,
}

impl VoiceRecorder {
    /// Asks for the microphone. Call it while handling a tap: some browsers
    /// start audio only then.
    pub fn start() -> Result<Self> {
        let window = web_sys::window().ok_or_else(|| anyhow!("there is no page"))?;
        // Absent on pages that are not served securely.
        let devices = window
            .navigator()
            .media_devices()
            .ok()
            .filter(|devices| !devices.is_undefined())
            .ok_or_else(|| anyhow!("the browser allows it only on an https:// page"))?;
        let context = audio_context().map_err(|e| anyhow!(message(&e)))?;

        let audio = MediaTrackConstraints::new();
        audio.set_echo_cancellation(&JsValue::FALSE);
        audio.set_noise_suppression(&JsValue::FALSE);
        audio.set_auto_gain_control(&JsValue::FALSE);
        let constraints = MediaStreamConstraints::new();
        constraints.set_audio(&audio);
        let request = devices
            .get_user_media_with_constraints(&constraints)
            .map_err(|e| anyhow!(message(&e)))?;

        let capture = Rc::new(RefCell::new(Capture::default()));
        spawn_local({
            let (capture, context) = (capture.clone(), context.clone());
            async move {
                let opened = match JsFuture::from(request).await {
                    Ok(stream) => open(stream.unchecked_into(), &context, &capture).await,
                    Err(e) => Err(e),
                };
                if let Err(e) = opened {
                    capture.borrow_mut().failed = Some(message(&e));
                }
            }
        });
        Ok(Self { capture, context })
    }

    /// Recent input peak, `0.0..=1.0` (updated per audio callback).
    pub fn level(&self) -> f32 {
        self.capture.borrow().level
    }

    /// Time recorded so far.
    pub fn elapsed(&self) -> Duration {
        let samples = self.capture.borrow().samples.len();
        Duration::from_secs_f64(samples as f64 / f64::from(self.context.sample_rate()))
    }

    /// Capture ended by itself, at the 8 minute cap or with an error; call
    /// [`stop`](Self::stop).
    pub fn has_ended(&self) -> bool {
        self.capture.borrow().failed.is_some() || self.elapsed() >= MAX_DURATION
    }

    /// Ends capture and encodes the WAV; `None` without speech in it. Errors
    /// if the microphone could not be used.
    pub fn stop(self) -> Result<Option<Recording>> {
        let (samples, failed) = {
            let mut capture = self.capture.borrow_mut();
            (std::mem::take(&mut capture.samples), capture.failed.take())
        };
        if let Some(error) = failed {
            bail!("{error}");
        }
        Ok(wav::finish(&samples, self.context.sample_rate() as u32))
    }

    /// Discards the recording.
    pub fn cancel(self) {}
}

impl Drop for VoiceRecorder {
    fn drop(&mut self) {
        let microphone = {
            let mut capture = self.capture.borrow_mut();
            capture.over = true;
            capture.microphone.take()
        };
        drop(microphone);
        let _ = self.context.close();
    }
}

/// At the rate dictation needs, or the browser's own if it cannot convert.
fn audio_context() -> Result<AudioContext, JsValue> {
    let options = AudioContextOptions::new();
    options.set_sample_rate(TARGET_SAMPLE_RATE as f32);
    AudioContext::new_with_context_options(&options).or_else(|_| AudioContext::new())
}

async fn open(
    stream: MediaStream,
    context: &AudioContext,
    capture: &Rc<RefCell<Capture>>,
) -> Result<(), JsValue> {
    if capture.borrow().over {
        close(&stream);
        return Ok(());
    }
    let microphone = connect(stream.clone(), context, capture).inspect_err(|_| close(&stream))?;
    capture.borrow_mut().microphone = Some(microphone);
    // Suspended until the user allowed the microphone, in some browsers.
    JsFuture::from(context.resume()?).await?;
    Ok(())
}

fn connect(
    stream: MediaStream,
    context: &AudioContext,
    capture: &Rc<RefCell<Capture>>,
) -> Result<Microphone, JsValue> {
    let rate = context.sample_rate();
    let buffer = if rate > TARGET_SAMPLE_RATE as f32 {
        LARGE_BUFFER
    } else {
        BUFFER
    };
    let cap = MAX_DURATION.as_secs() as usize * rate as usize;
    let source = context.create_media_stream_source(&stream)?;
    // Deprecated for audio worklets, but every browser has it and a worklet
    // needs a script file of its own.
    let processor = context
        .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
            buffer, 1, 1,
        )?;
    let on_audio = Closure::new({
        let capture = Rc::downgrade(capture);
        move |event: AudioProcessingEvent| {
            let Some(capture) = capture.upgrade() else {
                return;
            };
            // One channel in: the browser mixes the others into it. Nothing is
            // written to the output, which stays silent.
            let Ok(samples) = event.input_buffer().and_then(|b| b.get_channel_data(0)) else {
                return;
            };
            let mut capture = capture.borrow_mut();
            let room = cap.saturating_sub(capture.samples.len());
            capture.level = samples
                .iter()
                .fold(0f32, |peak, s| peak.max(s.abs()))
                .min(1.);
            capture.samples.extend(samples.iter().take(room));
        }
    });
    processor.set_onaudioprocess(Some(on_audio.as_ref().unchecked_ref()));
    source.connect_with_audio_node(&processor)?;
    // It only runs while connected to an output.
    processor.connect_with_audio_node(&context.destination())?;
    Ok(Microphone {
        stream,
        source,
        processor,
        _on_audio: on_audio,
    })
}

/// What to tell the user about a browser's error.
fn message(error: &JsValue) -> String {
    let error = error.dyn_ref::<web_sys::js_sys::Error>();
    let name = error.map(|e| String::from(e.name())).unwrap_or_default();
    match name.as_str() {
        "NotAllowedError" => {
            "the browser did not allow it. Allow the microphone for this page in the browser's site settings".into()
        }
        "NotFoundError" => "no microphone found".into(),
        "NotReadableError" => "another app is using the microphone".into(),
        _ => error.map_or_else(
            || "the browser could not open it".into(),
            |e| String::from(e.message()),
        ),
    }
}
