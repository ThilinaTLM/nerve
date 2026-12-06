import type {
  DictationState,
  TranscriptionEngineStatus,
  TranscriptionStatus,
} from "@nervekit/contracts/transcription";
import {
  onEvent,
  onWorkbenchReconnect,
} from "$lib/application/events/workbench-event-bus";
import { requestWorkbench } from "$lib/application/startup/workbench-connection";
import { ControllerLifecycle } from "$lib/platform/lifecycle/controller-lifecycle";
import { LatestUpdate } from "$lib/platform/lifecycle/latest-update";
import { dictationSetupTitle } from "./dictation-readiness";

/**
 * Whether dictation can record, and the local engine's status, for the whole
 * app (composer and ask_user mics, Settings › Dictation): read with
 * `transcription.status` and kept current by `transcription.changed`, which
 * the daemon also publishes when a model pack's install state changes.
 */
class DictationStatus {
  status = $state.raw<TranscriptionStatus | undefined>();
  #life = new ControllerLifecycle();
  /** A response to an older request never replaces a newer status. */
  #latest = new LatestUpdate();

  /** Undefined until the first status arrives. */
  get dictation(): DictationState | undefined {
    return this.status?.dictation;
  }

  get engine(): TranscriptionEngineStatus | undefined {
    return this.status?.engine;
  }

  get ready(): boolean {
    return this.status?.dictation.ready === true;
  }

  /** The mic's title while it opens Settings instead of recording. */
  get setupTitle(): string | undefined {
    return dictationSetupTitle(this.status?.dictation);
  }

  /** Loads the status and follows its changes until `stop`. */
  start(): void {
    this.#life.restart((scope) => {
      scope.onDispose(
        onEvent("transcription.changed", (event) => {
          this.#latest.touch();
          this.status = event.data as TranscriptionStatus;
        }),
      );
      scope.onDispose(onWorkbenchReconnect(() => void this.refresh()));
      void this.refresh();
    });
  }

  stop(): void {
    this.#life.dispose();
  }

  async refresh(): Promise<void> {
    const isCurrent = this.#life.capture();
    const isLatest = this.#latest.begin();
    try {
      const status = await requestWorkbench("transcription.status", {});
      if (isCurrent() && isLatest()) this.status = status;
    } catch {
      // Keep the last status; the next event or reconnect corrects it.
    }
  }

  /** Drops the loaded local model; throws when the daemon refuses. */
  async unload(): Promise<void> {
    const isLatest = this.#latest.begin();
    const status = await requestWorkbench("transcription.unload", {});
    if (isLatest()) this.status = status;
  }
}

export const dictationStatus = new DictationStatus();
