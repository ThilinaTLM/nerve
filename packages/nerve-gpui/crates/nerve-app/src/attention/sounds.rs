//! The web app's notification tones, compiled in and played on the default
//! output.

use std::io::Cursor;
use std::num::NonZero;

use rodio::buffer::SamplesBuffer;
use rodio::stream::DeviceSinkBuilder;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

macro_rules! tones {
    ($($name:literal),*) => {
        /// Every tone of `notifications.events` but `none`.
        const TONES: &[(&str, &[u8])] = &[$((
            $name,
            include_bytes!(concat!(
                "../../../../../workbench-app/public/sounds/",
                $name,
                ".mp3"
            )),
        )),*];
    };
}

tones!(
    "alert", "bell", "chime", "click", "knock", "ping", "pop", "pulse", "ripple", "signal",
    "sparkle", "success"
);

struct Tone {
    channels: u16,
    sample_rate: u32,
    samples: Vec<f32>,
}

fn decode(bytes: &'static [u8]) -> Option<Tone> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let track_id = track.id;
    let params = track.codec_params.as_ref()?.audio()?.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .ok()?;
    let mut tone = Tone {
        channels: 0,
        sample_rate: 0,
        samples: Vec::new(),
    };
    let mut chunk: Vec<f32> = Vec::new();
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else {
            continue;
        };
        tone.channels = decoded.spec().channels().count() as u16;
        tone.sample_rate = decoded.spec().rate();
        decoded.copy_to_vec_interleaved(&mut chunk);
        tone.samples.extend_from_slice(&chunk);
    }
    (!tone.samples.is_empty()).then_some(tone)
}

/// Plays `name` on its own thread; an unknown name (`none`) is silent. The
/// device is held only while the tone plays.
pub fn play(name: &str) {
    let Some(&(name, bytes)) = TONES.iter().find(|(tone, _)| *tone == name) else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("notification-sound".to_string())
        .spawn(move || {
            let Some(tone) = decode(bytes) else {
                log::warn!("notification sound {name}: not decodable");
                return;
            };
            let (Some(channels), Some(rate)) =
                (NonZero::new(tone.channels), NonZero::new(tone.sample_rate))
            else {
                return;
            };
            let mut sink = match DeviceSinkBuilder::open_default_sink() {
                Ok(sink) => sink,
                Err(e) => return log::warn!("notification sound: no audio output ({e})"),
            };
            sink.log_on_drop(false);
            let frames = tone.samples.len() / tone.channels as usize;
            let length = std::time::Duration::from_secs_f64(frames as f64 / rate.get() as f64);
            log::debug!("notification sound: {name}");
            sink.mixer().add(SamplesBuffer::new(
                channels,
                rate,
                tone.samples
                    .into_iter()
                    .map(|s| s as rodio::Sample)
                    .collect::<Vec<_>>(),
            ));
            // The device drains its own buffer after the last sample.
            std::thread::sleep(length + std::time::Duration::from_millis(300));
        });
    if let Err(e) = spawned {
        log::warn!("notification sound: {e}");
    }
}

#[cfg(test)]
#[path = "tests/sounds.rs"]
mod tests;
