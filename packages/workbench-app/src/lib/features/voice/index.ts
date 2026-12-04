export { default as ReadAloudSettings } from "./views/ReadAloudSettings.svelte";
export { default as ReadAloudPageActions } from "./views/ReadAloudPageActions.svelte";
export { ReadAloudSettingsController } from "./read-aloud-settings.svelte";
export { speakableSelection, speakableText } from "./speakable-text";
export {
  openReadAloudSettings,
  speechPlayer,
  speechRequestFor,
  type DocumentReadRequest,
  type ReadingSource,
  type SpeechHighlight,
  type SpeechPlayerStatus,
} from "./speech-player.svelte";
export { readAloudHighlight } from "./read-aloud-highlight.svelte";
export { documentReadingKey, readAloudReady } from "./read-aloud-ready";
export { ReadAloudFollow } from "./read-aloud-follow.svelte";
export { saveSpeechSettings, SPEED_CHOICES } from "./read-aloud-settings";
