# `@nervekit/native`

TypeScript façades over one Rust N-API addon. Consumers import only the package root; raw bindings and prebuild paths are private.

## Layout

| Path                                                                                        | Contents                                                                                            |
| ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `native/src/{archive,files,git,image,monitor,process,sandbox,search,speech,transcription}/` | Plain Rust domain logic; N-API adapters live in each domain's `napi.rs`                             |
| `native/src/core/`                                                                          | Shared mechanisms: Tokio runtime, cancellation, admission permit, handle registry, error categories |
| `native/src/api/`                                                                           | Cross-domain composition (e.g. injecting Git reads into the monitor)                                |
| `src/<domain>/`                                                                             | Public façades and the domain's private `binding.ts`                                                |
| `src/binding/`                                                                              | Shared addon loader and the composed binding contract                                               |

Domains use only their own modules and `core`. `pnpm check:boundaries` (part of `pnpm check`) enforces this with a lexical scan; it does not resolve macros or `include!`.

## Domains

- **Process:** managed processes with bounded output, containment, inspection and termination. A permit is held for each process's lifetime; spawning at capacity rejects.
- **Git:** asynchronous repository, snapshot, ancestry and document reads via `gix`, with bounded output and categorized errors (`NativeOperationError`). Mutations stay with the Git CLI.
- **Monitor:** filesystem and Git change watching with bounded scopes, event coalescing and polling fallback. `close()` removes the handle and joins its worker. `syncTree` scopes watch a project recursively while skipping ignored directories (per-directory inotify watches on Linux, one recursive watch elsewhere), bounded by `maxTreeDirectories`.
- **Files:** ignore-aware project primitives exported as `files` (`isAvailable`, `listDirectory`, `createPathIndex`, `searchContent`), built on the `ignore` crate (`.gitignore`/`.ignore`/git excludes/global excludes, with or without a repo; `.git` always ignored). The path index walks in the background, publishes progressively, matches fuzzily with `nucleo-matcher` (UTF-16 positions) and updates through `applyChanges`. Content search uses `grep-*` with a parallel walk, binary skipping, windowed previews, and result/time budgets.
- **Image:** `image.prepareImage(data, options)` decodes the first frame of PNG/JPEG/GIF/WebP (pure Rust `image` crate, bounded input and decoder limits), fits it inside `maxDimension` without enlarging (Lanczos3), and re-encodes only when needed: PNG for PNG/GIF/WebP sources, JPEG for JPEG sources; over `maxBase64Bytes` it tries JPEG q85 (alpha flattened onto white), then shrinks by ×0.75 for a bounded number of attempts, else rejects. Sources already within limits and `acceptedFormats` return unchanged. Runs on a worker thread; provider limits live in the caller's policy.
- **Sandbox:** embedded QuickJS runtime for `quick_script`, one fresh runtime per script on a dedicated thread, bounded by memory, timeout, host-call and output limits. Scripts see only ECMAScript built-ins plus caller-bound output and async host calls; the caller owns which host methods exist and their authorization ([code mode](../../docs/architecture/code-mode.md)).
- **Speech:** local text-to-speech exported as `speech` (`isAvailable`, `loadKokoroEngine`). `misaki-rs` (no eSpeak) turns English text into phonemes (US lexicon for `a*` voices, British for `b*`); our Kokoro runner maps them to Kokoro v1.0 token ids, picks the voice's style row by token count and runs the model on the `ort` crate (CPU only). ONNX Runtime is **not linked**: `load-dynamic` opens the shared library from `runtimeLibraryPath` at run time (once per process; a different path later rejects). The minimum ONNX Runtime API is 1.17; 1.31.x is what the pack pins. Loading and synthesis run on libuv worker threads, one synthesis per engine (a concurrent call rejects as busy), text is capped at 4,000 characters per call, long passages are split at sentence ends above about 200 phoneme tokens (Kokoro's hard limit is 510), and cancellation (`AbortSignal`) and `close()` take effect between chunks. Words misaki does not know are spelled letter by letter when up to 5 letters, otherwise dropped. Tests: Rust unit tests plus an opt-in end-to-end test (`NERVE_SPEECH_E2E_DIR` = folder with the ONNX Runtime library, `model_quantized.onnx` and `voices/`; optionally `NERVE_SPEECH_E2E_WAV` to save the output).
- **Transcription:** local speech-to-text exported as `transcription` (`isAvailable`, `loadParakeetEngine`). Runs NVIDIA Parakeet TDT (0.6B v3, 110M) from a pack on the same process-wide ONNX Runtime environment as speech (`native/src/core/onnx.rs`: one library per process; both domains default to min(4, ceil(cores / 2)) intra-op threads via `default_threads`). Features come from the pack's NeMo preprocessor ONNX (`nemo80.onnx` / `nemo128.onnx`: `waveforms`, `waveforms_lens` → `features`, `features_lens`), then the encoder (`audio_signal`, `length` → `outputs` `[1, D, T]`, `encoded_lengths`) and a greedy TDT loop over `decoder_joint` (`encoder_outputs` `[1, D, 1]`, `targets`, `target_length`, `input_states_1/2` → `outputs` = token logits then duration logits, `output_states_1/2`; state advances only on non-blank tokens, at most 10 tokens per frame). `vocab.txt` is SentencePiece (`▁` starts a word, `<blk>` is blank). Input is 16 kHz mono PCM16 up to 8 minutes; clips over 30 s are cut at the quietest 100 ms frame between 20 s and 30 s of the remaining audio (constants in `transcription/chunk.rs`) and the chunk texts joined with a space. One transcription per engine (a concurrent call rejects as busy); cancellation and `close()` take effect between chunks and decode steps. Tests: Rust unit tests plus opt-in end-to-end tests (`NERVE_PARAKEET_E2E_DIR`, `NERVE_PARAKEET_E2E_RUNTIME`, `NERVE_PARAKEET_E2E_WAV`, optional `NERVE_PARAKEET_E2E_EXPECT`; Rust test `real_pack_transcribes_a_clip`, TS `test/transcription/parakeet.test.ts`) and a manual benchmark, `test/transcription/parakeet.bench.ts`.
- **Archive:** `archive.extractEntry` extracts exactly one named regular file from a `.tgz` (`flate2` + `tar`) or `.zip` (`zip`, deflate only) into an absolute destination through a temporary sibling and rename. Links and directories reject, nothing from the archive chooses a path, and the entry size is capped by `maxBytes`. Runs on a worker thread and honors `AbortSignal`.
- **Search:** in-memory lexical indexes for completion (below).

## Search

`createSearchIndex({ signal? })` creates a project-owned index of typed documents. Callers own IDs, kinds, permissions and freshness; native only matches and ranks.

```ts
const index = await createSearchIndex({ signal });
await index.update({
  upsert: [
    {
      id: "pr:271",
      kind: "pull-request",
      fields: [
        { key: "identifier", text: "271" },
        { key: "title", text: "fix memory leak" },
      ],
    },
  ],
  remove: [],
});
const { revision, items } = await index.query({ text: "271 fix", limit: 64 });
await index.close();
```

- **Updates** replace whole documents atomically and advance `revision` once. A failed update publishes nothing.
- **Queries** must match every term across a document's fields. Options: `kinds`, `limit` (default 64, max 256) and `documentIds` (at most 256, matched with the same rules; nothing non-matching is injected). An empty query returns neutral scores.
- **Results** return `lexicalScore` and per-field match `ranges` as UTF-16 half-open offsets into the original text. Ties prefer the shorter path, then ID.
- **Field weights:** `path` uses the file-path ranking; `name`/`identifier` 1.0, `title` 0.95, `description` 0.75. Context, usage and permission ranking belong to the caller.
- **Ordering:** one FIFO lane per index serializes updates and queries. Two separate queries are not atomic; compare their revisions.
- **Limits:** 200k documents, 400k fields, 64Mi UTF-16 source units, up to 32 fields per document, 32 terms per query. One active plus 32 waiting operations per index; updates also share a process-wide build gate (two active, 16 waiting). Exceeding a limit rejects; nothing is silently truncated. Limits bound logical input, not RSS.
- **Lifetime:** the creation signal owns the whole index. Aborting it or calling `close()` cancels active work, rejects queued work and frees memory on a native worker. Finalizers are only a fallback.

## Distribution and loading

Published installs get the addon from per-platform packages `@nervekit/native-<triple>` (optional dependencies of `@nervekit/desktop`; see [scripts/README.md](../../scripts/README.md)). The loader first `require`s that bare specifier, then falls back to `prebuilds/` and `prebuilds/local/` for development and CI. Skipped optional dependencies (`--no-optional`) or unsupported platforms produce an error naming the missing package.

## Development

```sh
pnpm build:native   # release addon into prebuilds/local
pnpm test           # TS façade tests + cargo test
pnpm check          # boundaries, tsc, cargo fmt + clippy
```

Benchmarks and their methodology: [`test/search/`](test/search/search-query.benchmark.md), [`test/benchmarks/`](test/benchmarks/git-refresh.benchmark.md) and the server's [completion benchmarks](../workbench-server/test/benchmarks/). Results are synthetic and from Linux x64 only.
