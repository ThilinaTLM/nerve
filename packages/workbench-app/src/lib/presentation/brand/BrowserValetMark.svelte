<script lang="ts">
/** Browser Valet mark: its extension icon, two posts joined by a pulse line knocked out of a rounded tile. Sized and coloured like a Lucide icon via class. */
let { class: className = "" }: { class?: string } = $props();
const uid = $props.id();
const maskId = `browser-valet-mark-${uid}`;
</script>

<svg
  width="24"
  height="24"
  viewBox="0 0 24 24"
  fill="currentColor"
  aria-hidden="true"
  class={className}
>
  <mask id={maskId}>
    <rect x="2" y="2" width="20" height="20" rx="5" fill="white" />
    <g
      fill="none"
      stroke="black"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <path d="M7.25 17V7M16.75 17V7" />
      <path d="M7.25 13.5h2.5L12 9l2.25 4.5h2.5" />
    </g>
  </mask>
  <rect x="2" y="2" width="20" height="20" rx="5" mask={`url(#${maskId})`} />
</svg>
