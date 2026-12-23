<script lang="ts">
import { StatusDot } from "@nervekit/ui-kit/components/composites/status-dot";

type Props = {
  /** A failed save, or a restart that saved changes need. */
  tone: "destructive" | "warning";
  text: string;
};

let { tone, text }: Props = $props();
</script>

<!-- `settings-sidebar-status` is the placement hook the settings shell uses to
     move this row into the title row in its compact container layout. -->
<div
  role="status"
  class="settings-sidebar-status grid grid-cols-[auto_minmax(0,1fr)] items-start gap-2 border-t border-t-border-subtle px-1.5 pt-3 pb-0"
>
  <StatusDot {tone} class="mt-1" />
  <p class="min-w-0 break-words text-caption text-muted-foreground">{text}</p>
</div>
