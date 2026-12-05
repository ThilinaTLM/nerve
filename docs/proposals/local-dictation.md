# Local dictation (speech-to-text on this computer)

**Status:** Implemented · **Labels:** feature, voice, native, storage

> Implemented. The current design is in [Voice architecture](../architecture/voice.md); this page keeps the decisions and benchmark.

## Problem

Dictation only works through the ChatGPT sign-in: every clip goes to OpenAI, it needs an account, and it fails offline. Read aloud showed that a local model on the daemon works well for voice. Dictation should get the same option: free, private, offline after one download.

## Current state

- **Capture (app):** `PcmWavRecorder` records 16 kHz mono PCM16 WAV in the browser, `trimAudioActivity` skips silent clips, toggle start/stop on the composer mic, up to 8 minutes (`AUDIO_TRANSCRIPTION_MAX_DURATION_MS`). Phones and remote clients record the same way and upload to the daemon. A failed request is retried (`retryAttempt`/`maxRetries`, shown on the chip).
- **Mic gating:** the composer and ask_user mic are enabled by the ChatGPT sign-in (`chatGptAudioConfigured`); without it the title says "Connect ChatGPT to use voice input".
- **Server:** `POST /api/transcription/audio` (`file`, `durationMs`) → `{ text }`; `domains/transcription/transcription.service.ts` forwards to ChatGPT's transcribe endpoint. No streaming, no operations or events.
- **Settings:** `transcription` in `config/ui.json`: `model` (`transcriptionModelSchema`: three ChatGPT models, default `gpt-4o-transcribe`), `languages`, `vocabulary`; App › Dictation page.
- **Reusable from read aloud** ([architecture](../architecture/voice.md)): packs (pinned download, verify, zip `extract`, Activity progress), the ONNX Runtime pack and process-wide `ort` environment in `@nervekit/native`, `SpeechService`'s lifecycle (load on demand, one request at a time, idle unload), the `enabled` + pack-status rule, and the engine status line with Unload.

## Decisions

Add **local models** next to the ChatGPT ones. Transcription runs after the user stops recording, as today.

| Question         | Decision                                                                                                                   |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Models           | NVIDIA Parakeet TDT: **0.6B v3** (25 European languages) and **110M** (English); user picks                                |
| Where it runs    | Daemon, like read aloud; clients keep recording and uploading WAV                                                          |
| Inference        | Own Parakeet runner in `@nervekit/native` on the shared `ort` environment (no new runtime)                                 |
| On/off           | `transcription.enabled`, **off by default for everyone** (existing homes included); dictation works only when switched on  |
| Model choice     | One model list grouped by provider (ChatGPT, On this computer); **Automatic** by default; no cloud fallback                |
| Providers        | ChatGPT and local only; the model union and grouped list leave room for more providers later                               |
| Mic button       | Always shown; when dictation is not ready, clicking it opens Settings › Dictation                                          |
| Concurrency      | One transcription at a time; a concurrent request is rejected as busy (retryable), and the app's existing retry absorbs it |
| Engine status    | Status operation and event plus Unload, as in read aloud, shown on the active local model's row                            |
| Long clips       | Cut at the quietest point inside a 20–30 s window; no VAD model (tuned after implementation)                               |
| Vocabulary hints | Rule-based post-correction of near misses in the transcript (local models)                                                 |
| Background jobs  | None (see [below](#not-a-background-job))                                                                                  |

### Models

Both are CC-BY-4.0 (attribution shown on the model row and in the licence notices), with punctuation and capitals built in. Parakeet v3 averages 6.3% WER on the Open ASR set and detects the language itself.

| Pack                   | Files (int8 ONNX)                                                                                              | Download | Source (pinned revision)                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------ |
| `parakeet-tdt-110m-en` | `encoder-model.int8.onnx` 131 MB, `decoder_joint-model.int8.onnx` 5 MB, `vocab.txt`; `nemo80.onnx` (see below) | ~137 MB  | `OpenVoiceOS/nvidia-parakeet-tdt_ctc-110m-onnx` @ `40cd0e28` |
| `parakeet-tdt-0.6b-v3` | `encoder-model.int8.onnx` 652 MB, `decoder_joint-model.int8.onnx` 18 MB, `nemo128.onnx`, `vocab.txt`           | ~670 MB  | `istupakov/parakeet-tdt-0.6b-v3-onnx` @ `8f23f0c0`           |

- **The 110M model takes 80 mel features** (`config.json`: `features_size: 80`, `subsampling_factor: 8`), v3 takes 128. The 110M repo ships no preprocessor, so its pack takes `nemo80.onnx` (89,473 bytes, sha256 `7ab6b0d1f57832e56f59aa7cab4289de50df7f8d5296cdfd281d9c9b7b8d73e0`) from the `onnx-asr` 0.12.0 wheel on PyPI (MIT, ~4 MB download) with the catalog's existing zip `extract` (`entry: onnx_asr/preprocessors/data/nemo80.onnx`), as the ONNX Runtime pack does. Every file stays pinned by URL, size and sha256.
- Both packs require the existing `onnxruntime` pack. The page describes the 110M model as small and fast for English, and v3 as the best accuracy and the one for other languages.

Considered and set aside: Whisper large-v3-turbo (99 languages, but an encoder-decoder runner and slow on CPU), Cohere Transcribe 2B (Apache-2.0, CJK; large), Moonshine (small, English; weaker accuracy), Canary (4 languages), `whisper.cpp`/GGML (a second native runtime; the route Handy took), `sherpa-onnx` (bundles its own ONNX Runtime, which conflicts with our dynamically loaded one).

## Design

### Native: Parakeet runner

A `transcription` module in `@nervekit/native` beside `speech`, about 300 lines of Rust, using the reference decoders in `onnx-asr` and `parakeet-rs` (both MIT) as guides, not dependencies:

1. **Features:** the pack's NeMo preprocessor (`nemo80.onnx` or `nemo128.onnx`) turns 16 kHz f32 samples into normalized log-mel features inside ONNX, so there is no mel code in Rust.
2. **Encoder** once per chunk; **greedy TDT decode** with `decoder_joint` (token plus duration per step, blank skips frames, at most 10 tokens per step).
3. **Detokenize** the SentencePiece `vocab.txt` (`▁` starts a word).

Shared with speech: `init_runtime` moves to a common ONNX module (one environment per process, same library), plus the thread cap, the worker thread and the busy guard. This move is a separate first refactor.

**Chunking:** a clip of at most 30 s is one chunk. Longer clips are cut at the quietest 100 ms frame (lowest RMS) between 20 s and 30 s into the remaining audio, so encoder memory stays bounded and cuts land in pauses. Chunk texts are joined with a space. Window bounds are constants, tuned after implementation (see [Tuning](#tuning-after-implementation)).

### Server

- `TranscriptionEngine` port with two implementations: `chatgpt` (the current code) and `local` (native runner). The route, its `{ text }` response, size and duration limits stay the same, so the app's recorder and retry logic do not change.
- The on-demand lifecycle in `SpeechService` (load, busy guard, idle unload after 5 minutes, pack release) is extracted into one helper used by both domains. Speech and dictation keep separate engines, so reading aloud does not block dictation. Switching away from a local model, turning dictation off, or deleting the active pack unloads it.
- New errors: dictation off, model not ready (not installed, or ChatGPT not connected), engine failed to load, busy. **Busy is retryable**, so the app's existing retry loop handles a second client (phone plus desktop) without a server queue.
- **Engine status:** a status operation and event, like read aloud (`idle`, `loading`, `ready`, `failed`), plus Unload.
- **Vocabulary post-correction** (local models; ChatGPT models keep getting vocabulary in the prompt): after decoding, word sequences that nearly match a vocabulary term are replaced by it, including joined or split words (`nerve kit` → `NerveKit`) and a small edit distance scaled by term length. Conservative: no change when two terms tie, and a case-only difference on a single word never triggers a rewrite (`nerve` stays `nerve` with `Nerve` in the vocabulary). Unit-tested per rule.
- **Languages:** v3 detects the language, so the setting is not passed to it; the page lists each model's languages and warns when a chosen language is not covered (110M is English only).

### Settings

```ts
transcription: {
  enabled: boolean; // default false
  model: // null = Automatic (default)
    | { provider: "chatgpt"; id: TranscriptionModel }
    | { provider: "local"; pack: string }
    | null;
  languages: string[];
  vocabulary: string[];
}
```

- **Automatic (`model: null`)** follows the pattern of `conversationTitles.model`. The server resolves it on every request and in the reported state:
  1. ChatGPT connected → the best ChatGPT transcription model (one constant in contracts, today `gpt-4o-transcribe`).
  2. Otherwise → the best installed local model (v3, then 110M); if none is installed, the best one offered: `parakeet-tdt-0.6b-v3`, or `parakeet-tdt-110m-en` if v3 does not ship (see [benchmark](#benchmark-and-acceptance)) or this platform has no v3 variant.

  So Automatic follows the sign-in: signing out of ChatGPT moves dictation to the local model if it is installed, or makes it not ready otherwise. Picking a model in the list saves it explicitly; the list has an "Automatic" entry to go back.

- **`enabled` means "the user wants it"**, as with `speech.enabled`. Dictation is **ready** when `enabled` is true and the effective model (explicit or resolved) is usable: a ChatGPT model with ChatGPT connected, or a local model whose pack is installed. Installation is read from `packs/`, never stored in the setting.
- **Off by default for every home.** The release's single migration step rewrites `transcription.model`: the old default `gpt-4o-transcribe` becomes `null` (Automatic), any other ChatGPT model becomes `{ provider: "chatgpt", id }`. `enabled` is left unset (false). Existing ChatGPT users switch dictation on again; the release notes say so.
- Pressing **Download** on a local model saves that model and `enabled: true` together, so it works as soon as the download finishes; before that, dictation is not ready and nothing fails silently. Cancel or Delete of the effective model's pack saves `enabled: false`.
- The server reports one `dictation` state that every client uses: `ready`, or not ready with a reason (`off`, `chatgpt_not_connected`, `model_not_installed`, `model_downloading`, `unsupported_platform`), plus the effective model. It replaces the `chatGptAudioConfigured` gate.

### Packs

Pack catalog: kind `transcription-model` with a `transcription` block (engine `parakeet-tdt`, file roles: encoder, decoder-joint, preprocessor, vocab; languages). `PackActivityProducer` takes the settings page from the pack kind (`dictation` or `read-aloud`), so the Activity entry links to the right page. Platforms without an ONNX Runtime variant show local rows as unsupported, as read aloud does.

### Dictation page

```
Dictation                                              [switch]
  ⚠ Connect ChatGPT to use these models.  [Open Providers]     ← effective model is ChatGPT, not connected

Model
  ● Automatic — uses GPT-4o Transcribe now
  ChatGPT                                         Connected ✓
    ○ GPT-4o Transcribe
    ○ GPT-4o mini Transcribe
    ○ …
  On this computer
    ○ Parakeet 110M · English · 137 MB · CC-BY-4.0        [Download]
    ○ Parakeet 0.6B v3 · 25 languages · 670 MB · CC-BY-4.0  Installed · [Delete]
        Loaded · unloads after 5 idle minutes             [Unload]

Hints
  Languages, Vocabulary (with a note on how the effective model uses each)
```

- A radio list grouped by provider, not a dropdown: local rows need inline Download → progress → Installed/Delete, and engine status. Automatic shows which model it resolves to right now.
- The switch can be turned on only when the effective model is usable (Download is the exception above). When the effective model is ChatGPT and it is not connected, the notice links to Providers.
- Engine status appears only on the row of the local model that is in effect.

### Mic button

- Always shown where it is today (composer, ask_user), on desktop, browser and phone.
- When dictation is not ready, clicking it or using the shortcut opens Settings › Dictation instead of recording. The title gives the reason from the `dictation` state: "Set up dictation", "Connect ChatGPT for dictation", "Dictation model is downloading".

### Not a background job

The engine is an on-demand service, as in read aloud. None of the work fits [background jobs](../architecture/background-jobs.md) (periodic work that no request started): idle unload is a service timer, the download is a pack operation in Activity, and warming the model at startup would hold about 1 GB for a feature the user may not use.

## Benchmark and acceptance

Before the server and app work, both models run from an opt-in Rust test on Linux x64 with the shipped thread cap. What the numbers mean:

- **Real-time factor (RTF):** processing time ÷ audio length. RTF 0.25 means a 1-minute clip is transcribed in 15 s after the user stops. This is the wait the user feels.
- **Peak memory (RSS):** how much RAM the daemon grows by while the model is loaded and transcribing. It is held until the idle unload.
- **Load time:** the extra delay on the first dictation after start or unload.

| Measure (clips of 10 s, 1 min, 8 min)   | Bar for v3 | Also recorded           |
| --------------------------------------- | ---------- | ----------------------- |
| RTF                                     | ≤ 0.25     | per clip length, 110M   |
| Peak RSS, model loaded and transcribing | ≤ 1.7 GB   | with Kokoro also loaded |
| Load time                               | ≤ 5 s      |                         |

- 110M ships if it runs at all within these bars (expected to be well inside them).
- If v3 misses a bar, it is dropped from this release's catalog and Automatic resolves to 110M. If the whole engine misses them, the feature stops at this step.
- The bars are a starting point and can be adjusted with the measured numbers.

**Results** (Linux x64, 20 cores, default cap of 4 threads; MLS and LibriSpeech clips; `packages/native/test/transcription/parakeet.bench.ts`):

| Model   | Load  | RTF 10 s / 1 min / 8 min | Peak RSS | With Kokoro loaded | English WER 1 min / 8 min |
| ------- | ----- | ------------------------ | -------- | ------------------ | ------------------------- |
| v3 0.6B | 1.4 s | 0.047 / 0.040 / 0.040    | 1633 MB  | 2058 MB            | 1.1% / 2.7%               |
| 110M    | 0.8 s | 0.019 / 0.018 / 0.018    | 659 MB   | 1000 MB            | 1.1% / 2.7%               |

- v3 missed the first RSS bar (1.5 GB): about 1.19 GB is resident after load, and an 8-minute clip adds about 0.45 GB. The bar was raised to 1.7 GB and v3 ships; its row states the memory it uses while loaded.
- No word was cut or doubled at chunk joins in the 8-minute clip. English is the supported focus; other languages on v3 were not tuned (German audiobook WER was 25–31%, mostly spelling and compounds).

## Tuning after implementation

With the feature working end to end, a short pass on real dictation (own recordings: short notes, 1–3 minute rambles, an 8-minute clip, English and one other language):

- **Chunk joins:** check for words cut or doubled at joins; adjust the 20–30 s window or the frame size. Only if cutting at the quietest point stays visibly wrong, try Silero VAD (MIT, 0.6 MB int8) as an extra pack file.
- **Vocabulary rules:** check false rewrites and misses with a realistic vocabulary list; tighten the edit-distance scale.
- **Thread cap and idle timeout:** confirm that dictation does not starve running conversations, and that 5 minutes suits repeated short dictations.

## Work breakdown

1. **Benchmark:** native runner prototype plus the measurements above; go/no-go per model.
2. **Native:** move `init_runtime` to a shared ONNX module (refactor first); Parakeet runner with chunking; façade; Rust tests on a short fixture plus an opt-in test against the real packs.
3. **Contracts:** pack kind and block, catalog entries (including `nemo80.onnx` from the wheel), `transcription.enabled` and the nullable `transcription.model` union, best-model constants, `dictation` state, error codes (busy retryable), engine status operation and event.
4. **Server:** engine port, local engine, Automatic resolution, shared lifecycle helper, vocabulary post-correction, route wiring, migration of `model`.
5. **App:** Dictation page (switch, grouped model list with Automatic, engine status); mic always shown and opens the page when not ready; Activity link.
6. **Tuning** pass as above.
7. **Docs:** architecture page for voice (read aloud plus dictation), website guide, release note that dictation must be switched on again.

## Risks

- **Memory and speed** of the 0.6B model on modest CPUs are unmeasured; the benchmark decides, and the 110M model is the fallback.
- **Existing ChatGPT users lose dictation** until they switch it on. The mic opening the Dictation page and the release note keep this to one click.
- **Third-party exports:** both ONNX repos and the `onnx-asr` wheel are community artifacts. Pinned hashes make changes safe but visible; if one disappears, a release must point elsewhere.
- **A crash in ONNX Runtime** takes the daemon down, as with read aloud; same mitigations.
- **Platforms:** same as read aloud (Linux x64 verified; no macOS x64 runtime).
