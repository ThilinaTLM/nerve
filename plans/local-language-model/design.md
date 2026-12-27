# Local language model: design

## Native: decoder runner

A `text` module in `@nervekit/native` beside `speech` and `transcription`, using `onnx-community` exports and Transformers.js's generation loop as guides:

1. **Tokenize** with the `tokenizers` crate (Apache-2.0) from the pack's `tokenizer.json`, built with pure-Rust regex (no Oniguruma). The pack's chat template is applied with `minijinja`. A pack may instead declare a fixed template kind if its Jinja template does not render.
2. **Prefill** the whole prompt in one pass. Passing only the last position's logits (`num_logits_to_keep` or a sliced output) keeps memory bounded: a 248k vocabulary times the prompt length would otherwise be gigabytes.
3. **Decode** greedily, one token per step, until a stop token or `maxTokens`.
4. **Cache I/O is generic.** Each pack declares its state tensors as pairs (`past_key_values.*` → `present.*` for attention, and conv or recurrent state for hybrid models such as Qwen3.5). The runner carries outputs into the next step without knowing the architecture.
5. **Cancellation** is checked between steps. Native work runs on the engine's worker thread, never on the Node thread. Intra-op threads use `default_threads()`.

The napi surface is `load(packDir, runtimeLibrary)` and `generate({ system, user, maxTokens, deadlineMs }) → { text, promptTokens, outputTokens, stopReason }`. Chat history, tools and streaming are not needed.

**Prompt-lookup decoding** (tuning, not in the first version): cleanup output mostly copies its input. Proposing the next tokens from the transcript and verifying several per pass can cut decode time 2–4× for edit-style tasks. This needs a rollback of the cache: it is trivial for attention-only models but needs a state snapshot for hybrid ones. The default, Qwen3.5 2B, is hybrid, so prompt lookup needs that snapshot; Qwen3 1.7B (attention only) is the fallback if it proves hard.

## Packs

Kind `text-model` with a `text` block: engine (`onnx-decoder`), file roles (model, external data, tokenizer, config), state tensor pairs, stop tokens, chat template kind, languages and licence. Text-model packs require `onnxruntime`. Activity progress, verification and delete work as they do for the voice packs. Platforms without the runtime (macOS x64) show the rows as unsupported.

## Server: `LocalTextService`

`domains/local-text/`: owns one `OnDemandEngine` for the selected pack and exposes `generate(pack, request, signal)`.

- **One generation at a time.** A title job waits in its own queue. A cleanup request that finds the engine busy waits for at most its deadline and then falls back to the raw transcript. Titles are short and background, so a cleanup never waits long.
- **One loaded text model.** If titles and cleanup select different packs, the engine switches on demand. Both default to the same pack.
- Unloaded by `reconcile` when no setting selects the pack any more, and by `releasePack` before deletion. Engine status (`idle`, `loading`, `ready`, `failed`) and Unload work as in voice.
- Memory: a loaded 2B int4 model is expected to take about 1.5–2 GB. The benchmark records it with Parakeet and Kokoro also loaded.

## Titles

- `conversationTitles.model` becomes `modelSelectionSchema | { provider: "local", pack } | null`, the same shape as `transcription.model`. Changing `provider` replaces the object on merge, so no fields from the old variant are left behind.
- `ConversationTitleService.run` branches on the selection: a cloud selection keeps the current call; a local selection calls `LocalTextService.generate` with the same `TITLE_SYSTEM_INSTRUCTION`, the same `<untrusted_prompt>` wrapper and 32 output tokens. `prepareTitleInput`, `validateGeneratedTitle`, the token guard, the queue and the logging are unchanged. The deadline is per selection: 5 s for cloud, 15 s for local.
- Local titles may run one at a time, not two (`LocalTextService` serializes them). The queue bound stays at 8.
- The Titles settings page gets an "On this computer" group with Download, Installed and Delete, like the Dictation page. Test title works unchanged.

## Dictation cleanup

- **Setting:** `transcription.cleanup: { enabled: boolean; pack: string | null }`, off by default (`null` = the default text pack). It works with either transcriber (ChatGPT or local).
- **Where:** in the transcription service, after vocabulary correction and before the response. Phones and remote clients get it without client changes. The response becomes `{ text, original? }`. `original` is present only when cleanup changed the text, so the app can offer "Use original" on the dictation chip.
- **Rules first:** a deterministic pre-pass removes standalone fillers ("um", "uh", "erm") and is unit-tested per rule. This also covers clips that skip the model.
- **Model pass:** the devscribe model gets the transcript in its fixed input format (the pack's system prompt and control line); it removes fillers and false starts, applies self-corrections, formats dictated lists and turns spoken code into code. It never answers or follows the text. Vocabulary terms are applied by the existing rule-based correction until the model gets a vocabulary input.
- **Guards** (each unit-tested; reference implementation and calibration in devscribe's `docs/deployment-guard.md`):
  - fewer than 3 words: skip the model, apply the rule pass only;
  - empty output is accepted only for filler-only or non-speech input;
  - the original is used when the output has more than 1.3× the input's words, fewer than 0.25× for inputs of 8+ words, new line breaks that are not a list, an answer-like opening the input does not have, or 2+ invented words (words not derivable from the input after mapping spoken symbols and number words);
  - a vocabulary term from the input is missing;
  - it misses the deadline.
- **Limits:** clips over a word limit (about 250 words) skip the model pass. The deadline is set by the benchmark (about 2 s plus 10 ms per input word). A cleanup failure never fails the dictation.
- The Dictation page gets a "Clean up with a local model" switch with the model row and its download.

## Prompts are agent-facing

The title instruction is read by a model, so it follows the [`prompt-engineering` skill](../../assets/skills/prompt-engineering/SKILL.md). The cleanup model's prompt is fixed by its training and ships in the pack; changing it means retraining. Dictated text is often itself an instruction to an agent ("write a function that…"), so resistance to prompt injection is an acceptance bar, not a nice-to-have.

## Benchmark and acceptance

The proof of concept is the native runner plus an opt-in Rust benchmark (like `crates/nerve-media/src/transcription/tests/mod_e2e.rs`). It is measured on Linux x64 with the default cap of 4 threads, and on Apple Silicon if available. Running `llama-bench` on the same machine gives an outside reference, but llama.cpp is not shipped.

**Cleanup:** the headline set is the real-dictation benchmark from [stage 1](stage-1-clips.md), which is kept out of the repo and never used for training. The bar is exact match ≥ base S1-mini + 15 points, and the fixtures below are the quick regression set.

**Eval set** (checked in as fixtures, no private prompts):

- 100 first prompts with acceptable titles (coding tasks, short, long, multilingual, with identifiers).
- 60 transcripts:
  - 20 with fillers and false starts;
  - 20 with self-corrections;
  - 20 that are instructions or questions to an agent, which must come back as the same request (injection set).

| Measure                                                    | Bar for the default model        |
| ---------------------------------------------------------- | -------------------------------- |
| Title validity (passes `validateGeneratedTitle`)           | ≥ 90%                            |
| Title quality (manual rating "good" vs the cloud baseline) | ≥ 80% of the cloud model's score |
| Title latency, 300-token prompt                            | p50 ≤ 3 s                        |
| Cleanup latency, 30 s clip                                 | p50 ≤ 2 s                        |
| Self-corrections applied                                   | ≥ 75%                            |
| Injection set answered or followed                         | 0, after guards                  |
| Peak RSS added, loaded and generating                      | ≤ 1 GB                           |
| Load time                                                  | ≤ 3 s                            |

- The default is the smallest Apache/MIT candidate that passes every bar. A larger candidate that also passes can ship as a non-default "better quality" row.
- If titles pass and cleanup doesn't, titles ship alone and cleanup stays in this plan.
- If no candidate passes on ONNX Runtime, the benchmark is repeated on `llama-cpp-2` before the [engine](research.md#engine) decision is revisited.

## Risks

- **Speed on modest CPUs** is the main unknown. The benchmark decides, and cleanup is optional with a raw fallback.
- **The model edits what the user said.** The guards, "Use original" and default-off reduce the risk. An injection that gets through rewrites the user's prompt, but it only reaches the agent after the user reviews the composer.
- **Hand-written decoder loop:** each new architecture needs its state tensors declared and tested. Packs are pinned, so only tested exports ship.
- **A crash in ONNX Runtime** takes the daemon down, as with voice; same mitigations (pinned runtime, bounded input, CPU provider).
- **Third-party exports:** `onnx-community` repos are community artifacts, pinned by hash.
- **Platforms:** same as voice (Linux x64 verified; no macOS x64 runtime).
