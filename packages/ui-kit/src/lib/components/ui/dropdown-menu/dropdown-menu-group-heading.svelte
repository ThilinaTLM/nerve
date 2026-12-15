<script lang="ts">
import { DropdownMenu as DropdownMenuPrimitive } from "bits-ui";
import { cn } from "@nervekit/ui-kit/utils";

let {
  ref = $bindable(null),
  class: className,
  ...restProps
}: DropdownMenuPrimitive.GroupHeadingProps = $props();
</script>

<!-- Quiet caption that names a group or radio group of the menu. -->
<DropdownMenuPrimitive.GroupHeading
  bind:ref
  data-slot="dropdown-menu-group-heading"
  class={cn("px-1.5 py-1 text-caption text-muted-foreground", className)}
  {...restProps}
/>
