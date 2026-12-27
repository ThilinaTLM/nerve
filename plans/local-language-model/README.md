---
status: active
area: voice, native, conversations
---

# Local language model (titles and dictation cleanup on this computer)

A small language model on the daemon's machine writes conversation titles and cleans up dictated text, without a cloud provider. Stage 1 is built and collects real dictation clips for the benchmark (`crates/nerve-server/src/workbench/voice.rs`). Stages 2 and 3 start only after their [benchmarks](design.md#benchmark-and-acceptance) pass.

- [Stage 1](stage-1-clips.md): what the clip collection stores, and when it is removed.
- [Research](research.md): engines, models and the evaluation behind the decisions.
- [Design](design.md): runner, packs, server, guards, benchmark and risks.

## Problem

Two features would be better with a small language model that runs on the daemon's machine:

- **Conversation titles.** AI titles need a cloud model the user picks in settings. Users without a configured provider, offline users, and users who don't want prompts sent to a third party get only the rule-based title.
- **Dictation cleanup.** A transcript is inserted as spoken: filler words, false starts and self-corrections ("on Tuesday, no wait, Wednesday") stay in the prompt. Products such as Wispr Flow, Superwhisper and Handy pass the transcript through a language model for this. Nerve has nothing between the transcriber and the composer except the rule-based vocabulary correction.

Most users have no usable GPU, so both features must run acceptably **on CPU alone**. Like dictation and read aloud, the model must run in `@nervekit/native` and not as a separate server or program.

## Current state

- **Voice** ([architecture](../../docs/architecture/voice.md)): read aloud (Kokoro) and dictation (Parakeet) run in the daemon on one process-wide ONNX Runtime (`crates/nerve-media/src/onnx.rs`), loaded from the `onnxruntime` pack. A second ONNX Runtime in the process is not allowed. A native crash takes the daemon down. `crates/nerve-workspace/src/voice/on_demand.rs` provides lazy load, a busy guard and a 5-minute idle unload. Packs are pinned by URL and sha256 under `<NERVE_HOME>/packs/`.
- **Dictation output:** the transcription service returns `{ text }`. For local models, `vocabulary.rs` runs first. The app trims the text and appends it to the draft.
- **AI titles** ([conversation discovery](../../docs/architecture/conversation-discovery.md#titles)): opt-in (`conversationTitles.enabled`, `model: modelSelectionSchema | null`). Titles are generated once per new root conversation from the first user message. `prepareTitleInput` strips code and masks secrets, and the text is capped at 2,400 characters. `ConversationTitleService` calls `completeSimpleWithModel` with 2 running and 8 queued jobs, a 5 s deadline and 64 output tokens. `validateGeneratedTitle` rejects bad output. The rule-based title is shown immediately, so the AI title has no user-facing latency.

## Stages

| Stage                    | What                                                                                                                             | Ships                                                                                        | Gate to start the next stage                              |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| **1. Clip collection**   | Save the audio and raw transcript of every dictation under `<NERVE_HOME>/dictate-clips/` to build a real-dictation benchmark     | Staging only. Temporary, off unless `NERVE_DICTATE_CLIPS=1`, removed before a stable release | ≥ 200 usable clips imported into the devscribe benchmark  |
| **2. Dictation cleanup** | The fine-tuned [devscribe](research.md#models) model cleans transcripts on CPU, behind the [guards](design.md#dictation-cleanup) | Yes, opt-in                                                                                  | Benchmark bars for cleanup pass on the real-dictation set |
| **3. Local titles**      | A general Qwen model generates titles on the same native runner                                                                  | Yes, opt-in                                                                                  | Title bars pass                                           |

Stages 2 and 3 share the native decoder runner (built in stage 2), but they use different models: the cleanup model is a non-chat rewriter and cannot write titles.

## Decisions

| Question          | Decision                                                                                                                                                                     |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Scope             | One local text-generation engine with two consumers: dictation cleanup (stage 2) and AI titles (stage 3)                                                                     |
| Where it runs     | Daemon, in `@nervekit/native`; no separate server, no Node-side inference library                                                                                            |
| Inference         | Own decoder runner on the shared `ort` environment (no new runtime). `llama-cpp-2` is the fallback only if the benchmark rejects ONNX Runtime ([Engine](research.md#engine)) |
| Hardware          | CPU first: defaults are chosen by 4-thread CPU numbers. GPU is out of scope (the runtime pack is CPU-only today)                                                             |
| Models            | Shipped as packs of kind `text-model`, Apache-2.0 only. Cleanup: devscribe (S1-mini fine-tune, 0.6B). Titles: Qwen3.5 2B ([Models](research.md#models))                      |
| Decoding          | Greedy, with a max token count and stop tokens. No sampling, no constrained grammar: the output is validated, not repaired                                                   |
| Titles            | New local choice in the title model setting; the cloud path is unchanged                                                                                                     |
| Dictation cleanup | Separate opt-in setting, server-side after transcription, with a guarded fallback to the raw transcript                                                                      |
| Lifecycle         | `OnDemandEngine`: one loaded text model, one generation at a time, 5-minute idle unload                                                                                      |
| Schema            | No database change. Settings gain optional fields with defaults, so no migration                                                                                             |

## Open questions

- Stage 1: how many weeks of collection are needed for ~200 usable clips with the right mix (code, self-corrections, lists, short replies)? Should a second speaker turn it on?
- (Titles) Does the `onnx-community` Qwen3.5 2B text-only export (recurrent state I/O) run on ORT 1.31 at llama.cpp-like CPU speed? If not, the default falls back to Qwen3 1.7B, or the engine to `llama-cpp-2`.
- Should local titles be regenerated from the first few prompts (for example after the third), given that titles are generated once today?
- Should Qwen3.5 4B be offered as a slower "better titles" model?
- Must `local` be reserved as a provider id (`providerIdSchema`) so a custom provider can't collide with the local title selection?
- Should cleanup also accept a cloud model (same union as titles), or stay local-only?
- GPU (CoreML, DirectML or CUDA execution providers) needs a different runtime pack per platform. It is out of scope unless CPU numbers fall short.

## Tasks

- [x] Clip collection (stage 1): `dictateClipsPath`, the recorder in the transcription service, pre-correction text from the local engine.
- [ ] Collect clips. Done when: at least 200 usable clips are imported into the devscribe benchmark.
- [ ] Remove the clip collection code. Done when: it is gone before the next stable release, or when collection ends if that comes first.
- [ ] **Proof of concept:** decoder runner (tokenizer, fixed prompt format, generic cache I/O, int4 `MatMulNBits`/`GatherBlockQuantized`, prefix cache, `last_n`, greedy decode), benchmark on the devscribe pack and the title candidates. Go/no-go per stage.
- [ ] **Native:** finish the runner, napi façade, Rust tests on a tiny fixture model plus an opt-in test against the real packs.
- [ ] **Contracts:** `text-model` pack kind and catalog entries, the title model union, `transcription.cleanup`, the response `original`, engine status.
- [ ] **Server:** `LocalTextService`, local branch in `ConversationTitleService`, cleanup step with rules and guards, wiring and `reconcile`.
- [ ] **App:** local group on the Titles page, cleanup switch on the Dictation page, "Use original" on the dictation chip.
- [ ] **Tuning:** prompt-lookup decoding, deadlines, word limit, thread cap with conversations running.
- [ ] **Docs:** an architecture page (or a section in [voice](../../docs/architecture/voice.md)), [conversation discovery](../../docs/architecture/conversation-discovery.md) titles, website guide.

The tasks after the clip collection are done when the bars in [benchmark and acceptance](design.md#benchmark-and-acceptance) that they affect pass.
