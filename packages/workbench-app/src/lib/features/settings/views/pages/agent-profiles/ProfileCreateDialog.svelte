<!--
  Names a new or duplicated profile before it is created: the label, and the
  ID agents refer to it by. The ID follows the label until it is typed in,
  and cannot change after creation.
-->
<script lang="ts">
import FormDialog from "@nervekit/ui-kit/components/composites/form-dialog";
import { Input } from "@nervekit/ui-kit/components/ui/input";
import { Label } from "@nervekit/ui-kit/components/ui/label";
import {
  normalizeProfileName,
  profileIdFromLabel,
  profileIdProblem,
} from "./profile-changes";
import type { NewProfileHead } from "./profiles-store.svelte";

let {
  open = $bindable(false),
  title,
  description,
  submitLabel,
  initialLabel,
  fallbackId,
  taken,
  onSubmit,
}: {
  open?: boolean;
  title: string;
  description?: string;
  submitLabel: string;
  initialLabel: string;
  /** The suggested ID when the label has no usable characters. */
  fallbackId: string;
  /** IDs in use; a new profile may not shadow any of them. */
  taken: readonly string[];
  /** Creates the profile; a thrown error is shown in the dialog. */
  onSubmit: (head: NewProfileHead) => Promise<void>;
} = $props();

const fieldId = $props.id();
let label = $state("");
let id = $state("");
let pending = $state(false);
let error = $state<string>();
let wasOpen = false;
$effect(() => {
  if (open && !wasOpen) {
    label = initialLabel;
    id = "";
    error = undefined;
  }
  wasOpen = open;
});

const suggestedId = $derived(profileIdFromLabel(label, fallbackId, taken));
const typedId = $derived(id.trim());
const effectiveId = $derived(typedId || suggestedId);
const problem = $derived(profileIdProblem(effectiveId, taken));

async function submit(): Promise<void> {
  if (problem) return;
  pending = true;
  error = undefined;
  try {
    await onSubmit({ name: effectiveId, label: label.trim() || effectiveId });
    open = false;
  } catch (cause) {
    error = cause instanceof Error ? cause.message : String(cause);
  } finally {
    pending = false;
  }
}
</script>

<FormDialog
  bind:open
  {title}
  {description}
  {submitLabel}
  submitDisabled={Boolean(problem)}
  busy={pending}
  {error}
  bodyClass="gap-3"
  onSubmit={submit}
>
  <div class="grid gap-1.5">
    <Label for={`${fieldId}-label`}>Label</Label>
    <Input id={`${fieldId}-label`} bind:value={label} autocomplete="off" />
  </div>
  <div class="grid gap-1.5">
    <Label for={`${fieldId}-id`}>ID</Label>
    <Input
      id={`${fieldId}-id`}
      class="font-mono"
      value={id}
      oninput={(event) => {
        id = normalizeProfileName(event.currentTarget.value);
        event.currentTarget.value = id;
      }}
      placeholder={suggestedId}
      autocomplete="off"
      spellcheck={false}
    />
    {#if problem}
      <p class="text-caption text-destructive">{problem}</p>
    {:else}
      <p class="text-caption text-muted-foreground">
        Agents use this ID to refer to the profile. It cannot be changed later.
      </p>
    {/if}
  </div>
</FormDialog>
