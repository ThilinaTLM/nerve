import type { ModelSelection } from "@nervekit/contracts/models";
import { modelKey } from "$lib/presentation/utils/model";
import { CreationPreferencesState } from "../../../state/creation-preferences.svelte";

/**
 * The user's scoped models, shared by the Scoped models page and its header's
 * Add model action. Changes show at once and save in order, so several models
 * can be added or removed in quick succession.
 */
export class ScopedModelsController {
  readonly preferences = new CreationPreferencesState();
  #pending = $state<ModelSelection[]>();
  #flushing = false;

  get loaded(): boolean {
    return this.preferences.result?.status === "available";
  }

  get scopedModels(): ModelSelection[] {
    const result = this.preferences.result;
    return (
      this.#pending ??
      (result?.status === "available" ? result.effective.scopedModels : []) ??
      []
    );
  }

  get error(): string | undefined {
    return this.preferences.error;
  }

  load(): Promise<void> {
    return this.preferences.load({ scope: "user" });
  }

  /** Reloads on outside changes; returns the stop function. */
  observe(): () => void {
    return this.preferences.observe();
  }

  has(model: ModelSelection): boolean {
    const key = modelKey(model);
    return this.scopedModels.some((selection) => modelKey(selection) === key);
  }

  add(model: ModelSelection): void {
    if (this.has(model)) return;
    void this.#commit([
      ...this.scopedModels,
      { provider: model.provider, modelId: model.modelId },
    ]);
  }

  remove(model: ModelSelection): void {
    const key = modelKey(model);
    void this.#commit(
      this.scopedModels.filter((selection) => modelKey(selection) !== key),
    );
  }

  async #commit(next: ModelSelection[]): Promise<void> {
    this.#pending = next;
    if (this.#flushing) return;
    this.#flushing = true;
    try {
      while (this.#pending) {
        const target: ModelSelection[] = this.#pending;
        await this.preferences.save({ scopedModels: target });
        if (this.preferences.error || this.#pending === target) {
          this.#pending = undefined;
          break;
        }
      }
    } finally {
      this.#flushing = false;
    }
  }
}
