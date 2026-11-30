<script lang="ts">
import { ansiToHtml } from "@nervekit/ui-kit/terminal/ansi";

let { text }: { text: string } = $props();
const html = $derived(ansiToHtml(text, { linkifyUrls: true }));
</script>

<span class="terminal-output">
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- ansiToHtml escapes terminal text and emits only controlled ANSI spans and HTTP(S) links. -->
  {@html html}
</span>
