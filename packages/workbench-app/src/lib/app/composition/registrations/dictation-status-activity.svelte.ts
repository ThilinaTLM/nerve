import { untrack } from "svelte";
import { dictationStatus } from "$lib/application/dictation/dictation-status.svelte";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";

/** Keeps dictation's readiness current for every mic, once startup is past the critical phase. */
export function createDictationStatusActivity(): void {
  $effect(() => {
    if (!workbenchStartupState.progressiveActive) return;
    untrack(() => dictationStatus.start());
    return () => dictationStatus.stop();
  });
}
