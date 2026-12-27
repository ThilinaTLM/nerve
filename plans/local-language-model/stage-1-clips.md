# Stage 1: dictation clip collection (temporary, opt-in)

**Why:** every cleanup number so far comes from synthetic or hand-written transcripts. The model must be judged on real dictation, recorded through Nerve's own pipeline (the same 16 kHz trimmed WAV, the same int8 Parakeet v3), so the benchmark measures what users get. Nerve keeps no dictation audio or text today: the clip lives in memory and is discarded after transcription.

**Scope:**

- Merged to `main` and may ship in staging releases, but does nothing unless the daemon runs with `NERVE_DICTATE_CLIPS=1`. Nobody else's dictations are recorded. The code is removed before the next stable release, or when collection ends if that comes first.
- Captures **every** dictation that reaches the server, local or ChatGPT, including empty results. Silent clips that the app skips (`trimAudioActivity`) never reach the server, so they are not captured.
- Never uploads anything. Capture must never delay, change or fail a dictation: files are written after the response is produced, and write errors are logged and ignored.

**Storage:** `<NERVE_HOME>/dictate-clips/` (a new `dictateClipsPath` beside `packsPath`; outside `data/`, so it is not in storage backups or migrations). One pair per clip, named by UTC time and a random id:

```
dictate-clips/
  20261208T101523Z-3f9c.wav    # the uploaded WAV exactly as received (16 kHz mono PCM16, after the app's trim)
  20261208T101523Z-3f9c.json
```

```json
{
  "id": "20261208T101523Z-3f9c",
  "createdAt": "2026-12-08T10:15:23.412Z",
  "nerveVersion": "…",
  "durationMs": 7420,
  "provider": "local",
  "model": "parakeet-tdt-0.6b-v3",
  "packVersion": "1.0",
  "rawText": "<native Parakeet output, before vocabulary correction>",
  "text": "<text returned to the app>",
  "vocabularyTerms": 3,
  "languages": ["en"],
  "error": null
}
```

- `rawText` is the native engine's output before `correctVocabulary`, which is what the cleanup model will receive in stage 2 if the vocabulary moves into the model. `text` is what was actually inserted. For ChatGPT clips `rawText` equals `text`; the benchmark re-transcribes their audio with the local Parakeet v3 so all benchmark transcripts come from one engine.
- `error` holds the error code when transcription failed (for example `EMPTY_TRANSCRIPTION`): those are the non-speech clips the benchmark needs.
- Vocabulary terms are counted, not copied.

**Hook:** the transcription service (`crates/nerve-workspace/src/voice/transcription.rs`) has the validated upload and the result for both providers. `LocalTranscriptionEngine.transcribe` returns the pre-correction text next to `text` (`rawText`); the HTTP response still carries only `text`. A small `DictationClipRecorder`, created only when `NERVE_DICTATE_CLIPS=1`, writes the pair after the response settles. Cancelled requests are not recorded. No contract, setting, schema or UI change.

**Privacy:** the folder holds the user's voice and whatever they dictated, possibly secrets. Clips are reviewed by hand before any of them enter the benchmark. Clips with secrets, customer or personal data are deleted, not edited. Deleting the folder removes everything.

**Exit:** the devscribe benchmark importer copies the reviewed clips (FLAC + raw transcript) into its own store, where targets are written by hand (devscribe `docs/real-dictation-benchmark.md`; the devscribe repository is not public yet). Then the code and the folder are deleted. The clips are evaluation-only data: never used for training or tuning.
