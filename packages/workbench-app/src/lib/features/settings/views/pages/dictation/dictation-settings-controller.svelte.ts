import type { PackState } from "@nervekit/contracts/packs";
import type { TranscriptionSettings } from "@nervekit/contracts/settings";
import { dictationStatus } from "$lib/application/dictation/dictation-status.svelte";
import {
  onEvent,
  onWorkbenchReconnect,
} from "$lib/application/events/workbench-event-bus";
import { requestWorkbench } from "$lib/application/startup/workbench-connection";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";
import { LatestUpdate } from "$lib/platform/lifecycle/latest-update";
import { mergePackList } from "./dictation-settings";

type SaveTranscription = (patch: Partial<TranscriptionSettings>) => void;

/** What an error is about: a pack's download or removal, the engine, or the catalog. */
export type DictationErrorSubject = `pack:${string}` | "engine" | "load";

function message(error: unknown, fallback: string): string {
  return error instanceof Error && error.message ? error.message : fallback;
}

/**
 * The Dictation page's pack catalog (kept current by `packs.changed`) and
 * its download actions, shared by the page body and its header switch.
 * Readiness and the engine status come from the app-wide `dictationStatus`.
 */
export class DictationSettingsController {
  packs = $state.raw<PackState[]>([]);
  loading = $state(true);
  /**
   * Errors by what they are about. One stays until the user acts on the same
   * thing again or dismisses it; other actions and reloads leave it.
   */
  errors = $state.raw<Partial<Record<DictationErrorSubject, string>>>({});
  #life = new ControllerLifecycle();
  #latestLoad = new LatestUpdate();
  /** Packs changed by events since the latest `packs.list` was requested. */
  // Bookkeeping only; rendering reads `packs`.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  #changedSinceLoad = new Set<string>();

  start(): void {
    this.#life.restart((scope) => {
      scope.onDispose(
        onEvent("packs.changed", (event) => {
          const pack = (event.data as { pack?: PackState }).pack;
          if (pack) this.#upsert(pack);
        }),
      );
      scope.onDispose(onWorkbenchReconnect(() => void this.#load()));
      void this.#load();
    });
  }

  dispose(): void {
    this.#life.dispose();
  }

  /** True while any pack downloads; the daemon runs one install at a time. */
  get downloading(): boolean {
    return this.packs.some((pack) => pack.status === "downloading");
  }

  dismissError(subject: DictationErrorSubject): void {
    this.#setError(subject, undefined);
  }

  /**
   * Downloads the model, chooses it and turns dictation on, so it works once
   * the download finishes even if the page is closed by then.
   */
  async download(id: string, save: SaveTranscription): Promise<void> {
    const started = await this.#packAction(
      id,
      async () => (await requestWorkbench("packs.install", { id })).pack,
      "Could not start the download.",
    );
    if (started)
      save({ enabled: true, model: { provider: "local", pack: id } });
  }

  /** Cancels the download; dictation turns off when it was the model in effect. */
  async cancelDownload(
    id: string,
    inEffect: boolean,
    save: SaveTranscription,
  ): Promise<void> {
    const cancelled = await this.#packAction(
      id,
      async () => (await requestWorkbench("packs.cancel", { id })).pack,
      "Could not cancel the download.",
    );
    if (cancelled && inEffect) save({ enabled: false });
  }

  /** Deletes the model; dictation turns off when it was the model in effect. */
  async deleteModel(
    id: string,
    inEffect: boolean,
    save: SaveTranscription,
  ): Promise<void> {
    const removed = await this.#packAction(
      id,
      async () => (await requestWorkbench("packs.remove", { id })).pack,
      "Could not remove the model.",
    );
    if (removed && inEffect) save({ enabled: false });
  }

  /** Drops the loaded local model. */
  async unload(): Promise<void> {
    this.#setError("engine", undefined);
    try {
      await dictationStatus.unload();
    } catch (error) {
      this.#setError("engine", message(error, "Could not unload the model."));
    }
  }

  async #packAction(
    id: string,
    run: () => Promise<PackState>,
    fallback: string,
  ): Promise<boolean> {
    const subject = `pack:${id}` as const;
    this.#setError(subject, undefined);
    try {
      this.#upsert(await run());
      return true;
    } catch (error) {
      this.#setError(subject, message(error, fallback));
      return false;
    }
  }

  #setError(subject: DictationErrorSubject, text: string | undefined): void {
    if (this.errors[subject] === text) return;
    const next = { ...this.errors };
    if (text) next[subject] = text;
    else delete next[subject];
    this.errors = next;
  }

  #upsert(pack: PackState): void {
    this.#changedSinceLoad.add(pack.id);
    this.packs = this.packs.some((item) => item.id === pack.id)
      ? this.packs.map((item) => (item.id === pack.id ? pack : item))
      : [...this.packs, pack];
  }

  async #load(): Promise<void> {
    const isCurrent = this.#life.capture();
    const isLatest = this.#latestLoad.begin();
    this.#changedSinceLoad.clear();
    try {
      const { packs } = await requestWorkbench("packs.list", {});
      if (!isCurrent() || !isLatest()) return;
      this.packs = mergePackList(packs, this.packs, this.#changedSinceLoad);
      this.#setError("load", undefined);
    } catch (error) {
      if (isCurrent() && isLatest())
        this.#setError(
          "load",
          message(error, "Could not load dictation models."),
        );
    } finally {
      if (isCurrent()) this.loading = false;
    }
  }
}
