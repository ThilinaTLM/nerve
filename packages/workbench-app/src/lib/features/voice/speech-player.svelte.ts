import { SPEECH_TEXT_MAX_CHARS } from "@nervekit/contracts/speech";
import { notify } from "$lib/application/notifications/notify.svelte";
import { openSettingsPane } from "$lib/application/settings";
import { synthesizeSpeech } from "./speech.api";
import {
  PlaybackClock,
  PlaybackTimeline,
  pcmToFloat32,
  readSpeechStream,
  segmentsInRange,
} from "./speech-playback";
import {
  speakableReading,
  speakableSelection,
  type SpeakableSegment,
} from "./speakable-text";

export type SpeechPlayerStatus = "idle" | "loading" | "playing" | "error";

export type SpeechPlayRequest = {
  /** Plain speakable text (see `speakable-text.ts`). */
  text: string;
  /** The transcript message being read, for its indicator and the menu. */
  messageId?: string;
  /** The conversation it belongs to; leaving that conversation stops it. */
  conversationId?: string;
  /** Overrides the settings voice (the Settings preview). */
  voice?: string;
  speed?: number;
  /**
   * Where the text comes from in the rendered message (`speakableReading`).
   * With them (and `messageId`) the sentence being read is highlighted.
   */
  segments?: readonly SpeakableSegment[];
};

/**
 * The text and highlight segments to read `content` with. Segments only map a
 * whole message, so a selection (different Markdown) is read without them
 * unless it matches the message text; they are left out when highlighting is off.
 */
export function speechRequestFor(
  content: { text: string; markdown?: string },
  highlight: boolean,
): Pick<SpeechPlayRequest, "text" | "segments"> {
  if (!highlight) return { text: speakableSelection(content) };
  if (content.markdown !== content.text) {
    return { text: speakableSelection(content) };
  }
  const { text, segments } = speakableReading(content.text);
  return { text, segments };
}

/** What the highlight shows: the message segments being read right now. */
export type SpeechHighlight = {
  messageId: string;
  segments: readonly SpeakableSegment[];
};

/** Settings › App › Read aloud, where read aloud is set up. */
export function openReadAloudSettings(): void {
  void openSettingsPane("read-aloud");
}

/** Long messages are cut at the last sentence that fits one request. */
function withinRequestLimit(text: string): string {
  if (text.length <= SPEECH_TEXT_MAX_CHARS) return text;
  const head = text.slice(0, SPEECH_TEXT_MAX_CHARS);
  const cut = head.lastIndexOf("\n");
  return cut > 0 ? head.slice(0, cut) : head;
}

type AudioContextConstructor = typeof AudioContext;

function audioContextClass(): AudioContextConstructor | undefined {
  if (typeof window === "undefined") return undefined;
  return (
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: AudioContextConstructor })
      .webkitAudioContext
  );
}

/**
 * Plays read-aloud audio for this window: one reading at a time, streamed from
 * the daemon and scheduled chunk by chunk with Web Audio.
 */
class SpeechPlayer {
  status = $state<SpeechPlayerStatus>("idle");
  messageId = $state<string | undefined>();
  conversationId = $state<string | undefined>();
  /** Why the last reading failed, shown on its message until the next reading. */
  error = $state<{ messageId: string | undefined; message: string }>();

  /** The segments of `messageId` that are audible now; undefined when not highlighting. */
  highlight = $state.raw<SpeechHighlight | undefined>();

  #context: AudioContext | undefined;
  #timeline = new PlaybackTimeline<{ start: number; end: number }>();
  #frame: number | undefined;
  #heardRange = "";
  #abort: AbortController | undefined;
  #sources = new Set<AudioBufferSourceNode>();
  #reading = 0;
  /** The reading whose stream has ended; it is done once its audio drains. */
  #streamDone = 0;
  #keyListener = false;

  /** True while a reading is fetching or playing. */
  get active(): boolean {
    return this.status === "loading" || this.status === "playing";
  }

  isPlaying(messageId: string | undefined): boolean {
    return Boolean(messageId) && this.active && this.messageId === messageId;
  }

  isSupported(): boolean {
    return Boolean(audioContextClass());
  }

  /**
   * Starts a reading, stopping the current one. Call it directly from the
   * user's click or key press: browsers only allow audio started by a gesture,
   * so the audio context is unlocked here before anything is awaited.
   */
  play(request: SpeechPlayRequest): void {
    this.stop();
    this.error = undefined;
    const text = withinRequestLimit(request.text.trim());
    if (!text) {
      notify.message("Nothing to read aloud");
      return;
    }
    const context = this.#unlock();
    if (!context) {
      this.#fail(
        "Read aloud needs Web Audio, which this browser lacks.",
        request.messageId,
      );
      return;
    }
    const reading = ++this.#reading;
    const abort = new AbortController();
    this.#abort = abort;
    this.status = "loading";
    this.messageId = request.messageId;
    this.conversationId = request.conversationId;
    this.#listenForEscape();
    void this.#run(reading, context, abort.signal, { ...request, text });
  }

  /** Stops the current reading, if any. */
  stop(): void {
    this.#reading += 1;
    this.#abort?.abort();
    this.#abort = undefined;
    for (const source of this.#sources) {
      source.onended = null;
      try {
        source.stop();
      } catch {
        // Already stopped.
      }
    }
    this.#sources.clear();
    this.#reset();
  }

  /** Follows the audio clock: shows the segments of the chunk now audible. */
  #follow(
    context: AudioContext,
    request: SpeechPlayRequest,
    reading: number,
  ): void {
    if (this.#frame !== undefined || !request.messageId) return;
    const { messageId, segments } = request;
    if (!segments?.length || typeof requestAnimationFrame === "undefined")
      return;
    const tick = () => {
      this.#frame = undefined;
      if (reading !== this.#reading) return;
      const heard = this.#timeline.at(
        context.currentTime - (context.outputLatency || 0),
      );
      const key = heard ? `${heard.start}:${heard.end}` : "";
      if (heard && key !== this.#heardRange) {
        this.#heardRange = key;
        this.highlight = {
          messageId,
          segments: segmentsInRange(segments, heard),
        };
      }
      this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }

  /** Stops a reading of `conversationId` (the conversation was left). */
  stopConversation(conversationId: string | undefined): void {
    if (this.active && this.conversationId === conversationId) this.stop();
  }

  #reset(): void {
    if (
      this.#frame !== undefined &&
      typeof cancelAnimationFrame !== "undefined"
    )
      cancelAnimationFrame(this.#frame);
    this.#frame = undefined;
    this.#timeline.clear();
    this.#heardRange = "";
    this.highlight = undefined;
    this.status = "idle";
    this.messageId = undefined;
    this.conversationId = undefined;
    this.#stopListeningForEscape();
    // An idle context keeps the audio thread busy; the next play resumes it.
    if (this.#context?.state === "running") void this.#context.suspend();
  }

  #unlock(): AudioContext | undefined {
    const Context = audioContextClass();
    if (!Context) return undefined;
    if (!this.#context || this.#context.state === "closed") {
      this.#context = new Context();
    }
    // Must be called synchronously inside the gesture (iOS, Chrome autoplay).
    // Always resume: a suspend queued by the previous reading may be pending.
    void this.#context.resume();
    return this.#context;
  }

  async #run(
    reading: number,
    context: AudioContext,
    signal: AbortSignal,
    request: SpeechPlayRequest,
  ): Promise<void> {
    const current = () => reading === this.#reading;
    const clock = new PlaybackClock();
    let sampleRate = 0;
    let mark: { start: number; end: number } | undefined;
    try {
      const body = await synthesizeSpeech(
        { text: request.text, voice: request.voice, speed: request.speed },
        signal,
      );
      await readSpeechStream(body, {
        onHeader: (header) => {
          sampleRate = header.sampleRate;
        },
        onMark: (start, end) => {
          mark = { start, end };
        },
        onPcm: (samples) => {
          if (!current()) return;
          const buffer = context.createBuffer(1, samples.length, sampleRate);
          buffer.copyToChannel(pcmToFloat32(samples), 0);
          const source = context.createBufferSource();
          source.buffer = buffer;
          source.connect(context.destination);
          source.onended = () => {
            this.#sources.delete(source);
            this.#finishIfDone(reading);
          };
          this.#sources.add(source);
          const at = clock.schedule(context.currentTime, buffer.duration);
          source.start(at);
          if (mark) this.#timeline.add(at, buffer.duration, mark);
          mark = undefined;
          this.#follow(context, request, reading);
          this.status = "playing";
        },
      });
      if (!current()) return;
      this.#streamDone = reading;
      this.#finishIfDone(reading);
    } catch (error) {
      if (!current() || signal.aborted) return;
      this.stop();
      this.#fail(
        error instanceof Error ? error.message : String(error),
        request.messageId,
      );
    }
  }

  #finishIfDone(reading: number): void {
    if (reading !== this.#reading) return;
    if (this.#streamDone !== reading || this.#sources.size > 0) return;
    this.#abort = undefined;
    this.#reset();
  }

  /** The failure of the last reading of `messageId`, if it failed. */
  errorFor(messageId: string | undefined): string | undefined {
    return messageId && this.error?.messageId === messageId
      ? this.error.message
      : undefined;
  }

  dismissError(): void {
    this.error = undefined;
    if (this.status === "error") this.status = "idle";
  }

  // Desktop has no toasts (errors only reach the Activity inbox), so the
  // failure also stays on the message the user asked to hear.
  #fail(message: string, messageId: string | undefined): void {
    this.status = "error";
    this.error = { messageId, message };
    notify.error("Could not read aloud", {
      description: message,
      action: {
        label: "Read aloud settings",
        onClick: () => openReadAloudSettings(),
      },
    });
  }

  #onKeyDown = (event: KeyboardEvent): void => {
    // Capture phase, before a tooltip or the conversation's Escape-to-composer
    // handling claims the key; those still run afterwards.
    if (event.key !== "Escape") return;
    if (!this.active || escapeBelongsElsewhere(event.target)) return;
    this.stop();
  };

  #listenForEscape(): void {
    if (this.#keyListener || typeof window === "undefined") return;
    window.addEventListener("keydown", this.#onKeyDown, { capture: true });
    this.#keyListener = true;
  }

  #stopListeningForEscape(): void {
    if (!this.#keyListener) return;
    window.removeEventListener("keydown", this.#onKeyDown, { capture: true });
    this.#keyListener = false;
  }
}

/**
 * Escape in a form field, menu or dialog closes or edits that; it does not
 * stop a reading. The composer (a rich editor) is not a form field: Escape
 * there only cancels dictation, and it moves focus there from the transcript.
 */
function escapeBelongsElsewhere(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  return Boolean(
    target.closest(
      'input, textarea, select, [role="dialog"], [role="menu"], [role="listbox"], [role="combobox"]',
    ),
  );
}

export const speechPlayer = new SpeechPlayer();
