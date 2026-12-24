//! Images, archives, speech synthesis and transcription.

pub mod archive;
pub mod cancellation;
pub mod image;
#[cfg(feature = "speech")]
mod onnx;
#[cfg(feature = "speech")]
pub mod speech;
#[cfg(feature = "speech")]
pub mod transcription;
