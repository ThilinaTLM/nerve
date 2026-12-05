import type { PackState } from "@nervekit/contracts/packs";
import type {
  SpeechSettingsPatch,
  SpeechStatus,
} from "@nervekit/contracts/speech";
import {
  onEvent,
  onWorkbenchReconnect,
} from "$lib/application/events/workbench-event-bus";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";
import {
  cancelPack,
  getSpeechStatus,
  installPack,
  listPacks,
  removePack,
  unloadSpeech,
} from "./speech.api";

type SaveSpeech = (patch: SpeechSettingsPatch) => void;

function message(error: unknown, fallback: string): string {
  return error instanceof Error && error.message ? error.message : fallback;
}

/**
 * The Read aloud page's live view of the daemon (shared by the page body and
 * its header switch): the pack catalog (kept current by `packs.changed`) and
 * the speech engine status (`speech.changed`).
 */
export class ReadAloudSettingsController {
  packs = $state.raw<PackState[]>([]);
  status = $state.raw<SpeechStatus | undefined>();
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
      scope.onDispose(
        onEvent("speech.changed", (event) => {
          const status = (event.data as { status?: SpeechStatus }).status;
          if (status) this.status = status;
        }),
      );
      scope.onDispose(onWorkbenchReconnect(() => this.#load()));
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

  /** Starts a download; false when it could not start (`errorMessage` says why). */
  install(id: string): Promise<boolean> {
    return this.#packAction(
      () => installPack(id),
      "Could not start the download.",
    );
  }

  cancel(id: string): Promise<boolean> {
    return this.#packAction(
      () => cancelPack(id),
      "Could not cancel the download.",
    );
  }

  remove(id: string): Promise<boolean> {
    return this.#packAction(
      () => removePack(id),
      "Could not remove the model.",
    );
  }

  /**
   * Downloads the model and turns read aloud on with it as the engine, so it
   * works once the download finishes even if the page is closed by then.
   */
  async download(id: string, save: SaveSpeech): Promise<void> {
    if (await this.install(id))
      save({ enabled: true, engine: { kind: "local", pack: id } });
  }

  /** Cancels the download; read aloud stays off. */
  async cancelDownload(id: string, save: SaveSpeech): Promise<void> {
    if (await this.cancel(id)) save({ enabled: false });
  }

  /** Deletes the model and turns read aloud off. */
  async deleteModel(id: string, save: SaveSpeech): Promise<void> {
    if (await this.remove(id)) save({ enabled: false });
  }

  async unload(): Promise<void> {
    this.errorMessage = undefined;
    try {
      this.status = await unloadSpeech();
    } catch (error) {
      this.errorMessage = message(error, "Could not unload the model.");
    }
  }

  /** Reads the engine status again (e.g. after the settings changed). */
  async refreshStatus(): Promise<void> {
    const isCurrent = this.#life.capture();
    try {
      const status = await getSpeechStatus();
      if (isCurrent()) this.status = status;
    } catch {
      // The status line keeps its last value; events correct it.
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
      const [packs, status] = await Promise.all([
        listPacks(),
        getSpeechStatus(),
      ]);
      if (!isCurrent()) return;
      this.packs = packs;
      this.status = status;
      this.errorMessage = undefined;
    } catch (error) {
      if (isCurrent())
        this.errorMessage = message(error, "Could not load speech models.");
    } finally {
      if (isCurrent()) this.loading = false;
    }
  }
}
