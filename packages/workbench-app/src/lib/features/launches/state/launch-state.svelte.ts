import type { LaunchRecord } from "$lib/api";

export const launchState = $state({
  launches: [] as LaunchRecord[],
  selectedLaunchId: undefined as string | undefined,
  selectedRunByEntry: {} as Record<string, string>,
  openLaunchTabIds: [] as string[],
});
