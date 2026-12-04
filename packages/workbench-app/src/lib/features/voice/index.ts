export { default as ReadAloudSettings } from "./views/ReadAloudSettings.svelte";
export { default as ReadAloudPageActions } from "./views/ReadAloudPageActions.svelte";
export { ReadAloudSettingsController } from "./read-aloud-settings.svelte";
export { speakableSelection, speakableText } from "./speakable-text";
export {
  openReadAloudSettings,
  speechPlayer,
  speechRequestFor,
  type SpeechPlayerStatus,
} from "./speech-player.svelte";
export { readAloudHighlight } from "./read-aloud-highlight.svelte";
