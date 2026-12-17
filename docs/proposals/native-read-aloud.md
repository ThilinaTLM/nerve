# Native read aloud (GPUI client)

**Status:** Proposed · **Labels:** feature, voice, native, desktop-gpui

> Read aloud for assistant messages in the GPUI client (`packages/desktop-gpui`): native playback of the daemon's speech stream, with sentence highlighting. Follows [Native transcript](native-transcript.md), which leaves the message action out. Nothing here changes the daemon or the database.

## Problem

The web app reads assistant replies aloud with the daemon's local speech model. The GPUI client has no audio output and no way to call the speech API, so its message actions stop at Copy and Quote.

## Current state

- **Daemon:** sentence splitting and synthesis run on the daemon ([Voice architecture](../architecture/voice.md#read-aloud-text-to-speech)). `POST /api/speech/synthesize` (`workbench-server/src/adapters/http/routes/speech-routes.ts`) takes plain text and returns a stream of `mark` frames (`[start, end)` offsets into the request text), each followed by its PCM frame (`packages/contracts/src/domains/speech/speech-stream.ts`).
- **Availability:** the `speech.status` operation and the `speech.changed` event (`contracts/src/domains/speech/`) report whether read aloud is ready. Neither is exported to the native client yet.
- **Web client** (`workbench-app/src/lib/features/voice/`):
  - `speakable-text.ts`, `speakable-prose.ts` and `speakable-code.ts` turn Markdown into speakable segments;
  - `reading-pieces.ts` and `piece-gate.ts` cut long text into pieces and request them one at a time;
  - `speech-playback.ts` and `speech-player.svelte.ts` play them;
  - `read-aloud-highlight.ts` maps marks back to the rendered text;
  - `read-aloud-follow.ts` scrolls the transcript with the reading;
  - `read-aloud-ready.ts` gates the action.

  Most of these have unit tests that can be ported.

- **GPUI client:** `cpal` is already a dependency, used for dictation input (`voice.rs`). Nothing uses audio output. The transcript's `MarkdownDoc` and message actions come from [Native transcript](native-transcript.md) (WP3 and WP5).

## Goals

1. The Read aloud action on assistant messages behaves as on the web: Read aloud, then Pause or Resume while reading, then Stop.
2. Long replies play without gaps and without a length limit.
3. The sentence being read is highlighted, and the transcript follows it while the user hasn't scrolled away.

## Non-goals

- Reading documents or files aloud. Only assistant messages can be read aloud.
- Speech settings UI (voice, speed). The client uses the daemon's configured settings.
- Daemon, protocol or schema changes.

## Design

- **Speakable text:** a Rust port of `speakable-text.ts` and its helpers, with the rule tests. Its segments map to top-level `MarkdownDoc` blocks by index, as on the web.
- **Synthesis:** `nerve-client` gains a typed `synthesize` call that decodes the mark/PCM frame stream incrementally.
- **Long text:** cut at block boundaries into pieces (port of `reading-pieces.ts` and `piece-gate.ts`), requested one at a time and queued on one audio clock, so there is no gap between pieces.
- **Playback:** one `SpeechPlayer` per app, on `cpal` output.
  - One reading app-wide, keyed by message id. Starting another reading stops the first.
  - Pause stops the stream; nothing is synthesized again on Resume.
  - Stop releases the device.
- **Highlight:** the sentence being read is drawn as a highlight range on the rendered Markdown block. The block's text is never changed.
- **Follow:** the transcript follows the reading only while the user hasn't scrolled away (port of `read-aloud-follow.ts`, on the transcript's `ScrollController`).
- **Availability:**
  - The action shows when `speech.status` reports read aloud as ready, and updates on `speech.changed`.
  - While reading it shows the `ReadingBarsIcon` animation, in its own small view so it doesn't re-render the transcript.
  - Busy and other errors show as a notification.

## Contract additions

Exports only, in `packages/contracts/scripts/export-native-client-schema.ts`, followed by regenerating `nerve-contracts`:

- the `speech.status` operation and the `speech.changed` event;
- the synthesize request and stream frame types, for `/api/speech/synthesize`.

## Work breakdown

Depends on [Native transcript](native-transcript.md) WP3 (`MarkdownDoc`) and WP5 (message actions). The PoC and the decoder can start earlier.

1. **Playback PoC:** play a recorded synthesize stream through `cpal` output on Linux (PipeWire and PulseAudio), and measure latency. Check device changes and release.
2. **Client and decoder:** the contract exports, `synthesize` in `nerve-client`, and the stream decoder with tests on recorded frames.
3. **Speakable text and pieces:** the ports, with the web's test cases.
4. **Player and UI:** `SpeechPlayer`, the message action states, highlight and follow.

## Acceptance

- A long reply on a slot with the Kokoro pack installed plays without gaps.
- Pause, Resume and Stop work, and Stop releases the audio device.
- The highlight follows the reading sentence by sentence.
- Starting another reading stops the first.
- Ported speakable-text and decoder tests pass.

## Open questions

- **Audio output on Linux.** `cpal` output latency and device changes under PipeWire/PulseAudio are unproven in this client. Step 1 answers this before the rest is built.
