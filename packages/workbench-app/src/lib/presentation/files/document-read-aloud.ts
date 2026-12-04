import type { Attachment } from "svelte/attachments";

/** The Markdown document a preview shows, as read aloud needs it. */
export type ReadAloudDocument = {
  /** The file tab's id (stable, path-based). */
  id: string;
  /** Shown while reading, e.g. the file name. */
  title: string;
  /** The displayed Markdown (the unsaved draft while there is one). */
  markdown: string;
  /** The preview renders leading YAML frontmatter as an element. */
  frontmatter: boolean;
};

/** The reading of one document; undefined while another (or nothing) is read. */
export type DocumentReading = {
  /** `preparing`: audio is on its way (start, skip, speed change). */
  status: "preparing" | "playing";
  paused: boolean;
  /** Previous and next paragraph work (not for a selection). */
  canSkip: boolean;
};

/**
 * Keeps the read point of a document's reading in view in its scroll pane.
 * Attach it to the scroll element; a manual scroll stops following until
 * `backToReading`.
 */
export interface DocumentReadFollow {
  /** Reactive: the pane follows the reading. */
  readonly following: boolean;
  /** Reactive: where the read point lies while not following. */
  readonly direction: "up" | "down";
  /** Watches the scroll element (the `ScrollArea` viewport). */
  attach(viewport: HTMLElement): () => void;
  /** Scrolls back to the read point and follows again. */
  backToReading(): void;
  /** The user scrolled the pane another way (e.g. Scroll to top): stop following. */
  scrolledAway(): void;
  /** The top-level block a reading started from the pill begins at. */
  startBlock(): number;
  /** The top-level block holding `target`, e.g. the right-clicked node. */
  blockAt(target: EventTarget | null): number | undefined;
}

/**
 * Read aloud in a Markdown preview: the pill and player bar, the context
 * menu, the highlight and the follow-scroll. Members are reactive.
 */
export interface DocumentReadAloudCapability {
  /** Read aloud is on and has a model. */
  readonly ready: boolean;
  /** Not ready, but the menu offers to set it up (desktop). */
  readonly offerSetup: boolean;
  /** Phones show the pill without hover. */
  readonly alwaysVisible: boolean;
  /** The settings speed. */
  readonly speed: number;
  /** Speeds offered by the bar. */
  readonly speeds: readonly number[];
  reading(id: string): DocumentReading | undefined;
  /** A status of the document's reading, e.g. why it stopped; kept until shown. */
  notice(id: string): string | undefined;
  /** The preview shows the notice: it hides after a few seconds. */
  noticeShown(id: string): void;
  dismissNotice(): void;
  /** Attachment for the element holding the rendered Markdown. */
  highlight(id: string): Attachment<HTMLElement>;
  /** A follower for the document whose id `id()` returns. */
  follow(id: () => string | undefined): DocumentReadFollow;
  /** Starts reading at `block`; call it from the user's gesture. */
  readFrom(document: ReadAloudDocument, block: number): void;
  /** Reads selected text of the document (no highlight). */
  readSelection(document: ReadAloudDocument, text: string): void;
  /** Stops the document's reading when its Markdown is no longer what is read. */
  track(document: ReadAloudDocument): void;
  copySelection(text: string): void;
  pause(): void;
  resume(): void;
  skip(direction: 1 | -1): void;
  stop(): void;
  /** Saves the settings speed and restarts the reading at the current block. */
  setSpeed(speed: number): void;
  /** Opens Settings › App › Read aloud. */
  openSetup(): void;
}
