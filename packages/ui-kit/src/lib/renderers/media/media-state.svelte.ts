import { bufferedSpans, type MediaTimeSpan } from "./media-format.js";
import { MEDIA_FRAME_SECONDS } from "./media-keys.js";

const EVENTS = [
  "loadedmetadata",
  "loadeddata",
  "durationchange",
  "timeupdate",
  "progress",
  "play",
  "pause",
  "ended",
  "volumechange",
  "ratechange",
  "seeking",
  "seeked",
  "waiting",
  "playing",
  "resize",
  "emptied",
  "error",
] as const;

/**
 * A reactive mirror of an `HTMLMediaElement`. The element stays the source of
 * truth: the mirror only re-reads it on media events, and every action goes
 * to the element.
 */
export class MediaElementState {
  element = $state<HTMLMediaElement | null>(null);
  paused = $state(true);
  ended = $state(false);
  currentTime = $state(0);
  duration = $state(0);
  buffered = $state.raw<MediaTimeSpan[]>([]);
  volume = $state(1);
  muted = $state(false);
  playbackRate = $state(1);
  loop = $state(false);
  videoWidth = $state(0);
  videoHeight = $state(0);
  /** Metadata loaded: duration and picture size are known. */
  ready = $state(false);
  failed = $state(false);

  /** Follows `element` until the returned cleanup runs. */
  attach(element: HTMLMediaElement): () => void {
    this.element = element;
    const sync = (event?: Event) => {
      if (event?.type === "emptied") {
        this.ready = false;
        this.failed = false;
      }
      if (event?.type === "error") this.failed = true;
      if (event?.type === "loadedmetadata") this.ready = true;
      this.read(element);
    };
    for (const type of EVENTS) element.addEventListener(type, sync);
    sync();
    return () => {
      for (const type of EVENTS) element.removeEventListener(type, sync);
      if (this.element === element) this.element = null;
    };
  }

  private read(element: HTMLMediaElement): void {
    const duration = Number.isFinite(element.duration) ? element.duration : 0;
    this.paused = element.paused;
    this.ended = element.ended;
    this.currentTime = element.currentTime;
    this.duration = duration;
    this.buffered = bufferedSpans(element.buffered, duration);
    this.volume = element.volume;
    this.muted = element.muted;
    this.playbackRate = element.playbackRate;
    this.loop = element.loop;
    this.ready ||= element.readyState >= 1;
    this.failed ||= Boolean(element.error);
    if (element instanceof HTMLVideoElement) {
      this.videoWidth = element.videoWidth;
      this.videoHeight = element.videoHeight;
    }
  }

  /** Paused at the very start: the picture shows the first frame. */
  get atStart(): boolean {
    return this.paused && this.currentTime === 0;
  }

  play(): void {
    // Rejections (an interrupted load, a failed decode) show up through the
    // element's `error` event; nothing to report here.
    void this.element?.play().catch(() => {});
  }

  pause(): void {
    this.element?.pause();
  }

  togglePlay(): void {
    if (!this.element) return;
    if (this.element.paused || this.element.ended) this.play();
    else this.pause();
  }

  seek(seconds: number): void {
    const element = this.element;
    if (!element || !this.duration) return;
    const target = Math.max(0, Math.min(this.duration, seconds));
    element.currentTime = target;
    this.currentTime = target;
  }

  seekBy(seconds: number): void {
    this.seek((this.element?.currentTime ?? this.currentTime) + seconds);
  }

  /** One frame forward or back; only while paused. */
  stepFrame(direction: 1 | -1): void {
    if (!this.element?.paused) return;
    this.seekBy(direction * MEDIA_FRAME_SECONDS);
  }

  setVolume(volume: number): void {
    const element = this.element;
    if (!element) return;
    element.volume = Math.max(0, Math.min(1, volume));
    element.muted = element.volume === 0;
  }

  toggleMute(): void {
    const element = this.element;
    if (!element) return;
    if (element.muted && element.volume === 0) element.volume = 1;
    element.muted = !element.muted;
  }

  setPlaybackRate(rate: number): void {
    if (this.element) this.element.playbackRate = rate;
  }

  setLoop(loop: boolean): void {
    if (!this.element) return;
    this.element.loop = loop;
    this.loop = loop;
  }
}
