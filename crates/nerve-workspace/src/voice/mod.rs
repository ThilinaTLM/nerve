//! Dictation and read aloud.

pub mod audio;
pub mod clips;
mod native;
mod on_demand;
mod speech;
mod splitter;
mod transcription;
mod vocabulary;

pub use native::NativeModels;
pub use on_demand::ENGINE_IDLE_UNLOAD;
pub use speech::{
    Speech, SpeechChunk, SpeechDependencies, SpeechFiles, SpeechModel, SpeechModels, SpeechSession,
};
pub use transcription::{
    ChatGpt, ChatGptRequest, ChatGptResponse, ClipRecorder, LocalFiles, LocalModel, LocalModels,
    PackFiles, Transcription, TranscriptionDependencies,
};
