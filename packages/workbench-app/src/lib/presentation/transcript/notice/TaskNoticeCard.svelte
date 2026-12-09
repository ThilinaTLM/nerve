<script lang="ts">
import type { TaskResultNotice } from "../../state/transcript-types";
import { getConversationUiCapabilities } from "../../context.svelte";
import ToolOutputBlock from "../../tools/tool-call/ToolOutputBlock.svelte";
import NoticeCard from "./NoticeCard.svelte";
import {
  launchOutputPreview,
  taskResultNoticeModel,
} from "./task-result-notice";

type Props = {
  notice: TaskResultNotice;
  onOpenTask?: (taskId: string) => void;
};

let { notice, onOpenTask }: Props = $props();

const { launchRun } = getConversationUiCapabilities();
const launch = $derived(notice.taskKind === "launch");
const model = $derived(
  taskResultNoticeModel(notice, {
    onOpenTask,
    launchRun: launch && notice.taskId ? launchRun?.(notice.taskId) : undefined,
  }),
);
const command = $derived(notice.command?.trim() ? notice.command : "");
const multilineCommand = $derived(command.includes("\n") ? command : "");
const output = $derived.by(() => {
  const text = launch
    ? launchOutputPreview(notice.output ?? "")
    : (notice.output ?? "");
  return text.trim() ? text : "";
});
const bodyVisible = $derived(Boolean(multilineCommand || output));
// The preview shows the last lines; the dialog holds the output the agent received.
const details = $derived(
  launch && output
    ? {
        title: `${model.badge} details`,
        description: notice.taskName,
        text: notice.output ?? "",
      }
    : undefined,
);
const layoutRevision = $derived(
  `${notice.event ?? "unknown"}:${notice.status ?? "none"}:${multilineCommand ? "command" : "inline"}:${output ? "output" : "no-output"}`,
);
</script>

<NoticeCard notice={model} {layoutRevision} {bodyVisible} {details}>
  {#if multilineCommand}
    <section class="grid gap-1" aria-label="Task command">
      <ToolOutputBlock text={multilineCommand} language="bash" />
    </section>
  {/if}
  {#if output}
    <section
      class="grid gap-1"
      aria-label={launch ? "Launch output" : "Task output"}
    >
      <ToolOutputBlock text={output} direction="tail" terminal />
    </section>
  {/if}
</NoticeCard>
