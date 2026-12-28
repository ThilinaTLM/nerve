//! In-process audio decoding with symphonia: MP3, WAV, FLAC, Ogg Vorbis and
//! AAC in M4A. Opus is not supported here and goes through ffmpeg.

use std::sync::Arc;

use symphonia::core::audio::sample::Sample as _;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

use super::source::{RangeReader, RangeSource};
use crate::audio::{PcmFeed, PcmSender, pcm_channel};

/// What the stream is, for the readout and the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    /// Seconds, when the container says.
    pub duration: Option<f64>,
    pub sample_rate: u32,
    pub channels: u16,
}

struct Opened {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    /// Seconds per timestamp tick.
    tick: f64,
    first: Vec<f32>,
    info: AudioInfo,
    /// Frames still to drop to land exactly on the requested time.
    skip_frames: usize,
}

fn open(source: Arc<dyn RangeSource>, extension: &str, start: f64) -> Result<Opened, String> {
    let mss = MediaSourceStream::new(Box::new(RangeReader::new(source)), Default::default());
    let mut hint = Hint::new();
    if !extension.is_empty() {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("Unrecognised or damaged audio file ({e})"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("The file has no audio track")?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or("The audio codec is not supported")?
        .clone();
    let tick = track
        .time_base
        .map(|tb| tb.numer.get() as f64 / tb.denom.get() as f64)
        .unwrap_or(0.);
    let mut duration = track
        .time_base
        .zip(track.duration)
        .and_then(|(tb, d)| tb.calc_duration(d))
        .map(|t| t.as_secs_f64());
    if duration.is_none()
        && let (Some(frames), Some(rate)) = (track.num_frames, params.sample_rate)
    {
        duration = Some(frames as f64 / rate as f64);
    }
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| format!("The audio codec is not supported ({e})"))?;

    let mut skip_seconds = 0.;
    if start > 0.5 {
        let to = Time::try_from_secs_f64(start).ok_or("Bad seek position")?;
        match format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: to,
                track_id: Some(track_id),
            },
        ) {
            Ok(seeked) => {
                skip_seconds =
                    (seeked.required_ts.get() - seeked.actual_ts.get()).max(0) as f64 * tick;
                decoder.reset();
            }
            Err(e) => tracing::warn!("audio seek failed: {e}"),
        }
    }

    // Decode up to the first buffer: only it knows the real layout.
    let mut samples: Vec<f32> = Vec::new();
    let (rate, channels) = loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => return Err("The audio file has no playable data".into()),
            Err(e) => return Err(format!("Cannot read the audio file ({e})")),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                samples.resize(buf.samples_interleaved(), f32::MID);
                buf.copy_to_slice_interleaved(&mut samples);
                break (buf.spec().rate(), buf.spec().channels().count() as u16);
            }
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Cannot decode the audio ({e})")),
        }
    };
    Ok(Opened {
        format,
        decoder,
        track_id,
        tick,
        first: samples,
        info: AudioInfo {
            duration,
            sample_rate: rate,
            channels,
        },
        skip_frames: (skip_seconds * rate as f64) as usize,
    })
}

fn run(mut o: Opened, tx: PcmSender) {
    let channels = o.info.channels.max(1) as usize;
    let mut skip = o.skip_frames * channels;
    let mut push = |mut chunk: Vec<f32>| -> bool {
        if skip > 0 {
            let n = skip.min(chunk.len());
            chunk.drain(..n);
            skip -= n;
        }
        chunk.is_empty() || tx.send(chunk).is_ok()
    };
    if !push(std::mem::take(&mut o.first)) {
        return;
    }
    let mut samples: Vec<f32> = Vec::new();
    loop {
        let packet = match o.format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => return,
            Err(Error::ResetRequired) => return,
            Err(e) => {
                tracing::debug!("audio read ended: {e}");
                return;
            }
        };
        if packet.track_id != o.track_id {
            continue;
        }
        match o.decoder.decode(&packet) {
            Ok(buf) => {
                samples.resize(buf.samples_interleaved(), f32::MID);
                buf.copy_to_slice_interleaved(&mut samples);
                if !push(samples.clone()) {
                    return;
                }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(e) => {
                tracing::warn!("audio decode ended: {e}");
                return;
            }
        }
    }
}

/// Opens the file and starts decoding from `start` seconds on a thread.
/// Blocks while the container is read: call from a background thread.
pub fn start(
    source: Arc<dyn RangeSource>,
    extension: &str,
    start: f64,
) -> Result<(AudioInfo, PcmFeed), String> {
    let opened = open(source, extension, start)?;
    let info = opened.info.clone();
    let _ = opened.tick;
    let (tx, feed) = pcm_channel(info.channels, info.sample_rate);
    std::thread::Builder::new()
        .name("audio-decode".into())
        .spawn(move || run(opened, tx))
        .map_err(|e| e.to_string())?;
    Ok((info, feed))
}
