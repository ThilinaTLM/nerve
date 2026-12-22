# Native read aloud (GPUI client)

**Status:** Proposed · **Labels:** feature, voice, native, desktop-gpui

> Read aloud for assistant messages and Markdown previews in the GPUI client (`packages/desktop-gpui`): playback of the daemon's speech stream, with sentence highlighting. Setting it up is already native; playing it is not. Nothing here changes the daemon or the database.

## Problem

The web app reads assistant replies and Markdown previews aloud with the daemon's local speech model. The GPUI client can download the model and change the settings, but has no action that speaks.

## Current state

- **Daemon:** splits sentences and synthesizes ([Voice architecture](../architecture/voice.md#read-aloud-text-to-speech)). `POST /api/speech/synthesize` (`workbench-server/src/adapters/http/routes/speech-routes.ts`) takes plain text, voice and speed and streams frames: a header with the sample rate, then per sentence a `mark` (`[start, end)` in **UTF-16** units) and 16-bit mono PCM (`contracts/src/domains/speech/speech-stream.ts`). It synthesizes one request at a time and rejects another as busy.
- **Web client** (`workbench-app/src/lib/features/voice/`), most with tests to port:
  - `speakable-text.ts`, `speakable-prose.ts`, `speakable-code.ts`: Markdown to speakable segments;
  - `reading-pieces.ts`, `piece-gate.ts`: long text requested in pieces;
  - `speech-playback.ts`, `speech-player.svelte.ts`: playback;
  - `read-aloud-highlight.ts`, `read-aloud-follow.ts`: highlight and scrolling;
  - `read-aloud-ready.ts`: when the action shows (switched on and a model chosen);
  - `views/ReadAloudSettings.svelte`: voice preview. Documents are read through `app/composition/centers/document-read-aloud.svelte.ts`.
- **GPUI client, already there:**
  - Settings › Read aloud (`nerve-app/src/settings/speech/read_aloud.rs`): switch, model download and removal, engine state, voice, speed, highlight. It opens with "This app can't read aloud yet" and has no voice preview.
  - `speech.status`, `speech.unload` and `speech.changed` are exported and used (`settings/speech/catalog.rs`).
  - Audio output: `rodio` 0.23 (over `cpal`) in `media/pcm.rs`, where `AudioOutput` plays a bounded feed of PCM chunks with pause, a position clock, and a silent stand-in without a device.
  - HTTP calls use `ureq` in `nerve-client/src/http.rs`, which already reads bodies in chunks.
- **GPUI client, missing:** the synthesize call, speakable text, a player and the message and preview actions.

## Goals

1. Read aloud on assistant messages and Markdown previews, with Pause, Resume and Stop as on the web.
2. Long text plays without gaps or a length limit.
3. The sentence being read is highlighted when the setting is on, and the view follows while the user has not scrolled away.

## Non-goals

- Reading other files, tool output or user messages.
- Other engines or languages.
- Daemon, protocol or schema changes.

## Design

- **Speakable text:** a Rust port of the three web modules with their rule tests. Segments map to top-level `MarkdownDoc` blocks by index.
- **Synthesis:** `nerve-client` gains a blocking `synthesize` on a background thread that decodes frames as they arrive and can be dropped to cancel.
- **Long text:** port the piece rules; request one piece at a time and feed them all into one open audio feed, so there is no gap between pieces.
- **Player:** one per app, keyed by message or file tab, on `AudioOutput` moved from `media/` to a shared audio module, which the notification sounds of [native-notifications.md](native-notifications.md) use too (neither blocks the other). Starting another reading stops the first; Stop releases the device.
  - Marks are converted from UTF-16 offsets to byte offsets, and each mark's start time is the number of samples before it, compared with the output's clock.
  - Speed is applied by the daemon, not by the output. Changing voice or speed restarts the current block, as on the web.
- **No audio device:** say so instead of using the silent stand-in.
- **Highlight and follow:** a highlight range on the rendered block; the text is not changed. Follow ports `read-aloud-follow.ts` onto the transcript and preview scroll controllers.
- **Actions:** shown when read aloud is switched on and has a model, updated on `speech.changed` and settings changes. The playing state is a small view of its own so it does not re-render the transcript. Errors, including busy, go to notifications.
- **Settings page, once playback works:**
  - remove the "can't read aloud yet" note;
  - add the web's voice preview button, disabled until the model is installed and switched on;
  - turning read aloud off or deleting the model stops the reading;
  - the existing hint about the speaker button under replies and previews becomes true.

## Contract additions

Export the synthesize request and the stream header and error shapes in `packages/contracts/scripts/export-native-client-schema.ts`. The binary framing is decoded by hand.

## Work breakdown

1. **Stream and player:** `synthesize` and the decoder with tests on recorded frames; the shared audio module and player. Its first use is the **voice preview** on the settings page, and the page's note goes.
2. **Speakable text and pieces:** the ports with the web's test cases.
3. **Messages:** the action, its states and errors.
4. **Highlight and follow** in the transcript.
5. **Markdown previews:** action, highlight and follow in the file tab.

## Acceptance

- The voice preview speaks in the selected voice.
- A long reply plays without gaps; Pause and Resume continue at the same spot; Stop frees the device.
- The highlight follows sentence by sentence, including text with emoji or non-Latin characters before it.
- Starting another reading stops the first.
- Ported speakable-text and decoder tests pass.

## Open questions

None. Still unproven: how quickly `rodio` output starts and follows a device change under PipeWire and PulseAudio. Step 1 checks it through the voice preview before the rest is built.
