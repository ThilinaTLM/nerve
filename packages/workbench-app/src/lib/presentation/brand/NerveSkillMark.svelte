<script lang="ts">
/** Built-in Nerve skill: the Nerve mark (two posts and a pulse) with a sparkle, the skill sign, cut into its top-right corner. Sized and coloured like a Lucide icon via class. */
let { class: className = "" }: { class?: string } = $props();
const uid = $props.id();
const maskId = `nerve-skill-mark-${uid}`;
</script>

<svg
  width="24"
  height="24"
  viewBox="0 0 24 24"
  fill="none"
  aria-hidden="true"
  class={className}
>
  <mask id={maskId}>
    <rect width="24" height="24" fill="white" />
    <circle cx="19.5" cy="4.5" r="5.75" fill="black" />
  </mask>
  <g
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    mask={`url(#${maskId})`}
  >
    <path d="M3 20.5V8M16.5 20.5V8" />
    <path d="M3 8l5.25 4.75 1.75-1.75 1.75 5.25 4.75 4.25" />
  </g>
  <path
    fill="currentColor"
    d="M19.5 0c.45 2.5 1.95 4.05 4.5 4.5-2.55.45-4.05 2-4.5 4.5-.45-2.5-1.95-4.05-4.5-4.5 2.55-.45 4.05-2 4.5-4.5Z"
  />
</svg>
