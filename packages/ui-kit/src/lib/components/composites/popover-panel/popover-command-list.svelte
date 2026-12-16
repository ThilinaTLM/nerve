<!--
@component
Command-palette list: a search field over grouped rows with arrow-key navigation and Enter to choose. Rows are filtered by every word of the query against `label`, `group` and `keywords`. Use it inline or inside a `FloatingPanel`.
-->

<script lang="ts" generics="Item extends CommandItem">
import { onMount, type Component, type Snippet } from "svelte";
import Check from "@lucide/svelte/icons/check";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import {
  filterCommandItems,
  type CommandItem,
} from "../../../collections/command-filter.js";
import SearchInput from "../search-input/search-input.svelte";
import PopoverSearch from "./popover-search.svelte";
import PopoverBody from "./popover-body.svelte";
import PopoverSection from "./popover-section.svelte";
import PopoverFooter from "./popover-footer.svelte";
import PopoverRow from "../select-row/select-row.svelte";
import { createListNavigation } from "./list-navigation.svelte.js";
import { usePopoverPresentation } from "./presentation.js";

let {
  items,
  query = $bindable(""),
  placeholder = "Search",
  ariaLabel,
  isSelected = () => false,
  isDisabled = () => false,
  onChoose,
  row,
  icon,
  groupIcon,
  rowMode = "button",
  empty = "No matching choices.",
  stableHeight,
  autofocus = true,
  leading,
  searchable = true,
  multiple = false,
  onApply,
  onCancel,
  applyLabel = "Apply",
}: {
  /** Rows to list (`CommandItem`; extra fields allowed). */
  items: Item[];
  /** Search text; `bind:query`. */
  query?: string;
  /** Hint of the search field. */
  placeholder?: string;
  /** Accessible name of the list. */
  ariaLabel: string;
  /** Marks a row as selected (check mark). */
  isSelected?: (item: Item) => boolean;
  /** Rows that cannot be chosen. */
  isDisabled?: (item: Item) => boolean;
  /** Called with the row the user chose (Enter or click). */
  onChoose: (item: Item) => void;
  /** Replaces a row's label; receives the item and `{ active, selected }`. */
  row?: Snippet<[Item, { active: boolean; selected: boolean }]>;
  /** Leading glyph for button rows, before the label. */
  icon?: Snippet<[Item]>;
  /** Mark before a group's label, by group name. */
  groupIcon?: (
    group: string,
  ) => Component<{ class?: string; "aria-hidden"?: "true" }> | undefined;
  /** Container rows render custom content directly and allow embedded controls.
   * Their controls never choose the row; disabled rows keep those controls usable. */
  rowMode?: "button" | "container";
  /** Shown when no row matches: text or a snippet. */
  empty?: string | Snippet;
  /** CSS height that stops the list jumping while filtering. */
  stableHeight?: string;
  /** Focuses the search field on mount (default true). */
  autofocus?: boolean;
  /** Non-searchable content at the top of the list, below the search field.
   * When present, the empty message is shown only for a non-empty query. */
  leading?: Snippet;
  /** `false` hides the search field (short lists). Arrow keys, Home/End and
   * Enter keep working through an invisible field; typing does nothing. */
  searchable?: boolean;
  /** Several rows can be selected. `onChoose` toggles a row (the caller owns
   * the selection) and the list stays open; Space toggles the highlighted row,
   * Enter and the footer's apply button call `onApply`, Cancel calls `onCancel`. */
  multiple?: boolean;
  /** With `multiple`: called by the apply button. */
  onApply?: () => void;
  /** With `multiple`: called by the cancel button. */
  onCancel?: () => void;
  /** Text of the apply button. */
  applyLabel?: string;
} = $props();
const id = $props.id();
let input = $state<HTMLInputElement | null>(null);
let viewport = $state<HTMLDivElement>();
const groups = $derived(filterCommandItems(items, query));
const enabled = $derived(
  groups.flatMap((group) => group.items).filter((item) => !isDisabled(item)),
);
const rowId = (item: Item) => `${id}-${encodeURIComponent(item.key)}`;
const navigation = createListNavigation({
  items: () => enabled,
  getId: rowId,
  viewport: () => viewport,
  onChoose: (item) => onChoose(item),
});
$effect(() => {
  void query;
  navigation.reset();
});
const presentation = usePopoverPresentation();
onMount(() => {
  // Let the primitive capture the trigger as its restore target first.
  // A sheet is a touch surface: focusing search would raise the keyboard.
  if (!autofocus || presentation() === "sheet") return;
  const frame = requestAnimationFrame(() => input?.focus());
  return () => cancelAnimationFrame(frame);
});
function chooseContainer(event: MouseEvent | KeyboardEvent, item: Item) {
  if (isDisabled(item) || event.defaultPrevented) return;
  const target = event.target;
  if (
    target instanceof Element &&
    target.closest(
      'button, input, select, textarea, a, label, [role="button"], [role="switch"], [role="checkbox"]',
    )
  )
    return;
  onChoose(item);
}
function keydown(event: KeyboardEvent) {
  if (!searchable && event.key.length === 1 && !event.ctrlKey && !event.metaKey)
    event.preventDefault();
  if (multiple && event.key === "Enter") {
    event.preventDefault();
    onApply?.();
  } else if (multiple && event.key === " " && navigation.index >= 0) {
    event.preventDefault();
    navigation.chooseActive();
  } else if (event.key === "Enter") {
    event.preventDefault();
    navigation.chooseActive();
  } else navigation.handleKeydown(event);
}
</script>

<PopoverSearch class={searchable ? "pt-2" : "sr-only"}>
  <SearchInput
    bind:value={query}
    bind:ref={input}
    {placeholder}
    {ariaLabel}
    controls={id}
    activeDescendant={navigation.activeDescendant}
    onkeydown={keydown}
  />
</PopoverSearch>
<!-- A row that took focus (a click) also applies on Enter, not only the search field. -->
<div
  class="contents"
  role="presentation"
  onkeydown={(event) => {
    if (multiple && event.key === "Enter") {
      event.preventDefault();
      onApply?.();
    }
  }}
>
  <PopoverBody
    bind:ref={viewport}
    {id}
    role="listbox"
    {ariaLabel}
    {stableHeight}
  >
    {#if leading}<div role="group" class="contents">
        {@render leading()}
      </div>{/if}
    {#each groups as group (group.group)}
      <PopoverSection
        label={group.group}
        icon={group.group ? groupIcon?.(group.group) : undefined}
        class="gap-px"
      >
        {#each group.items as item (item.key)}
          {@const detail =
            !row && "detail" in item && typeof item.detail === "string"
              ? item.detail
              : undefined}
          {#snippet leading()}{@render icon?.(item)}{/snippet}
          {#snippet checkMark()}<Check
              class="size-3.5 text-primary"
              aria-hidden="true"
            />{/snippet}
          {#snippet customLabel()}{@render row?.(item, {
              active: navigation.activeDescendant === rowId(item),
              selected: isSelected(item),
            })}{/snippet}
          {#if rowMode === "container"}
            <div
              id={rowId(item)}
              role="option"
              tabindex={-1}
              aria-selected={isSelected(item)}
              data-disabled={isDisabled(item) || undefined}
              class={[
                "min-h-control rounded-md text-ui",
                isSelected(item) && "bg-selected",
                navigation.activeDescendant === rowId(item) &&
                  "outline outline-1 -outline-offset-1 outline-focus",
              ]}
              onclick={(event) => chooseContainer(event, item)}
              onkeydown={(event) => {
                if (
                  event.key === "Enter" &&
                  event.target === event.currentTarget
                ) {
                  chooseContainer(event, item);
                  event.preventDefault();
                }
              }}
            >
              {#if row}{@render row(item, {
                  active: navigation.activeDescendant === rowId(item),
                  selected: isSelected(item),
                })}{:else}{item.label}{/if}
            </div>
          {:else}
            <PopoverRow
              id={rowId(item)}
              role="option"
              tabindex={-1}
              aria-selected={isSelected(item)}
              icon={icon ? leading : undefined}
              trailing={multiple && isSelected(item) ? checkMark : undefined}
              label={row ? customLabel : item.label}
              {detail}
              title={detail}
              highlighted={navigation.activeDescendant === rowId(item)}
              selected={isSelected(item)}
              disabled={isDisabled(item)}
              onclick={() => onChoose(item)}
            />
          {/if}
        {/each}
      </PopoverSection>
    {:else}
      {#if !leading || query}<div
          class="px-3 py-6 text-center text-ui text-muted-foreground"
        >
          {#if typeof empty === "string"}{empty}{:else}{@render empty()}{/if}
        </div>{/if}
    {/each}
  </PopoverBody>
</div>
{#if multiple}
  <PopoverFooter class="justify-end">
    <Button variant="ghost" onclick={() => onCancel?.()}>Cancel</Button>
    <Button onclick={() => onApply?.()}>{applyLabel}</Button>
  </PopoverFooter>
{/if}
