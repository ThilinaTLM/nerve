# Voice (read aloud and dictation)

> Written for the TypeScript server. Paths now name the Rust file or crate that owns the subject; names of functions and types, and the statements about them, have not been checked against it.

The daemon runs two voice features on the shared ONNX Runtime: [read aloud](#read-aloud-text-to-speech) (text to speech) and [dictation](#dictation-speech-to-text). Both load their model on demand and are controlled by an `enabled` setting. User behavior is in the [Images and voice guide](../../website/src/content/docs/guides/images-and-voice.md).

## Read aloud (text-to-speech)

Assistant replies and Markdown previews are spoken by Kokoro, an English speech model that runs on the daemon's machine.

### Where each part runs

| Part                        | Runs in                                                                   | Why                                                                                                                |
| --------------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Markdown → speakable text   | App, `features/voice/speakable-text.ts`                                   | The parser, the selection and the rendered blocks are in the client; the server API stays "speak this plain text". |
| Sentence split, synthesis   | Daemon `domains/speech` → `@nervekit/native` speech (`ort` + `misaki-rs`) | One install serves desktop, browser and phone; audio streams to whichever client asked.                            |
| Playback, highlight, follow | App, the `speechPlayer` singleton (one per window)                        | Audio must start inside the user's click (mobile browsers), and only the client knows the DOM.                     |
| Model and ONNX Runtime      | `<NERVE_HOME>/packs/`, downloaded on demand ([storage](storage.md#packs)) | The installer does not grow; nothing is fetched that a release did not pin by sha256.                              |

### Rules

- **Speakable text is rule-based, no language model.** An LLM rewrite adds latency, memory and a second runtime, and can change what the assistant said. Improve the rules (tested per rule in `speakable-text.test.ts`) by listening to real replies.
- **The synthesize API takes plain text** and returns a stream of `mark` frames (`[start, end)` offsets into the request text) each followed by its PCM frame ([`speech-stream.ts`](../../crates/nerve-contracts/src/speech_stream.rs)). New engines (for example a user-run OpenAI-compatible server) implement `SpeechEngine` and a new `engine.kind`; route, player and menus stay unchanged.
- **The engine is an on-demand service, not a [background job](background-jobs.md):** the lifecycle is `domains/voice/on-demand-engine.ts` (shared with dictation). It loads on the first request, synthesizes one request at a time (a concurrent one is rejected as busy), and unloads after 5 idle minutes or when read aloud is turned off. Native work never runs on the Node thread, and ONNX Runtime threads are capped so a reading does not starve conversations.
- **`speech.enabled` means "the user wants it"**; it takes effect only while the model pack is installed. Starting a download saves `enabled: true`; cancelling or deleting saves `false`. Installation state is the pack folder, never a setting or a row.
- **One reading app-wide, keyed by source** (message id, or `file:<tabId>` for a document). Long text is cut at block boundaries into pieces requested one at a time and scheduled on one audio clock, so there is no length limit and no gap. Pause suspends the `AudioContext`; nothing is synthesized again.
- **Highlighting uses the CSS Custom Highlight API** (`::highlight(read-aloud)`), never DOM changes to rendered Markdown. Segments point at top-level rendered blocks by index, so anything rendered as a block (including frontmatter, which is not spoken) must keep its index. Kokoro has no word timings: highlight is per sentence.
- **The GPUI client ports the app's half** to `crates/nerve-app/src/read_aloud/`: speakable text, pieces, player and follow, with the same rules and the web's test cases. Change a rule in both. It differs in two ways: `audio.rs` plays through the system's default output, and the highlight is a range of Markdown source bytes (its blocks carry them) that the text elements paint, so there is no text search.
- **The server never merges sentence fragments across lines**, so a heading is never in the same chunk, and highlight, as the text before it.

## Dictation (speech-to-text)

The mic records in the app and uploads a WAV; the daemon turns it into text with ChatGPT's transcribe endpoint or a Parakeet model on the daemon's machine. Design history and the benchmark are in the [proposal](../proposals/local-dictation.md).

### Where each part runs

| Part                         | Runs in                                                                                                                                    | Why                                                                                                      |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------- |
| Recording, silence trim      | App (`PcmWavRecorder`, `trimAudioActivity`): 16 kHz mono PCM16 WAV, up to 8 minutes                                                        | Only the client has the microphone; phones and remote clients upload the same format.                    |
| Mic gating, retry            | App: the mic opens Settings › Dictation when not ready; a failed or busy request is retried                                                | One state (`dictation`) from the server gates every client.                                              |
| Readiness, model resolution  | Daemon `domains/transcription/transcription.service.ts`                                                                                    | Settings, pack status and the ChatGPT sign-in are all on the daemon.                                     |
| Engine port                  | Daemon `TranscriptionEngine`: `chatgpt-transcription-engine.ts` or `local-transcription-engine.ts`                                         | The route, `{ text }` response and size and duration limits are the same for both.                       |
| Chunking, features, decoding | `@nervekit/native` `transcription` (Rust): NeMo preprocessor in ONNX, encoder, greedy TDT decode, detokenize                               | Native work never runs on the Node thread; mel features come from ONNX, so there is no mel code in Rust. |
| ONNX Runtime                 | `core/onnx.rs`: one `ort` environment per process, shared by speech and transcription, with the same thread cap                            | A second runtime would conflict with the dynamically loaded one; the library must be the same file.      |
| Vocabulary post-correction   | Daemon `vocabulary-correction.ts`, local models only                                                                                       | ChatGPT models get the vocabulary in the request instead.                                                |
| Model packs                  | `<NERVE_HOME>/packs/` ([storage](storage.md#packs)): `parakeet-tdt-110m-en`, `parakeet-tdt-0.6b-v3`, both requiring the `onnxruntime` pack | Same pinned download, sha256 verification and Activity progress as read aloud.                           |

Packs are kind `transcription-model` with a `transcription` block (engine, file roles, languages). The v3 pack ships its `nemo128.onnx` preprocessor; the 110M model takes 80 mel features and its repository has no preprocessor, so the pack takes `nemo80.onnx` from the MIT-licensed `onnx-asr` 0.12.0 wheel on PyPI with the catalog's zip `extract` (`entry: onnx_asr/preprocessors/data/nemo80.onnx`). Every file is pinned by URL, size and sha256. Both models are CC-BY-4.0; attribution is shown on the model row.

### Rules

- **`transcription.enabled` means "the user wants it"**, as with `speech.enabled`, and is off by default. It is not readiness: the server reports one `dictation` state (`transcription.status` operation, `transcription.changed` event) that is either `ready` or not ready with a reason: `off`, `chatgpt_not_connected`, `model_not_installed`, `model_downloading`, `unsupported_platform`, plus the effective model. Every client gates on it. Installation state is the pack folder, never a setting.
- **Automatic is `model: null`** and is resolved by the server on every request and status report: ChatGPT connected → `TRANSCRIPTION_BEST_CHATGPT_MODEL`; otherwise the best installed local model (`TRANSCRIPTION_BEST_LOCAL_PACK`, then `TRANSCRIPTION_FALLBACK_LOCAL_PACK`); if none is installed, the best one this platform supports. Signing out of ChatGPT therefore moves Automatic to a local model or makes dictation not ready. There is no cloud fallback: an explicit model is never replaced.
- **Starting a model download saves that model and `enabled: true` together**; cancelling or deleting the model in effect turns it off.
- **One local transcription at a time.** A second one is rejected with the retryable `DICTATION_BUSY` (429); the app's existing retry absorbs it, so there is no server queue. ChatGPT requests are not limited this way. Dictation and read aloud have separate engines, so reading does not block dictating.
- **The local engine is an on-demand service, not a [background job](background-jobs.md):** `domains/voice/on-demand-engine.ts` (shared with read aloud) loads on the first request, shares a load in progress, unloads after 5 idle minutes (`ENGINE_IDLE_UNLOAD_MS`), and is dropped by `reconcile` when the setting, the pack, the sign-in or platform support no longer selects it, and by `releasePack` before pack files are deleted. Nothing is warmed at startup: a loaded model holds about 0.7 GB (110M) to 1.6 GB (v3).
- **Chunking** (`transcription/chunk.rs`): a clip up to `MAX_CHUNK_SECONDS` (30) is one chunk; a longer one is cut at the quietest `FRAME_MS` (100 ms) frame, searched from `MIN_CUT_SECONDS` (20) to 30 s into the remaining audio. Chunk texts are joined with a space. The decoder emits at most `MAX_TOKENS_PER_STEP` (10) tokens per frame step. No VAD model.
- **Vocabulary post-correction is rule-based and conservative** (each rule has a test in `vocabulary-correction.test.ts`): windows of 1–4 words are compared with each term ignoring case, spaces and punctuation (`nerve kit` → `NerveKit`); a near miss is allowed an edit distance by term length (none up to 4 letters, 1 up to 9, then 2) and must keep its first letter; a tie between terms, or a case-only difference on one word, changes nothing.
- **Languages:** v3 detects the language, so the languages setting is not passed to it; the page lists each model's languages and warns when a chosen language is not covered (110M is English only).
- **`transcription.model` is a union** (`{ provider: "chatgpt", id }`, `{ provider: "local", pack }` or `null`). Config merges replace a union object when its tag (`kind`, `type` or `provider`) changes ([`merge.rs`](../../crates/nerve-config/src/home/merge.rs)), so the previous variant's fields never leak into the new one. Any new union setting should carry one of those tags.
- **Migration `0008-dictation-settings`** converts the old string `model`: `gpt-4o-transcribe` → `null`, other ChatGPT models → `{ provider: "chatgpt", id }`, an unknown value → `null` (reported as a loss). `enabled` stays unset, so existing homes must switch dictation on again.

### Benchmark

Linux x64, 20 cores, default cap of 4 threads; `crates/nerve-files`. RTF is processing time ÷ audio length.

| Model   | Load  | RTF 10 s / 1 min / 8 min | Peak RSS | With Kokoro loaded | English WER 1 min / 8 min |
| ------- | ----- | ------------------------ | -------- | ------------------ | ------------------------- |
| v3 0.6B | 1.4 s | 0.047 / 0.040 / 0.040    | 1633 MB  | 2058 MB            | 1.1% / 2.7%               |
| 110M    | 0.8 s | 0.019 / 0.018 / 0.018    | 659 MB   | 1000 MB            | 1.1% / 2.7%               |

Non-English audio on v3 was not tuned (German audiobook WER 25–31%).

## Change risk

| Area                                                            | Risk   | Why                                                                                      | Required care                                                               |
| --------------------------------------------------------------- | ------ | ---------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Native engine, ONNX Runtime version                             | High   | A crash inside ONNX Runtime takes the daemon and every conversation down; `ort` is an RC | Pin `ort` and the runtime pack together; CPU provider only; bounded input   |
| Pack catalog (URLs, sizes, sha256)                              | Medium | A wrong pin fails every install                                                          | Download and verify the real files before changing a pin                    |
| Block indexing between text and renderer                        | Medium | Highlight and "Read from here" land on the wrong block                                   | Keep `speakableReading` blocks in step with the rendered top-level children |
| Local transcription engine, shared ONNX environment             | High   | Same crash exposure as read aloud; `core/onnx.rs` fixes one runtime library per process  | Both domains use the same runtime pack; never initialise `ort` elsewhere    |
| Transcription pack catalog (incl. `nemo80.onnx` from the wheel) | Medium | A wrong pin or a moved community repository fails every install                          | Download and verify the real files before changing a pin                    |
| Dictation readiness and Automatic resolution                    | Medium | The mic, settings page and server disagree, or dictation silently uses another provider  | Keep resolution only in `TranscriptionService`; clients read `dictation`    |
| Union settings and `merge.ts`                                   | Medium | Old variant fields survive a switch of provider                                          | Tag unions with `kind`, `type` or `provider`                                |
| Vocabulary post-correction rules                                | Low    | Rewrites words the user said                                                             | A unit test per rule                                                        |
| Speakable-text rules                                            | Low    | Only changes what is heard                                                               | A unit test per rule                                                        |

Platform limits: only Linux x64 has been built and run. ONNX Runtime 1.31 has no macOS x64 build; on macOS, a hardened runtime with library validation would refuse Microsoft's signed `libonnxruntime.dylib` (needs `com.apple.security.cs.disable-library-validation`). Dictation uses the same runtime pack, so it has the same limits: local models are unavailable on macOS x64 (`unsupported_platform`) and ChatGPT remains the option there. No dictation test has used a real microphone.
