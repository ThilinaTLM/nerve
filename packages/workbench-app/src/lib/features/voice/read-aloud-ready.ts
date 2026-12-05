import type { SpeechSettings } from "@nervekit/contracts/speech";

/** Whether read aloud can read now: it is on and has a model (Settings › App › Read aloud). */
export function readAloudReady(
  speech: Pick<SpeechSettings, "enabled" | "engine"> | undefined,
): boolean {
  return Boolean(speech?.enabled && speech.engine);
}

/** The reading key of a file tab's document (`speechPlayer.isReading`). */
export function documentReadingKey(fileTabId: string): string {
  return `file:${fileTabId}`;
}
