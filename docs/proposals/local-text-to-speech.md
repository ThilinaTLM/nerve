# Proposal: local text-to-speech ("Read aloud")

Status: implemented, first iteration (delete this proposal once it has been tried and documented).

## Goal

Let the user hear an assistant message read aloud by a speech model that runs on their own machine: free, offline after one download, with no cloud account.

- **Entry points:** a speaker button in the action row under every finished assistant message (Copy · Quote · Read aloud), and a **Read aloud** item in the message's context menu. The sentence being read is highlighted. A player bar may come later and reuses the same server API and player.
- **Settings:** two **App** pages, **Dictation** (moved from Agent › General › Voice) and **Read aloud**. The user turns read aloud on, downloads a model, picks a voice and a speed.
- **Nothing bundled:** the installer stays the same size. Model weights _and_ the inference runtime are downloaded on demand into `<NERVE_HOME>/packs/`, a generic folder that later downloadable content (dictation models, other packs) reuses.
- **Server synthesizes, client plays:** synthesis runs on the daemon's machine; audio streams to whichever client asked (desktop, browser, phone over remote access) and plays there.

Out of scope for this step: local dictation, automatic reading of new replies, voice conversations, user-run speech servers. The design keeps seams for them (see [Room to grow](#room-to-grow)).

## Decisions so far

| Question       | Decision                                                                                                   |
| -------------- | ---------------------------------------------------------------------------------------------------------- |
| Folder name    | `packs/`                                                                                                   |
| Default model  | Kokoro v1.0, English (quantized ONNX, ~92 MB, plus 29 English voices)                                      |
| Settings page  | **App › Dictation** and **App › Read aloud**, one page each                                                |
| Where it runs  | Daemon synthesizes; the client plays, so phones and browsers work                                          |
| Other engines  | Not now; one engine interface and a tagged `engine` setting so a provider can be added later               |
| Inference      | Rust, inside `@nervekit/native`: `ort` with ONNX Runtime loaded from a pack, `misaki-rs` for pronunciation |
| Background job | No; the engine loads on demand and unloads when idle (see [below](#engine-lifecycle-not-a-background-job)) |
| Tables         | Small tables read row by row, larger ones described (see [rules](#rules))                                  |
| Inline code    | Identifiers split into words; commands and other code pointed at ("the command shown")                     |
| Warm-up        | None; the model loads on the first request                                                                 |
| Speakable text | Rule-based; no language model                                                                              |

## Model

**Kokoro-82M v1.0** (Apache-2.0) from [`onnx-community/Kokoro-82M-v1.0-ONNX`](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX). High quality for its size, faster than real time on an ordinary CPU, no GPU needed. v1.0 is newer and better than the v0.19 build sherpa-onnx packages.

| Pack                         | Files                                                                                          | Download | Notes                  |
| ---------------------------- | ---------------------------------------------------------------------------------------------- | -------- | ---------------------- |
| `kokoro-v1-en` (**default**) | `onnx/model_quantized.onnx` + 29 English voices (`af_*`, `am_*`, `bf_*`, `bm_*`, ~0.5 MB each) | ~107 MB  | US and British English |

Every file is downloaded on its own from a pinned Hugging Face revision with a pinned sha256, so the model pack needs no archive. `model_q8f16.onnx` (86 MB) is an alternative to compare by ear. More languages need another pronunciation converter (`misaki-rs` is English only), so they come later. Non-commercial weights (XTTS v2, F5-TTS) are excluded.

## Making Markdown speakable

Kokoro does **not** understand Markdown. It speaks whatever characters it gets: `**`, `|---|`, backticks and URLs are read out literally or turn into noise, and a 40-line code block would be read symbol by symbol. Coding replies are full of this, so a **speakable-text** step converts a message before synthesis. It is the part of this feature users will notice most.

### Approach

**Rule-based, on the Markdown tree.** Instant, free, offline, deterministic and unit-testable; the rules improve over time as we listen to real replies. The user can always select a passage and read just that.

Rewriting with a language model was considered and set aside. A small local model (for example Qwen3.5-0.8B through llama.cpp) is fast enough to stay ahead of speech, but it adds 1–2 s before the first sound, 0.5–1 GB of memory and a second runtime, and it can change what the assistant said. If the rules ever fall short, the narrow option worth trying is a model that only summarizes code blocks and large tables, with the rule description as fallback.

### Rules

Parse with the same Markdown parser the app renders with (`remark-parse`, already used by `ui-kit`), walk the tree, and emit plain sentences:

| Markdown                                                         | Spoken as                                                                                                                                                                                                                                                                                                                                                   |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Paragraphs, emphasis, bold                                       | The plain text                                                                                                                                                                                                                                                                                                                                              |
| Headings                                                         | A sentence on its own, with a pause after                                                                                                                                                                                                                                                                                                                   |
| Lists, task lists                                                | One sentence per item; `[x]` → "Done:", `[ ]` → "To do:"                                                                                                                                                                                                                                                                                                    |
| Block quotes                                                     | "Quote:" then the text                                                                                                                                                                                                                                                                                                                                      |
| Links                                                            | The link text; a bare URL → its host ("a link to github.com")                                                                                                                                                                                                                                                                                               |
| Images                                                           | Alt text if any, else skipped                                                                                                                                                                                                                                                                                                                               |
| Fenced code block                                                | Pointed at, not read: shell → "There's a command to run on screen." (or "There are commands…"); diff → "There's a code change on screen."; JSON/YAML/TOML/INI/env/XML → "There's a JSON snippet on screen."; known language → "There's a short Python example on screen." (≤ 10 lines, else without "short"); otherwise "There's a code example on screen." |
| Mermaid / diagram fence                                          | "There's a diagram on screen."                                                                                                                                                                                                                                                                                                                              |
| Small table (≤ 6 rows, 2–4 columns, short plain cells, a header) | What it relates, then row by row: "The table lists power for each type. Steam: coal. Electric: overhead wire." Wider: "Kokoro: size 103 megabytes, license Apache 2.0." A numbering first column gives "Row 1: …".                                                                                                                                          |
| Larger table                                                     | Described: "There's a table on screen with 12 rows, comparing name, size and license." (at most 4 headers, then "and more")                                                                                                                                                                                                                                 |
| Inline code: identifier or call                                  | Read as words, identifiers split, call parentheses dropped (`transcriptMenuModel` → "transcript menu model", `track_gauge_mm()` → "track gauge mm", `getURL` → "get U R L")                                                                                                                                                                                 |
| Inline code: command                                             | A program name first (`ls -la`, `git status`), a flag, or a leading `$ ` → "the command shown"; later ones in the same sentence "another command shown"                                                                                                                                                                                                     |
| Inline code: other code                                          | Expressions, snippets, long tokens → "the code shown", once per sentence                                                                                                                                                                                                                                                                                    |
| File paths                                                       | The file name only: `packages/contracts/src/settings.ts` → "settings dot ts"                                                                                                                                                                                                                                                                                |
| Common symbols in prose                                          | `->`/`=>` "to", `>=` "at least", `<=` "at most", `!=` "not equal to", `&&` "and"                                                                                                                                                                                                                                                                            |
| Units after a number                                             | km/h, mph, ms, KB–TB, %, °C/°F said in full ("300 kilometres per hour")                                                                                                                                                                                                                                                                                     |
| Emoji, HTML, footnote marks                                      | Dropped                                                                                                                                                                                                                                                                                                                                                     |
| Horizontal rule                                                  | A pause                                                                                                                                                                                                                                                                                                                                                     |

Sentence splitting happens after the conversion, so each streamed chunk is a natural sentence. The table limits are a starting point to tune by listening; there is no setting for them.

### Where it runs

The **client** converts Markdown to speakable text and sends plain text to the server. Reasons: the parser is already in the app, the selection to read lives in the client, and the server API stays a neutral "speak this text", which any later engine or provider can serve unchanged. The converter is a pure module (`features/voice/speakable-text.ts` in the app, with unit tests for each rule above). If a later server-side feature needs it (auto-read), it moves to a shared package.

## Where synthesis runs

On the daemon, in a new **speech** domain of `@nervekit/native` (Rust). One install serves every client, including the phone over remote access.

### Why Rust, and why not sherpa-onnx

- **sherpa-onnx 2.x dropped eSpeak NG** (GPL) and with it Kokoro's English pronunciation step: callers must now pass pronunciation (phonemes) in, and its suggested phonemizer is a Python package. So `sherpa-onnx-node` alone cannot turn text into speech for Kokoro English any more.
- **Pronunciation in Rust:** [`misaki-rs`](https://crates.io/crates/misaki-rs) (MIT) ports Misaki, the converter Kokoro was trained with: part-of-speech aware, numbers to words, US and British English. Built with `default-features = false` it has no eSpeak fallback and no GPL code.
- **Inference in Rust:** [`ort`](https://crates.io/crates/ort) (MIT/Apache, the standard ONNX Runtime binding). The model math runs in ONNX Runtime in every option, so Rust is not faster at the model itself; it gains sentence pipelining (convert the next sentence while the current one runs), exact thread control, direct streaming, no extra Node process, and the existing `@nervekit/native` build and distribution.
- **Our own Kokoro runner** (about 300 lines): phonemes to token ids, the voice style vector for the token count, one ONNX run per sentence (Kokoro takes at most 510 tokens), 24 kHz output. The Kokoros and `kokoro-tts` crates are references, not dependencies; the existing Kokoro crates are small or abandoned.
- **Alternatives considered:** the official `sherpa-onnx` crate (same pronunciation gap); `candle` through `any-tts` (pure Rust, Metal, but Kokoro output is still being tuned to the reference and likely slower on CPU; worth a benchmark later); `tract` (pure Rust ONNX, Kokoro operator support unverified); a separate `nerve-speech` program (crash-isolated, but another binary to sign and ship; not chosen).

### ONNX Runtime stays out of the installer

`ort` is built with **`load-dynamic`**: the addon does not link ONNX Runtime and loads the shared library (`libonnxruntime.so`/`.dylib`, `onnxruntime.dll`) from a path at run time. That library is the **runtime pack**: ONNX Runtime 1.31.0 from Microsoft's official `onnxruntime` CPU wheels on PyPI (a zip carrying the same standalone C API library as the release archives, 15–24 MB per platform), pinned by URL, size and sha256. Only the library file is kept from the wheel. `ort` rc.15 without an `api-N` feature needs ONNX Runtime ≥ 1.17. The addon itself grows only by the Rust code and the `misaki-rs` dictionaries (measure; the crate is ~9 MB, mostly embedded word lists).

### Running inside the daemon

The engine runs in the daemon process, so it follows the native package rules (`packages/native/AGENTS.md`):

- **Never on the Node thread:** loading and synthesis run on a dedicated native worker thread; the façade returns promises and an async stream of PCM chunks.
- **Bounded CPU:** ONNX Runtime intra-op threads capped (proposal: half the cores, at most 4) so a long reading does not starve conversations.
- **One synthesis at a time**, with a small admission queue; extra requests are rejected, not piled up.
- **Cancellation:** an abort signal stops work between sentences; `close()` frees the session off-thread.
- **Panics** in Rust become rejected promises (N-API boundary). A crash inside ONNX Runtime itself cannot be caught and would take the daemon down; this is the accepted cost of in-process inference (see [Risks](#risks)).

```mermaid
flowchart LR
  subgraph Client [App: desktop, browser or phone]
    Menu[Context menu: Read aloud] --> Speakable[Markdown → speakable text]
    Speakable --> Player[Speech player: Web Audio]
    Settings[Settings › App › Read aloud]
  end
  subgraph Daemon
    Route[speech route] --> Service[SpeechService]
    Service --> Engine{{SpeechEngine}}
    Engine --> Native["@nervekit/native speech: misaki-rs + ort"]
    PacksSvc[PackService: catalog, download, verify, remove]
  end
  Player -- POST text, stream PCM --> Route
  Settings -- packs.* / speech.status / settings --> Daemon
  Native -- dlopen + model files --> Home[(NERVE_HOME/packs/…)]
  PacksSvc -- writes --> Home
```

### Engine lifecycle: not a background job

[Background jobs](../architecture/background-jobs.md) are periodic **sweeps**: each run has a time limit, jobs run one after another, and a run that is still going is not started twice. The speech engine is the opposite: it waits for requests and must answer at once. Making it a job would mean a job that never ends or a job that only "keeps it alive". So it is an **on-demand service** owned by the speech domain:

- **Loads** on the first request (ONNX Runtime library, then the model); the first reading waits a second or two. No warm-up.
- **Stays loaded** while in use; **unloads after 5 idle minutes** (session dropped, memory returned). The runtime library stays loaded once opened; that is small.
- **Load failure** (missing or damaged pack, wrong library) → the request fails with a clear error pointing to Settings.
- **Status on the Read aloud page**: "Not loaded", "Loading model…", "Ready", with an **Unload** button. Not on the Jobs page.
- **Turning read aloud off** unloads the model.

What _could_ be a background job later: offering updates when the catalog pins newer packs. Not needed now.

## Downloadable content: `packs/`

A new top-level home folder for downloaded, versioned, verifiable content. It is neither authored (`agent/`), settings (`config/`), user state (`data/`) nor disposable (`cache/`: re-downloading 100 MB should never happen by accident).

```
packs/
  onnxruntime/1.31.0/
    pack.json              # written last: id, version, files, sha256, license
    libonnxruntime.so.1.31.0   # the variant's `library`
  kokoro-v1-en/1.0/
    pack.json
    model_quantized.onnx  voices/af_heart.bin …
```

Rules:

- **Catalog in code.** Packs are defined in `packages/contracts` (id, kind, version, platform, URL, size, sha256, license, display text, required packs: a model pack requires the runtime pack). No remote catalog: new or updated packs ship with Nerve releases, and nothing executable is fetched that a release did not pin.
- **Installed = valid `pack.json`.** No database rows and no settings entry record installation; state is read from the folder. A folder without `pack.json` is an interrupted install, removed by the startup scan.
- **Atomic install.** Download each file to `packs/.staging-<id>/` (resume with HTTP `Range` when possible), verify its sha256, write `pack.json`, rename into place. Remove an old version only after the new one is in place and unused.
- **Removal** unloads the speech engine if it uses the pack.
- **One download at a time**, cancellable; progress published as events so every open Settings view (and the phone) shows it. A model download also shows in the Activity inbox (progress, **Cancel**, **Retry** after a failure, a link to the Read aloud page); its runtime has no entry of its own.
- **Integrity over trust prompts.** Pinned hashes mean no extra consent step; the Settings card states size, source and license before download.
- **Archives only for the runtime.** Model files are single downloads. The runtime wheel is a zip; `@nervekit/native` `archive.extractEntry` extracts the one named regular file (supports `.tgz` and `.zip`), with size limits and no path from the archive used as-is. No mirror of upstream files.

## Settings

### Dictation and Read aloud pages

Two App pages, side by side in the App group (`workbench`, `notifications`, `dictation`, `read-aloud`, `suggestions`), so the two features are clearly apart. Both have the same shape: a first section that says where the feature runs and holds its model, then a section of options. Old links to the `voice` page and to Agent › General › Voice open **Dictation**.

- **Dictation**: section **Dictation** (audio goes to OpenAI through the ChatGPT sign-in; a warning with **Sign in** only when that sign-in is missing; the model), then **Hints** (languages, vocabulary; details in info tooltips).
- **Read aloud**: the enable switch sits in the page header. It can only be turned on once the model is installed: until then it is off and disabled, with a notice and **Download**. Starting a download saves `enabled: true` with that engine, so the feature turns on when the download finishes even if Settings was closed; while it downloads the switch shows on but disabled, and **Cancel** (model row) turns it off. Section **Model** (runs on this computer; the model card: size with its runtime, license, "Hugging Face" with the full URL in a tooltip; **Download** → progress with **Cancel** → **Installed** with disk use and **Delete**, which asks first and turns read aloud off; engine status with **Unload**). Section **Playback**, always shown: voice with **Preview** (needs read aloud on), speed 0.5×–2×, **Highlight while reading**. An unknown model id in `ui.json` falls back to the default model's card.

### Stored settings

In `config/ui.json` next to `transcription` (no database change). Added with a schema default, so existing homes need no migration step:

```ts
speech: {
  enabled: boolean;                                // default false; takes effect only while the model is installed
  engine: { kind: "local"; pack: string } | null;  // tagged so other kinds can be added
  voice: string | null;                            // engine-specific voice id
  speed: number;                                   // 0.5–2.0, default 1.0
  highlight: boolean;                              // default true: highlight the sentence being read
}
```

`transcription` keeps its key and shape; moving its page needs no data change.

## Reading a message

**Action row** (`MessageActions`) under every assistant message once it has finished streaming: **Copy** (the message Markdown), **Quote** (the whole message into the composer), and the speaker, which shows the reading state:

- not set up → speaker labelled **Set up read aloud**, opens Settings › App › Read aloud (desktop; on phones the button is hidden until read aloud is on, since it is set up from desktop);
- ready → **Read aloud** (disabled until the message is saved);
- preparing → spinner; reading → animated bars, **Stop reading**;
- failed → warning icon with the error; opens Read aloud settings.

**Context menu** (`transcriptMenuModel`), assistant `message` targets, offers the same: **Set up read aloud** (desktop, not set up), **Read aloud** (the selection if there is one, otherwise the message), **Stop reading**. Both entry points share one set of handlers.

**Streaming:** `POST /api/speech/synthesize { text, voice?, speed? }` (user-only operation, like `/api/transcription/audio`). The service splits sentences, synthesizes them one by one through the native engine and streams raw PCM: a small header (sample rate, format), then per sentence a `mark` frame (`[start, end)` character offsets into the request text) followed by its length-prefixed Int16 `pcm` frame. Aborting the request stops synthesis between sentences.

**Highlight while reading:** `speakableReading` returns the speech text with segments, each pointing at its top-level rendered block and, for prose, the visible source sentence. The player follows the audio clock and maps the playing mark to segments; the message highlights that sentence with the CSS Custom Highlight API (`::highlight(read-aloud)`, no DOM change), and outlines a code block, table or diagram as a whole while its summary is spoken. Without `CSS.highlights`, prose falls back to the whole block. Kokoro gives no word timings, so highlighting is per sentence. Known limits: a sentence repeated in one block highlights its first occurrence; no scroll-into-view yet.

**Player** (app, one per window):

- Creates or resumes its `AudioContext` **inside the menu click**, before the request. Mobile Safari and Chrome only allow audio started by a user gesture.
- Schedules each chunk as it arrives, so playback starts after the first sentence, not after the whole message.
- Plays one message at a time; starting another stops the current one. The message's speaker button shows that it is reading; Escape or closing the conversation stops it.
- Errors (engine failed to load, pack damaged) show on the message's speaker button (desktop has no toasts) and link to Settings.
- Phones: playback stops when the browser tab is backgrounded or the screen locks. That is accepted for now; background playback would need a media element and Media Session support.

## Reading a document

The Markdown preview tab (`FilePane` → `MarkdownPreviewPane`) reads the rendered document with the same player, speakable-text rules and highlighting. Only when read aloud is ready; transcript replies keep their action-row speaker and get no player bar.

- **Control:** one floating toolbar at the pane's bottom-end corner, in every rendered Markdown preview (revealed on hover on desktop while idle, always shown on phones). It always has **Scroll to top** and **Scroll to bottom** (disabled at that end). When read aloud is ready it adds a speaker that starts at the first top-level block on screen (block 0 when not scrolled). While this document reads, the speaker becomes the player: previous paragraph, pause/resume (spinner while preparing), next paragraph, speed (the Settings choices; changing it saves the setting and restarts at the current block), stop, followed by the scroll buttons. The preview has extra bottom padding so its end clears the bar.
- **Context menu** on the preview: **Read from here** (the block under the pointer), **Read selection** and **Copy selection** with a selection; **Set up read aloud** on desktop when it is not ready.
- **Following:** the pane scrolls smoothly to keep the read point between 20% and 70% of its height. A manual scroll (wheel, touch, keys, scrollbar) stops following and adds **Back to reading** at the start of the same bar (the scroll buttons count as a manual scroll); reading continues.
- **Tabs:** one reading app-wide, keyed by source (`message` id or `document` key `file:<tabId>`). Switching tabs keeps reading; the file's tab shows the reading bars ("Reading aloud · click to return"). Closing the tab, or a change of the displayed Markdown (draft edit or reload), stops it with "Stopped reading: the document changed."
- **Long documents:** the reading from the start block is cut at block boundaries into pieces (a short first piece for a quick start, then about 2,200 characters). Pieces are requested one at a time, the next once the previous is audible, and scheduled on one audio clock so they play without gaps; mark offsets are per piece. No overall length limit (long replies use the same path).
- **Pause** suspends the `AudioContext`; nothing is synthesized again. **Previous/next** move by paragraph (headings are skipped, but landing on a section's first block starts at its heading); more than 2 s into a block, previous restarts it.
- **Frontmatter** is not spoken; it still counts as a rendered block so block indexes line up. A truncated preview reads what is loaded.
- **Chunking:** the server merges short fragments only within a line, so a heading is never in the same chunk (and highlight) as the sentence before it.

## Room to grow

Kept simple now, with seams that make later changes local:

- **`SpeechEngine` interface** on the server (`synthesize(text, options, signal) → AsyncIterable<PcmChunk>`, `voices()`, `status()`). One implementation now (local native Kokoro). A user-run server (Speaches, Kokoro-FastAPI, OpenAI-compatible `/v1/audio/speech`) would be a second implementation plus a new `engine.kind`; route, player and menu do not change.
- **Neutral API:** the route takes plain text, so the speakable-text rules can change without touching engines.
- **Packs** are generic, and dictation can share the runtime: [`transcribe-rs`](https://crates.io/crates/transcribe-rs) (MIT) and `parakeet-rs` run Parakeet, Moonshine and others on `ort`, so local dictation adds a model pack and a `transcription` engine alongside the current ChatGPT one, on the Dictation page.

## Work breakdown

1. **Contracts:** pack catalog and install-state schemas; `speech` settings; synthesize request; `packs.*` and `speech.status` operations and events.
2. **Native, `speech` domain:** `ort` (`load-dynamic`) + `misaki-rs` + Kokoro runner; façade with load, voices, streaming synthesize, cancel, close; thread and admission limits; Rust tests on a tiny fixture plus an opt-in test against the real pack.
3. **Native, archives:** extract one named file from `.tgz`/`.zip`, with limits.
4. **Server, `packs` domain:** catalog, startup scan, download/verify/install/remove, progress events. Add `packs/` to the storage paths and `docs/architecture/storage.md`.
5. **Server, `speech` domain:** `SpeechEngine`, lifecycle (load on demand, idle unload, status), sentence split, streaming route.
6. **App:** speakable-text converter with tests; Dictation and Read aloud pages; menu item; player.
7. **Website docs:** a short Read aloud guide (privacy: nothing leaves the machine; disk and memory use; what is skipped in code-heavy replies).

Rough size: medium to large. Steps 3–4 are reusable for every later downloadable feature; step 2's runtime is reused by local dictation.

## Risks

- **A crash inside ONNX Runtime takes down the daemon** and every running conversation with it. Mitigations: pinned, widely used ONNX Runtime builds; CPU provider only; input bounded per sentence; one synthesis at a time. If it shows up in practice, the native code can move into a separate program behind the same façade.
- **macOS signing.** The daemon runs as the Electron binary. If the app ships with a hardened runtime and library validation, it will refuse to load Microsoft's `libonnxruntime.dylib` (another team's signature). Check before building; the fix is the `com.apple.security.cs.disable-library-validation` entitlement.
- **Platforms:** ONNX Runtime 1.31 has no macOS x64 build (read aloud is unavailable on Intel Macs); the macOS wheel needs macOS 14 and the Linux wheels glibc 2.28. Only Linux x64 has been built and run so far.
- **`ort` is a release candidate** (2.0.0-rc.15). Pin exactly; the ONNX Runtime pack version must match what `ort` expects.
- **Unknown words:** `misaki-rs` without eSpeak marks words it does not know instead of guessing. Add our own fallback (spell short unknown tokens letter by letter); the speakable-text rules already split code identifiers into known words.
- **Addon size:** `misaki-rs` embeds its dictionaries, so every install grows by a few megabytes. Measure in step 2.
- **Memory:** a few hundred MB in the daemon while the model is loaded; the idle unload bounds it.
- **Upstream URL changes:** pinned hashes make failures safe but visible; a release fixes the catalog.

## Open questions

None at the moment.
