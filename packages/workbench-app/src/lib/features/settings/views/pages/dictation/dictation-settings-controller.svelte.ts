import type { PackState } from "@nervekit/contracts/packs";
import type { TranscriptionSettings } from "@nervekit/contracts/settings";
import {
  onEvent,
  onWorkbenchReconnect,
} from "$lib/application/events/workbench-event-bus";
import { requestWorkbench } from "$lib/application/startup/workbench-connection";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";

type SaveTranscription = (patch: Partial<TranscriptionSettings>) => void;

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
  errorMessage = $state<string | undefined>();
  #life = new ControllerLifecycle();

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

  /**
   * Downloads the model, chooses it and turns dictation on, so it works once
   * the download finishes even if the page is closed by then.
   */
  async download(id: string, save: SaveTranscription): Promise<void> {
    const started = await this.#packAction(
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
      async () => (await requestWorkbench("packs.remove", { id })).pack,
      "Could not remove the model.",
    );
    if (removed && inEffect) save({ enabled: false });
  }

  async run(action: () => Promise<void>, fallback: string): Promise<void> {
    this.errorMessage = undefined;
    try {
      await action();
    } catch (error) {
      this.errorMessage = message(error, fallback);
    }
  }

  async #packAction(
    run: () => Promise<PackState>,
    fallback: string,
  ): Promise<boolean> {
    this.errorMessage = undefined;
    try {
      this.#upsert(await run());
      return true;
    } catch (error) {
      this.errorMessage = message(error, fallback);
      return false;
    }
  }

  #upsert(pack: PackState): void {
    this.packs = this.packs.some((item) => item.id === pack.id)
      ? this.packs.map((item) => (item.id === pack.id ? pack : item))
      : [...this.packs, pack];
  }

  async #load(): Promise<void> {
    const isCurrent = this.#life.capture();
    try {
      const { packs } = await requestWorkbench("packs.list", {});
      if (!isCurrent()) return;
      this.packs = packs;
      this.errorMessage = undefined;
    } catch (error) {
      if (isCurrent())
        this.errorMessage = message(error, "Could not load dictation models.");
    } finally {
      if (isCurrent()) this.loading = false;
    }
  }
}
