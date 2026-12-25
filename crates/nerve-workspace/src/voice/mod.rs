//! Dictation and read aloud.

pub mod audio;
pub mod clips;
mod on_demand;
mod transcription;
mod vocabulary;

pub use on_demand::ENGINE_IDLE_UNLOAD;
pub use transcription::{
    ChatGpt, ChatGptRequest, ChatGptResponse, ClipRecorder, LocalFiles, LocalModel, LocalModels,
    PackFiles, Transcription, TranscriptionDependencies,
};
