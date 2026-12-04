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
  skipTarget,
  splitReading,
  spokenBlocks,
  type ReadingPiece,
} from "./reading-pieces";
import {
  speakableReading,
  speakableSelection,
  type SpeakableReading,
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

/** What the highlight shows: the segments being read right now in `key`'s content. */
export type SpeechHighlight = {
  /** Message id or document key. */
  key: string;
  segments: readonly SpeakableSegment[];
};

/** What is being read: a transcript message or a document tab. */
export type ReadingSource =
  | { kind: "message"; id: string; conversationId?: string }
  | { kind: "document"; key: string; title: string };

export type DocumentReadRequest = {
  /** Stable file tab key. */
  key: string;
  title: string;
  markdown: string;
  /** The preview renders leading YAML frontmatter as an element (not read). */
  frontmatter: boolean;
  startBlock?: number;
  highlight: boolean;
  speed?: number;
};

const sourceKey = (source: ReadingSource | undefined): string | undefined =>
  source && (source.kind === "message" ? source.id : source.key);

/** Settings › App › Read aloud, where read aloud is set up. */
export function openReadAloudSettings(): void {
  void openSettingsPane("read-aloud");
}

/** Everything needed to (re)start a reading, at any block. */
type Job = {
  source: ReadingSource | undefined;
  reading: SpeakableReading;
  startBlock: number;
  highlight: boolean;
  voice?: string;
  speed?: number;
};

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
 * Plays read-aloud audio for this window: one reading at a time. A reading is
 * split into pieces (one synthesize request each, one at a time, one piece
 * ahead of playback) streamed from the daemon and scheduled gaplessly on one
 * Web Audio timeline.
 */
class SpeechPlayer {
  status = $state<SpeechPlayerStatus>("idle");
  source = $state.raw<ReadingSource | undefined>();
  paused = $state(false);
  /** Top-level block being read (documents). */
  currentBlock = $state<number | undefined>();
  /** Whether previous/next paragraph work: the reading has blocks. */
  canSkip = $state(false);
  /** Why the last reading failed, shown on its message or tab until the next reading. */
  error = $state<{ key: string | undefined; message: string }>();
  /** The segments being read now; undefined when not highlighting. */
  highlight = $state.raw<SpeechHighlight | undefined>();

  #context: AudioContext | undefined;
  #timeline = new PlaybackTimeline<{
    piece: number;
    start: number;
    end: number;
  }>();
  #frame: number | undefined;
  #heardRange = "";
  #audiblePiece = -1;
  #blockStart: number | undefined;
  #waiters: (() => void)[] = [];
  #abort: AbortController | undefined;
  #sources = new Set<AudioBufferSourceNode>();
  #reading = 0;
  /** The reading whose stream has ended; it is done once its audio drains. */
  #streamDone = 0;
  #job: Job | undefined;
  #keyListener = false;

  /** True while a reading is fetching or playing (paused included). */
  get active(): boolean {
    return this.status === "loading" || this.status === "playing";
  }

  /** The message being read, if it is a message. */
  get messageId(): string | undefined {
    return this.source?.kind === "message" ? this.source.id : undefined;
  }

  get conversationId(): string | undefined {
    return this.source?.kind === "message"
      ? this.source.conversationId
      : undefined;
  }

  /** Whether the message or document `key` is being read. */
  isReading(key: string | undefined): boolean {
    return Boolean(key) && this.active && sourceKey(this.source) === key;
  }

  isPlaying(messageId: string | undefined): boolean {
    return this.isReading(messageId);
  }

  isSupported(): boolean {
    return Boolean(audioContextClass());
  }

  /**
   * Starts reading a message (or any text), stopping the current reading.
   * Call it directly from the user's click or key press: browsers only allow
   * audio started by a gesture, so the audio context is unlocked here before
   * anything is awaited.
   */
  play(request: SpeechPlayRequest): void {
    const text = request.text.trim();
    const segments = request.segments ? [...request.segments] : [];
    this.#launch({
      source: request.messageId
        ? {
            kind: "message",
            id: request.messageId,
            conversationId: request.conversationId,
          }
        : undefined,
      reading: { text, segments, headings: [] },
      startBlock: 0,
      highlight: Boolean(request.messageId && segments.length),
      voice: request.voice,
      speed: request.speed,
    });
  }

  /** Starts reading a Markdown document from `startBlock`. */
  readDocument(request: DocumentReadRequest): void {
    this.#launch({
      source: { kind: "document", key: request.key, title: request.title },
      reading: speakableReading(request.markdown, {
        frontmatter: request.frontmatter,
      }),
      startBlock: request.startBlock ?? 0,
      highlight: request.highlight,
      speed: request.speed,
    });
  }

  /** Reads plain text (a selection) for a document: no highlight, no skipping. */
  readText(request: { key: string; title: string; text: string }): void {
    this.#launch({
      source: { kind: "document", key: request.key, title: request.title },
      reading: { text: request.text.trim(), segments: [], headings: [] },
      startBlock: 0,
      highlight: false,
    });
  }

  pause(): void {
    if (!this.active || this.paused || !this.#context) return;
    this.paused = true;
    void this.#context.suspend();
  }

  resume(): void {
    if (!this.active || !this.paused || !this.#context) return;
    this.paused = false;
    void this.#context.resume();
  }

  /** Jumps to the next or previous top-level block. */
  skip(direction: 1 | -1): void {
    const job = this.#job;
    if (!job || !this.canSkip || this.currentBlock === undefined) return;
    const elapsed =
      this.#blockStart === undefined || !this.#context
        ? 0
        : this.#context.currentTime - this.#blockStart;
    const target = skipTarget(
      spokenBlocks(job.reading.segments),
      job.reading.headings,
      this.currentBlock,
      direction,
      elapsed,
    );
    if (target !== undefined) this.#launch({ ...job, startBlock: target });
  }

  /** Restarts the current block (e.g. after a speed change). */
  restartAtCurrent(options: { speed?: number } = {}): void {
    const job = this.#job;
    if (!job) return;
    this.#launch({
      ...job,
      startBlock: this.currentBlock ?? job.startBlock,
      speed: options.speed ?? job.speed,
    });
  }

  /** Stops the current reading, if any. */
  stop(): void {
    this.#halt();
    this.#job = undefined;
    this.#abort = undefined;
    this.#reset();
  }

  /** Stops a reading of `conversationId` (the conversation was left). */
  stopConversation(conversationId: string | undefined): void {
    if (this.active && this.conversationId === conversationId) this.stop();
  }

  #launch(job: Job): void {
    this.#halt();
    this.error = undefined;
    this.highlight = undefined;
    const pieces = splitReading(job.reading, { startBlock: job.startBlock });
    const failKey = sourceKey(job.source);
    if (!pieces.length) {
      this.stop();
      notify.message("Nothing to read aloud");
      return;
    }
    const context = this.#unlock();
    if (!context) {
      this.stop();
      this.#fail(
        "Read aloud needs Web Audio, which this browser lacks.",
        failKey,
      );
      return;
    }
    const reading = ++this.#reading;
    const abort = new AbortController();
    this.#abort = abort;
    this.#job = job;
    this.status = "loading";
    this.paused = false;
    this.source = job.source;
    const first = pieces[0]!.segments[0]?.block;
    this.canSkip = job.reading.segments.length > 0 && first !== undefined;
    this.currentBlock = first;
    this.#listenForEscape();
    void this.#run(reading, context, abort.signal, job, pieces);
  }

  /** Cuts off the audio and requests of the running reading; keeps its state. */
  #halt(): void {
    this.#reading += 1;
    this.#abort?.abort();
    for (const source of this.#sources) {
      source.onended = null;
      try {
        source.stop();
      } catch {
        // Already stopped.
      }
    }
    this.#sources.clear();
    if (
      this.#frame !== undefined &&
      typeof cancelAnimationFrame !== "undefined"
    )
      cancelAnimationFrame(this.#frame);
    this.#frame = undefined;
    this.#timeline.clear();
    this.#heardRange = "";
    this.#audiblePiece = -1;
    this.#blockStart = undefined;
    this.#wake();
  }

  #wake(): void {
    const waiters = this.#waiters;
    this.#waiters = [];
    for (const wake of waiters) wake();
  }

  /** Waits until `ready()` holds or the reading is cut off. */
  async #until(reading: number, ready: () => boolean): Promise<void> {
    if (typeof requestAnimationFrame === "undefined") return;
    while (reading === this.#reading && !ready()) {
      await new Promise<void>((resolve) => this.#waiters.push(resolve));
    }
  }

  /** Follows the audio clock: what chunk is audible now, and so which block. */
  #follow(
    context: AudioContext,
    job: Job,
    pieces: readonly ReadingPiece[],
    reading: number,
  ): void {
    if (
      this.#frame !== undefined ||
      typeof requestAnimationFrame === "undefined"
    )
      return;
    const tick = () => {
      this.#frame = undefined;
      if (reading !== this.#reading) return;
      const heard = this.#timeline.at(
        context.currentTime - (context.outputLatency || 0),
      );
      const key = heard ? `${heard.piece}:${heard.start}:${heard.end}` : "";
      if (heard && key !== this.#heardRange) {
        this.#heardRange = key;
        this.#audiblePiece = heard.piece;
        const segments = segmentsInRange(pieces[heard.piece]!.segments, heard);
        const sourceId = sourceKey(job.source);
        if (job.highlight && sourceId) {
          this.highlight = { key: sourceId, segments };
        }
        const block = segments[0]?.block;
        if (block !== undefined && block !== this.currentBlock) {
          this.currentBlock = block;
          this.#blockStart = context.currentTime;
        } else if (block !== undefined && this.#blockStart === undefined) {
          this.#blockStart = context.currentTime;
        }
        this.#wake();
      }
      this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }

  #reset(): void {
    this.highlight = undefined;
    this.status = "idle";
    this.source = undefined;
    this.paused = false;
    this.currentBlock = undefined;
    this.canSkip = false;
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
    job: Job,
    pieces: readonly ReadingPiece[],
  ): Promise<void> {
    const current = () => reading === this.#reading;
    const clock = new PlaybackClock();
    try {
      for (let index = 0; index < pieces.length; index += 1) {
        // One piece ahead: request the next once the previous one is audible.
        if (index > 0)
          await this.#until(reading, () => this.#audiblePiece >= index - 1);
        if (!current()) return;
        await this.#streamPiece(
          reading,
          context,
          signal,
          job,
          pieces,
          index,
          clock,
        );
        if (!current()) return;
      }
      this.#streamDone = reading;
      this.#finishIfDone(reading);
    } catch (error) {
      if (!current() || signal.aborted) return;
      const key = sourceKey(job.source);
      this.stop();
      this.#fail(error instanceof Error ? error.message : String(error), key);
    }
  }

  async #streamPiece(
    reading: number,
    context: AudioContext,
    signal: AbortSignal,
    job: Job,
    pieces: readonly ReadingPiece[],
    index: number,
    clock: PlaybackClock,
  ): Promise<void> {
    let sampleRate = 0;
    let mark: { start: number; end: number } | undefined;
    const body = await synthesizeSpeech(
      { text: pieces[index]!.text, voice: job.voice, speed: job.speed },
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
        if (reading !== this.#reading) return;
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
        if (mark)
          this.#timeline.add(at, buffer.duration, { piece: index, ...mark });
        mark = undefined;
        this.#follow(context, job, pieces, reading);
        this.status = "playing";
      },
    });
  }

  #finishIfDone(reading: number): void {
    if (reading !== this.#reading) return;
    if (this.#streamDone !== reading || this.#sources.size > 0) return;
    this.stop();
  }

  /** The failure of the last reading of `key` (message id or document key), if it failed. */
  errorFor(key: string | undefined): string | undefined {
    return key && this.error?.key === key ? this.error.message : undefined;
  }

  dismissError(): void {
    this.error = undefined;
    if (this.status === "error") this.status = "idle";
  }

  // Desktop has no toasts (errors only reach the Activity inbox), so the
  // failure also stays on the message or tab the user asked to hear.
  #fail(message: string, key: string | undefined): void {
    this.status = "error";
    this.error = { key, message };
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
