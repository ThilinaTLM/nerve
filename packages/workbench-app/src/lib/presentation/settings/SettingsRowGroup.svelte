<!--
  Rows of one setting in a divided section: a switch and the rows that refine it
  while it is on (strategy, mode). The section's rule separates groups, not the
  rows inside one, and the refining rows sit closer to the row they belong to.
-->
<script lang="ts">
import type { Snippet } from "svelte";

let { children }: { children: Snippet } = $props();
</script>

<div class="grid [&>*+*]:-mt-2">
  {@render children()}
</div>
