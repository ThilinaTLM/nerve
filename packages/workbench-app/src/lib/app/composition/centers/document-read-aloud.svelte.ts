import { createDebouncedTask } from "@nervekit/primitives";
import { notifyCopyResult } from "@nervekit/ui-kit/browser/notifications";
import { workspaceSelectors } from "$lib/application/workspace";
import { queueSettingsSave } from "$lib/application/settings/settings-actions.svelte";
import { responsive } from "$lib/app/shell/responsive.svelte";
import { settingsSelectors } from "$lib/features/settings";
import {
  documentReadingKey,
  openReadAloudSettings,
  readAloudHighlight,
  readAloudReady,
  ReadAloudFollow,
  saveSpeechSettings,
  speechPlayer,
  SPEED_CHOICES,
} from "$lib/features/voice";
import { writeClipboardText } from "$lib/platform/clipboard/write-text";
import type {
  DocumentReadAloudCapability,
  DocumentReading,
  ReadAloudDocument,
} from "$lib/presentation/files/document-read-aloud";

const NOTICE_MS = 5000;
const CHANGED_NOTICE = "Stopped reading: the document changed.";

/**
 * Read aloud for Markdown previews (`FilePane`): one instance for the app,
 * since one reading plays at a time. It remembers the Markdown it reads so a
 * changed document stops the reading, and stops it when its tab closes.
 */
class DocumentReadAloud implements DocumentReadAloudCapability {
  #notice = $state<{ id: string; text: string } | undefined>();
  #hideNotice = createDebouncedTask(
    () => (this.#notice = undefined),
    NOTICE_MS,
  );
  /** What the current document reading reads. */
  #read: { key: string; markdown: string } | undefined;
  #stopWatching: (() => void) | undefined;

  get ready(): boolean {
    return readAloudReady(settingsSelectors.settingsDraft?.speech);
  }

  get offerSetup(): boolean {
    return !this.ready && !responsive.isPhone;
  }

  get alwaysVisible(): boolean {
    return responsive.isPhone;
  }

  get speed(): number {
    return settingsSelectors.settingsDraft?.speech?.speed ?? 1;
  }

  /** The same choices as Settings › Read aloud, so both show the saved speed. */
  readonly speeds = SPEED_CHOICES;

  reading(id: string): DocumentReading | undefined {
    if (!speechPlayer.isReading(documentReadingKey(id))) return undefined;
    return {
      status: speechPlayer.status === "playing" ? "playing" : "preparing",
      paused: speechPlayer.paused,
      canSkip: speechPlayer.canSkip,
    };
  }

  notice(id: string): string | undefined {
    return this.#notice?.id === id ? this.#notice.text : undefined;
  }

  noticeShown(id: string): void {
    if (this.#notice?.id !== id || this.#hideNotice.pending) return;
    this.#hideNotice.schedule();
  }

  dismissNotice(): void {
    this.#hideNotice.cancel();
    this.#notice = undefined;
  }

  highlight(id: string) {
    const on = settingsSelectors.settingsDraft?.speech?.highlight !== false;
    return readAloudHighlight(on ? documentReadingKey(id) : undefined);
  }

  follow(id: () => string | undefined): ReadAloudFollow {
    return new ReadAloudFollow(() => {
      const current = id();
      return current ? documentReadingKey(current) : undefined;
    });
  }

  readFrom(document: ReadAloudDocument, block: number): void {
    const key = this.#start(document);
    speechPlayer.readDocument({
      key,
      title: document.title,
      markdown: document.markdown,
      frontmatter: document.frontmatter,
      startBlock: block,
      highlight: settingsSelectors.settingsDraft?.speech?.highlight !== false,
    });
  }

  readSelection(document: ReadAloudDocument, text: string): void {
    const key = this.#start(document);
    speechPlayer.readText({ key, title: document.title, text });
  }

  track(document: ReadAloudDocument): void {
    const read = this.#read;
    const key = documentReadingKey(document.id);
    if (!read || read.key !== key) return;
    if (!speechPlayer.isReading(key)) {
      this.#read = undefined;
      return;
    }
    if (read.markdown === document.markdown) return;
    this.#read = undefined;
    speechPlayer.stop();
    // Usually edited in the source view: the notice waits for the preview,
    // which starts its timer (`noticeShown`).
    this.#hideNotice.cancel();
    this.#notice = { id: document.id, text: CHANGED_NOTICE };
  }

  copySelection(text: string): void {
    writeClipboardText(text).then(
      () => notifyCopyResult(true, "selection"),
      () => notifyCopyResult(false, "selection"),
    );
  }

  pause(): void {
    speechPlayer.pause();
  }

  resume(): void {
    speechPlayer.resume();
  }

  skip(direction: 1 | -1): void {
    speechPlayer.skip(direction);
  }

  stop(): void {
    speechPlayer.stop();
  }

  setSpeed(speed: number): void {
    const settingsDraft = settingsSelectors.settingsDraft;
    if (settingsDraft)
      saveSpeechSettings(settingsDraft, queueSettingsSave, { speed });
    speechPlayer.restartAtCurrent({ speed });
  }

  openSetup(): void {
    speechPlayer.dismissError();
    openReadAloudSettings();
  }

  #start(document: ReadAloudDocument): string {
    const key = documentReadingKey(document.id);
    this.dismissNotice();
    this.#read = { key, markdown: document.markdown };
    this.#watchTabs();
    return key;
  }

  // Closing the document's tab stops its reading, whichever pane is shown.
  #watchTabs(): void {
    if (this.#stopWatching) return;
    let seen = false;
    this.#stopWatching = $effect.root(() => {
      $effect(() => {
        const source = speechPlayer.source;
        if (source?.kind !== "document" || !speechPlayer.active) {
          // The reading ended: release the watcher (the next one makes a new one).
          if (seen) {
            const stop = this.#stopWatching;
            this.#stopWatching = undefined;
            queueMicrotask(() => stop?.());
          }
          return;
        }
        seen = true;
        const open = workspaceSelectors.openFileTabs.some(
          (tab) => documentReadingKey(tab.id) === source.key,
        );
        if (!open) speechPlayer.stop();
      });
    });
  }
}

export const documentReadAloud = new DocumentReadAloud();
