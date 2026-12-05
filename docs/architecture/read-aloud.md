# Read aloud (local text-to-speech)

Assistant replies and Markdown previews are spoken by Kokoro, an English speech model that runs on the daemon's machine. User behavior is in the [Images and voice guide](../../packages/website/src/content/docs/guides/images-and-voice.md).

## Where each part runs

| Part                        | Runs in                                                                   | Why                                                                                                                |
| --------------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Markdown → speakable text   | App, `features/voice/speakable-text.ts`                                   | The parser, the selection and the rendered blocks are in the client; the server API stays "speak this plain text". |
| Sentence split, synthesis   | Daemon `domains/speech` → `@nervekit/native` speech (`ort` + `misaki-rs`) | One install serves desktop, browser and phone; audio streams to whichever client asked.                            |
| Playback, highlight, follow | App, the `speechPlayer` singleton (one per window)                        | Audio must start inside the user's click (mobile browsers), and only the client knows the DOM.                     |
| Model and ONNX Runtime      | `<NERVE_HOME>/packs/`, downloaded on demand ([storage](storage.md#packs)) | The installer does not grow; nothing is fetched that a release did not pin by sha256.                              |

## Rules

- **Speakable text is rule-based, no language model.** An LLM rewrite adds latency, memory and a second runtime, and can change what the assistant said. Improve the rules (tested per rule in `speakable-text.test.ts`) by listening to real replies.
- **The synthesize API takes plain text** and returns a stream of `mark` frames (`[start, end)` offsets into the request text) each followed by its PCM frame ([`speech-stream.ts`](../../packages/contracts/src/domains/speech/speech-stream.ts)). New engines (for example a user-run OpenAI-compatible server) implement `SpeechEngine` and a new `engine.kind`; route, player and menus stay unchanged.
- **The engine is an on-demand service, not a [background job](background-jobs.md):** it loads on the first request, synthesizes one request at a time (a concurrent one is rejected as busy), and unloads after 5 idle minutes or when read aloud is turned off. Native work never runs on the Node thread, and ONNX Runtime threads are capped so a reading does not starve conversations.
- **`speech.enabled` means "the user wants it"**; it takes effect only while the model pack is installed. Starting a download saves `enabled: true`; cancelling or deleting saves `false`. Installation state is the pack folder, never a setting or a row.
- **One reading app-wide, keyed by source** (message id, or `file:<tabId>` for a document). Long text is cut at block boundaries into pieces requested one at a time and scheduled on one audio clock, so there is no length limit and no gap. Pause suspends the `AudioContext`; nothing is synthesized again.
- **Highlighting uses the CSS Custom Highlight API** (`::highlight(read-aloud)`), never DOM changes to rendered Markdown. Segments point at top-level rendered blocks by index, so anything rendered as a block (including frontmatter, which is not spoken) must keep its index. Kokoro has no word timings: highlight is per sentence.
- **The server never merges sentence fragments across lines**, so a heading is never in the same chunk, and highlight, as the text before it.

## Change risk

| Area                                     | Risk   | Why                                                                                      | Required care                                                               |
| ---------------------------------------- | ------ | ---------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Native engine, ONNX Runtime version      | High   | A crash inside ONNX Runtime takes the daemon and every conversation down; `ort` is an RC | Pin `ort` and the runtime pack together; CPU provider only; bounded input   |
| Pack catalog (URLs, sizes, sha256)       | Medium | A wrong pin fails every install                                                          | Download and verify the real files before changing a pin                    |
| Block indexing between text and renderer | Medium | Highlight and "Read from here" land on the wrong block                                   | Keep `speakableReading` blocks in step with the rendered top-level children |
| Speakable-text rules                     | Low    | Only changes what is heard                                                               | A unit test per rule                                                        |

Platform limits: only Linux x64 has been built and run. ONNX Runtime 1.31 has no macOS x64 build; on macOS, a hardened runtime with library validation would refuse Microsoft's signed `libonnxruntime.dylib` (needs `com.apple.security.cs.disable-library-validation`). Local dictation is expected to reuse the runtime pack with its own model pack and `transcription` engine.
