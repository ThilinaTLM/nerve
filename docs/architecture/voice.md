# Voice (read aloud and dictation)

The daemon runs two voice features: read aloud (text to speech) and dictation (speech to text). Local models run on ONNX Runtime, load on demand and are each controlled by an `enabled` setting. User behaviour is in the [images and voice guide](../../website/src/content/docs/guides/images-and-voice.md).

| Concern                               | Code                                                                                                                                    |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| Engine lifecycle, readiness, requests | [`voice/`](../../crates/nerve-workspace/src/voice/mod.rs)                                                                               |
| Local engines                         | [`nerve-media`](../../crates/nerve-media/src/lib.rs) (`speech`, `transcription`)                                                        |
| Model packs                           | [`pack-catalog.json`](../../crates/nerve-workspace/assets/pack-catalog.json), [`packs/`](../../crates/nerve-workspace/src/packs/mod.rs) |
| Read aloud in the app                 | [`read_aloud/`](../../crates/nerve-app/src/read_aloud/mod.rs)                                                                           |
| Recording                             | [`voice/`](../../crates/nerve-app/src/voice.rs)                                                                                         |

Packs (the ONNX Runtime, the Kokoro speech model and two Parakeet transcription models) are downloaded on demand into the Nerve home ([storage](storage.md)), pinned by URL, size and sha256. The ONNX Runtime pack exists for Linux and Windows on x64 and arm64 and for macOS on arm64, so local models do not work on macOS x64.

## Engines

A local engine is loaded by the first request that needs it, unloads after 5 idle minutes and is dropped when its setting, pack or platform support goes away. Each feature does one request at a time and rejects a second with a retryable error. Threads are capped so voice does not starve conversations.

## Read aloud (text-to-speech)

The app turns Markdown into speakable text, because it has the parser, the selection and the rendered blocks. The daemon takes plain text and streams a mark (offsets into that text) before each piece of audio ([`speech_stream.rs`](../../crates/nerve-contracts/src/speech_stream.rs)).

- Speakable text is rule-based, never a language model, which could change what was said.
- There is one reading at a time. Long text is sent in pieces and scheduled on one clock.
- The highlight follows sentences, because Kokoro has no word timings.

## Dictation

The app records 16 kHz mono WAV, trims silence and stops at 8 minutes. Opening a microphone can take seconds, so that happens off the UI thread and the composer shows "Starting" when that takes noticeably long and "Listening" once sound arrives. A moment of lost sound (an overrun) does not end a recording. The daemon transcribes it with ChatGPT's endpoint or a local Parakeet model.

- **`transcription.enabled` means the user wants it**, not that it works. The server reports whether dictation is ready and why not, and every client gates on that.
- **Automatic** (`model: null`) is resolved on every request: ChatGPT when connected, otherwise the best installed local model. An explicit model is never replaced.
- Long clips are cut at quiet points into chunks of at most 30 seconds ([`chunk.rs`](../../crates/nerve-media/src/transcription/chunk.rs)).
- Vocabulary correction applies to local models only and is conservative ([`vocabulary.rs`](../../crates/nerve-workspace/src/voice/vocabulary.rs)); ChatGPT models get the vocabulary in the request.

### Why these models

Both Parakeet packs run on the ONNX Runtime that read aloud already loads, so there is no second runtime. Measured on Linux x64 with 4 threads (`crates/nerve-media/src/transcription/tests/mod_e2e.rs` is the opt-in harness):

| Model   | Load  | Processing time ÷ audio length | Peak memory | English word error rate (1 min / 8 min) |
| ------- | ----- | ------------------------------ | ----------- | --------------------------------------- |
| v3 0.6B | 1.4 s | 0.04–0.05                      | 1633 MB     | 1.1% / 2.7%                             |
| 110M    | 0.8 s | 0.02                           | 659 MB      | 1.1% / 2.7%                             |

Other languages on v3 are not tuned (German audiobooks: 25–31%, mostly spelling and compounds). The memory is why the engine unloads when idle and is not warmed at startup.

## Change risk

| Area                                | Why                                                            |
| ----------------------------------- | -------------------------------------------------------------- |
| ONNX Runtime and engines            | A crash inside the runtime takes the daemon down               |
| Pack catalog                        | A wrong pin fails every install; verify the real files         |
| Text blocks against rendered blocks | Highlight and "read from here" land on the wrong block         |
| Dictation readiness and Automatic   | Mic, settings and server disagree, or another provider is used |
