<script lang="ts">
/** Agent Browser mark: its favicon, a triangle knocked out of a disc. Sized and coloured like a Lucide icon via class. */
let { class: className = "" }: { class?: string } = $props();
</script>

<svg
  width="24"
  height="24"
  viewBox="0 0 24 24"
  fill="currentColor"
  aria-hidden="true"
  class={className}
>
  <path
    fill-rule="evenodd"
    d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20Zm0 4.5-5.25 9.25h10.5Z"
  />
</svg>
