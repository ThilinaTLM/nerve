<script lang="ts">
import { Callout } from "@nervekit/ui-kit/components/composites/callout";
import ConfigurationRepairDialog from "../capabilities/ConfigurationRepairDialog.svelte";
import { Button } from "@nervekit/ui-kit/components/ui/button";
import type { PreferenceScope } from "@nervekit/contracts/agent-configuration";
import ProjectCapabilityTrustNotice from "../capabilities/ProjectCapabilityTrustNotice.svelte";
import { clampThinkingLevelForModel } from "$lib/presentation/state/thinking-levels";
import ArrowRight from "@lucide/svelte/icons/arrow-right";
import type { ModelSelection, ThinkingLevel } from "@nervekit/contracts/models";
import type { LeadSettingsOverrides } from "@nervekit/contracts/agent-configuration";
import {
  defaultCacheWarmingSettings,
  defaultSettings,
  defaultToolOutputClearingSettings,
} from "@nervekit/contracts/settings";
import SelectField, {
  type SelectItem,
} from "@nervekit/ui-kit/components/composites/select-field";
import { cacheWarmingModeOptions } from "./cache-warming-options";
import { toolOutputClearingModeOptions } from "./tool-output-clearing-options";
import { Input } from "@nervekit/ui-kit/components/ui/input";
import { Skeleton } from "@nervekit/ui-kit/components/ui/skeleton";
import { Switch } from "@nervekit/ui-kit/components/ui/switch";
import { DEFAULT_AGENT_PROFILE } from "@nervekit/contracts/agent-profiles";
import type { AuthProviderMetadata, ModelInfo, Settings } from "$lib/api";
import { openSettingsPane } from "$lib/application/settings";
import { permissionRuleSetCatalog } from "$lib/application/permissions/permission-rule-set-catalog.svelte";
import { LayeredAgentState } from "$lib/application/agent-configuration/layered-agent-state.svelte";
import { workbenchStartupState } from "$lib/application/startup/workbench-startup-state.svelte";
import { projectColumns } from "../../../state/project-columns.svelte";
import { CreationPreferencesState } from "../../../state/creation-preferences.svelte";
import ModelPicker from "$lib/presentation/model-picker/ModelPicker.svelte";
import {
  LayerRow,
  SettingsRowGroup,
  SettingsSection,
  SplitColumns,
  type SettingsLayer,
} from "$lib/presentation/settings";
import {
  compactionProfileItems,
  parseTokenLimitInput,
  TOKEN_LIMIT_INPUT_MAX,
  TOKEN_LIMIT_INPUT_MIN,
  tokenLimitInput,
  tokenLimitText,
} from "$lib/presentation/settings/compaction-options";
import {
  authenticatedRealModelOptions,
  modelDisplayName,
  modelKey,
} from "$lib/presentation/utils/model";
import {
  ensureProfilesFor,
  leadProfileOptions,
  profileLabelFor,
} from "../../shared/profile-options.svelte";
import { isDefaultEligible } from "../permissions/permission-rule-sets-view";
let {
  projectId,
  projectName,
  models = [],
  authProviders = [],
}: {
  /** The open project; without one the page has a single (User) column. */
  projectId?: string;
  projectName?: string;
  models?: ModelInfo[];
  authProviders?: AuthProviderMetadata[];
  settingsDraft?: Settings;
} = $props();
const layered = $derived(!!projectId && !!projectName);
/** The project's column is shown next to User (header switch); otherwise the page is User-only. */
const columns = $derived(layered && projectColumns.general);
const clamp = (model: ModelSelection, level: ThinkingLevel) => {
  const known = models.find((m) => modelKey(m) === modelKey(model));
  return known ? clampThinkingLevelForModel(level, known) : level;
};
const agent = new LayeredAgentState(() => ({ projectId, layered }), clamp);
agent.connect(() => models);
const { user: userState, project: projectState } = agent;
const userPrefs = new CreationPreferencesState();
const projectPrefs = new CreationPreferencesState();
let repairOpen = $state<Record<"user" | "project", boolean>>({
  user: false,
  project: false,
});
$effect(() => {
  if (!workbenchStartupState.progressiveActive) return;
  void userPrefs.load({ scope: "user" });
});
$effect(() => {
  if (!workbenchStartupState.progressiveActive || !projectId) return;
  void projectPrefs.load({ scope: "project", projectId });
  void permissionRuleSetCatalog.ensure(projectId);
});
$effect(() => {
  if (!workbenchStartupState.progressiveActive) return;
  ensureProfilesFor(projectId ? "project" : "user", projectId);
});
$effect(() => userPrefs.observe());
$effect(() => projectPrefs.observe());

type Layer = SettingsLayer;
type Defaults = {
  model?: ModelSelection;
  thinkingLevel: ThinkingLevel;
  permissionRuleSetId: string;
};
function display(settings: LeadSettingsOverrides, startProfile?: string) {
  return {
    startProfile,
    defaults: {
      model: settings.model,
      thinkingLevel:
        settings.reasoningLevel ?? defaultSettings.defaultThinkingLevel,
      permissionRuleSetId:
        settings.permissionRuleSetId ??
        defaultSettings.defaultPermissionRuleSetId,
    },
    compaction: { ...defaultSettings.compaction, ...settings.compaction },
    cacheWarming: { ...defaultCacheWarmingSettings, ...settings.cacheWarming },
    toolOutputClearing: {
      ...defaultToolOutputClearingSettings,
      ...settings.toolOutputClearing,
    },
  };
}
const prefs = { user: userPrefs, project: projectPrefs } as const;
function creationOf(layer: Layer) {
  const result = prefs[layer].result;
  return result?.status === "available" ? result : undefined;
}
/** What applies at the layer. */
const valuesOf = (layer: Layer) => {
  const resolution = agent.editor(layer).resolution;
  return resolution
    ? display(
        resolution.settings,
        creationOf(layer)?.effective.defaultAgentProfile,
      )
    : undefined;
};
const userValues = $derived(valuesOf("user"));
/** The project column: a locked (untrusted) file shows User's values. */
const locked = $derived(agent.locked);
/** The user's file is not in effect: the User column shows what is, read-only. */
const userLocked = $derived(agent.userLocked);
const projectValues = $derived(locked ? userValues : valuesOf("project"));
const defaults = $derived(
  display(
    userState.inherited?.settings ?? {},
    userPrefs.inherited?.defaultAgentProfile,
  ),
);
const ready = $derived(!!userValues && (!layered || !!projectValues));

type Key =
  | "startProfile"
  | "model"
  | "permission"
  | "auto"
  | "strategy"
  | "percent"
  | "tokenLimit"
  | "warm"
  | "warmMode"
  | "clear"
  | "clearMode";
const pointers: Record<Exclude<Key, "model">, string> = {
  startProfile: "/defaultAgentProfile",
  permission: "/permissionRuleSetId",
  auto: "/compaction/auto",
  strategy: "/compaction/profile",
  percent: "/compaction/customTriggerPercent",
  tokenLimit: "/compaction/triggerTokenLimit",
  warm: "/cacheWarming/enabled",
  warmMode: "/cacheWarming/mode",
  clear: "/toolOutputClearing/enabled",
  clearMode: "/toolOutputClearing/mode",
};
/** Settings groups edited one field per row; the row's key names the field's pointer. */
type Group = "compaction" | "cacheWarming" | "toolOutputClearing";
type GroupKey = Exclude<Key, "startProfile" | "model" | "permission">;
const groupOf = (key: GroupKey) => pointers[key].split("/")[1] as Group;
const fieldOf = (key: GroupKey) => pointers[key].split("/")[2];
const valueAt = (v: Display, key: GroupKey): unknown =>
  (v[groupOf(key)] as Record<string, unknown>)[fieldOf(key)];
function isSet(layer: Layer, key: Key): boolean {
  const overrides = agent.editor(layer).overrides;
  switch (key) {
    case "startProfile":
      return prefs[layer].overrides.defaultAgentProfile !== undefined;
    case "model":
      return (
        overrides.model !== undefined || overrides.reasoningLevel !== undefined
      );
    case "permission":
      return overrides.permissionRuleSetId !== undefined;
    default:
      return (
        (overrides[groupOf(key)] as Record<string, unknown> | undefined)?.[
          fieldOf(key)
        ] !== undefined
      );
  }
}
type Display = ReturnType<typeof display>;
/** A comparable form of one key's value. */
function cmp(key: Key, v: Display): string {
  switch (key) {
    case "startProfile":
      return v.startProfile ?? DEFAULT_AGENT_PROFILE;
    case "model":
      return `${v.defaults.model ? modelKey(v.defaults.model) : ""}|${v.defaults.thinkingLevel}`;
    case "permission":
      return v.defaults.permissionRuleSetId;
    default:
      return String(valueAt(v, key));
  }
}
async function clear(layer: Layer, key: Key): Promise<void> {
  if (key === "startProfile")
    await prefs[layer].save({}, ["/overrides/defaultAgentProfile"]);
  else
    await agent
      .editor(layer)
      .save(
        {},
        key === "model"
          ? ["/overrides/model", "/overrides/reasoningLevel"]
          : [`/overrides${pointers[key]}`],
      );
}
/**
 * Sets a value at a layer. A choice equal to what the layer would inherit is
 * dropped, and a User change that makes User equal the project's own choice
 * clears that choice, so nothing needs a "follow" state.
 */
async function set(
  layer: Layer,
  key: Key,
  next: Display,
  write: (layer: Layer) => Promise<void>,
): Promise<void> {
  const inheritedFrom = layer === "user" ? defaults : userValues;
  if (inheritedFrom && cmp(key, next) === cmp(key, inheritedFrom)) {
    if (isSet(layer, key)) await clear(layer, key);
  } else await write(layer);
  if (
    layer === "user" &&
    layered &&
    projectValues &&
    isSet("project", key) &&
    cmp(key, projectValues) === cmp(key, next)
  )
    await clear("project", key);
}
/** The row's value with one part replaced, for the comparison. */
const patched = (layer: Layer, patch: (v: Display) => Display) =>
  patch(
    structuredClone(
      $state.snapshot(layer === "user" ? userValues! : projectValues!),
    ),
  );

function setStartProfile(layer: Layer, defaultAgentProfile: string) {
  void set(
    layer,
    "startProfile",
    patched(layer, (v) => ({ ...v, startProfile: defaultAgentProfile })),
    (l) => prefs[l].save({ defaultAgentProfile }),
  );
}
function setModel(
  layer: Layer,
  next: { model?: ModelSelection; thinkingLevel: ThinkingLevel },
) {
  void set(
    layer,
    "model",
    patched(layer, (v) => ({
      ...v,
      defaults: {
        ...v.defaults,
        model: next.model ?? v.defaults.model,
        thinkingLevel: next.thinkingLevel,
      },
    })),
    (l) =>
      agent.editor(l).save({
        ...(next.model ? { model: next.model } : {}),
        reasoningLevel: next.thinkingLevel,
      }),
  );
}
function setPermission(layer: Layer, permissionRuleSetId: string) {
  void set(
    layer,
    "permission",
    patched(layer, (v) => ({
      ...v,
      defaults: { ...v.defaults, permissionRuleSetId },
    })),
    (l) => agent.editor(l).save({ permissionRuleSetId }),
  );
}
/** Sets the one field a group row edits. */
function setField(layer: Layer, key: GroupKey, value: unknown) {
  const group = groupOf(key);
  const patch = { [fieldOf(key)]: value };
  void set(
    layer,
    key,
    patched(layer, (v) => ({ ...v, [group]: { ...v[group], ...patch } })),
    (l) => agent.editor(l).save({ [group]: patch } as LeadSettingsOverrides),
  );
}
function setPercent(layer: Layer, value: string) {
  const n = Number(value);
  if (Number.isInteger(n) && n >= 60 && n <= 90) setField(layer, "percent", n);
}
function setTokenLimit(layer: Layer, value: string) {
  const limit = parseTokenLimitInput(value);
  if (limit !== undefined) setField(layer, "tokenLimit", limit);
}

const usableModels = $derived(
  authenticatedRealModelOptions(models, authProviders),
);
const ruleSets = $derived(permissionRuleSetCatalog.summaries(projectId));
const ruleSetOptions = $derived(
  ruleSets
    .filter(isDefaultEligible)
    .map((r) => ({ value: r.id, label: r.name })),
);
const profileOptions = $derived(
  leadProfileOptions().map((p) => ({ value: p.name, label: p.label })),
);
function modelText(d: Defaults): string {
  const found = models.find(
    (m) => d.model && modelKey(m) === modelKey(d.model),
  );
  return found
    ? modelDisplayName(found)
    : (d.model?.modelId ?? "No model chosen");
}
function ruleSetText(id: string) {
  return ruleSets.find((r) => r.id === id)?.name ?? id;
}
/** Reset affordances of a value row: User → built-in default, project → User. */
function resets(key: Key, text: (v: Display) => string) {
  return {
    userReset:
      !userLocked && isSet("user", key)
        ? {
            label: `Reset to default (${text(defaults)})`,
            onReset: () =>
              void clear("user", key).then(() => clearMatching(key)),
          }
        : undefined,
    projectReset:
      columns && !locked && isSet("project", key)
        ? {
            label: `Use the User value (${text(userValues!)})`,
            onReset: () => void clear("project", key),
          }
        : undefined,
  };
}
/** The project's name on a row it overrides while its column is hidden (also while its file is untrusted). */
function overridden(key: Key): string | undefined {
  return layered && !columns && isSet("project", key) ? projectName : undefined;
}
/** After User returns to its default, drop a project choice that now equals it. */
async function clearMatching(key: Key) {
  if (
    layered &&
    userValues &&
    projectValues &&
    isSet("project", key) &&
    cmp(key, projectValues) === cmp(key, defaults)
  )
    await clear("project", key);
}
/** Whether a column shows the value; a dependent row appears when either does. */
const anywhere = (test: (v: Display) => boolean) =>
  (!!userValues && test(userValues)) ||
  (columns && !!projectValues && test(projectValues));
const autoAnywhere = $derived(anywhere((v) => v.compaction.auto));
const clearAnywhere = $derived(anywhere((v) => v.toolOutputClearing.enabled));
const warmAnywhere = $derived(anywhere((v) => v.cacheWarming.enabled));
const customAnywhere = $derived(
  anywhere((v) => v.compaction.profile === "custom"),
);
const error = $derived(
  userState.error ??
    userPrefs.error ??
    (layered ? (projectState.error ?? projectPrefs.error) : undefined),
);
const repairs = $derived(
  (
    [
      ["user", { scope: "user" }],
      ...(projectId ? [["project", { scope: "project", projectId }]] : []),
    ] as [Layer, PreferenceScope][]
  ).filter(([layer]) => prefs[layer].result?.status === "unavailable"),
);
const reasoningConflict = $derived(
  userState.resolution?.diagnostics.some(
    (d) => d.code === "unsupported-reasoning",
  ) ||
    (layered &&
      projectState.resolution?.diagnostics.some(
        (d) => d.code === "unsupported-reasoning",
      )),
);
</script>

{#snippet splitLabels()}
  {#if projectName}<SplitColumns {projectName} {locked} />{/if}
{/snippet}

{#snippet link(text: string, page: string)}
  <button
    type="button"
    class="inline-flex items-center gap-0.5 text-primary hover:underline"
    onclick={() => void openSettingsPane(page)}
    >{text}<ArrowRight class="size-3" aria-hidden="true" /></button
  >
{/snippet}

{#snippet profileSelect(layer: Layer, value: string, disabled: boolean)}
  <div class="w-full">
    <SelectField
      disabled={disabled || prefs[layer].saving || !creationOf(layer)}
      items={profileOptions}
      {value}
      ariaLabel={layer === "user"
        ? "Start profile"
        : `Start profile in this project`}
      onValueChange={(next) => setStartProfile(layer, next)}
    />
  </div>
{/snippet}

{#snippet modelPicker(layer: Layer, v: Display, disabled: boolean)}
  <ModelPicker
    disabled={disabled || agent.editor(layer).saving}
    label={layer === "user" ? "Default model" : `Default model in this project`}
    class="w-full"
    models={usableModels}
    value={v.defaults.model}
    thinkingLevel={v.defaults.thinkingLevel}
    onChange={(next) => setModel(layer, next)}
  />
{/snippet}

{#snippet permissionSelect(layer: Layer, v: Display, disabled: boolean)}
  <div
    class="w-full"
    data-tour-id={layer === "user"
      ? "setup-agent-default-permission"
      : undefined}
  >
    <SelectField
      disabled={disabled || agent.editor(layer).saving}
      items={ruleSetOptions}
      value={v.defaults.permissionRuleSetId}
      placeholder={ruleSetText(v.defaults.permissionRuleSetId)}
      ariaLabel={layer === "user"
        ? "Default permission rule set"
        : `Default permission rule set in this project`}
      onValueChange={(next) => setPermission(layer, next)}
    />
  </div>
{/snippet}

{#snippet toggleRow(key: GroupKey, label: string, description?: string)}
  <LayerRow
    {label}
    {description}
    projectName={columns ? projectName : undefined}
    overriddenIn={overridden(key)}
    {...resets(key, (v) => (valueAt(v, key) ? "On" : "Off"))}
  >
    {#snippet user()}<Switch
        disabled={userLocked || userState.saving}
        checked={!!valueAt(userValues!, key)}
        aria-label={label}
        onCheckedChange={(on) => setField("user", key, on)}
      />{/snippet}
    {#snippet project()}<Switch
        disabled={locked || projectState.saving}
        checked={!!valueAt(projectValues ?? userValues!, key)}
        aria-label={`${label} in this project`}
        onCheckedChange={(on) => setField("project", key, on)}
      />{/snippet}
  </LayerRow>
{/snippet}

{#snippet selectRow(
  key: GroupKey,
  label: string,
  items: SelectItem[],
  description?: string,
)}
  <LayerRow
    {label}
    {description}
    projectName={columns ? projectName : undefined}
    overriddenIn={overridden(key)}
    {...resets(
      key,
      (v) =>
        items.find((item) => item.value === valueAt(v, key))?.label ??
        String(valueAt(v, key)),
    )}
  >
    {#snippet user()}{@render select("user", key, label, items)}{/snippet}
    {#snippet project()}{@render select("project", key, label, items)}{/snippet}
  </LayerRow>
{/snippet}

{#snippet select(
  layer: Layer,
  key: GroupKey,
  label: string,
  items: SelectItem[],
)}
  <div class="w-full">
    <SelectField
      disabled={(layer === "project" ? locked : userLocked) ||
        agent.editor(layer).saving}
      {items}
      value={String(
        valueAt(
          layer === "user" ? userValues! : (projectValues ?? userValues!),
          key,
        ),
      )}
      ariaLabel={layer === "user" ? label : `${label} in this project`}
      onValueChange={(value) => setField(layer, key, value)}
    />
  </div>
{/snippet}

{#snippet percentInput(layer: Layer, v: Display, disabled: boolean)}
  {#if v.compaction.profile === "custom"}
    <span class="flex items-center gap-2">
      <Input
        class={columns ? "w-20" : undefined}
        disabled={disabled || agent.editor(layer).saving}
        type="number"
        min={60}
        max={90}
        step={1}
        value={String(v.compaction.customTriggerPercent)}
        aria-label={layer === "user"
          ? "Compact at percent"
          : `Compact at percent in this project`}
        oninput={(event) => setPercent(layer, event.currentTarget.value)}
      />
      <span class="flex-none text-ui text-muted-foreground">%</span>
    </span>
  {:else}
    <span class="text-caption text-muted-foreground">Only with Custom</span>
  {/if}
{/snippet}

{#snippet tokenLimitField(layer: Layer, v: Display, disabled: boolean)}
  <span class="flex items-center gap-2">
    <Input
      class={columns ? "w-24" : undefined}
      disabled={disabled || agent.editor(layer).saving}
      type="number"
      min={TOKEN_LIMIT_INPUT_MIN}
      max={TOKEN_LIMIT_INPUT_MAX}
      step={1}
      placeholder="No limit"
      value={tokenLimitInput(v.compaction.triggerTokenLimit)}
      aria-label={layer === "user"
        ? "Compact at thousand tokens"
        : `Compact at thousand tokens in this project`}
      onchange={(event) => setTokenLimit(layer, event.currentTarget.value)}
    />
    <span class="flex-none text-ui text-muted-foreground">k tokens</span>
  </span>
{/snippet}

<ProjectCapabilityTrustNotice
  document={userState.document?.status === "available"
    ? userState.document
    : undefined}
  onReload={() => userState.reload()}
/>
{#if layered}
  <ProjectCapabilityTrustNotice
    document={projectState.document}
    scope={projectState.scope}
    onReload={() => projectState.reload()}
    showTrusted={columns}
  />
{/if}
{#if error}
  <Callout layout="block" tone="destructive" text={error}
    >{#snippet actions()}{#each repairs as [layer] (layer)}<Button
          size="sm"
          variant="outline"
          onclick={() => prefs[layer].reload()}
          >Reload defaults{layered
            ? ` (${layer === "user" ? "User" : "Project"})`
            : ""}</Button
        ><Button
          size="sm"
          variant="outline"
          onclick={() => (repairOpen[layer] = true)}
          >Preview defaults repair</Button
        >{/each}{/snippet}</Callout
  >
{/if}

{#each repairs as [layer, preferenceScope] (layer)}
  {#key JSON.stringify(preferenceScope)}<ConfigurationRepairDialog
      bind:open={repairOpen[layer]}
      target={{ document: "conversation-defaults", scope: preferenceScope }}
      replacement={{ schemaVersion: 1, revision: 0, overrides: {} }}
      onRepaired={() => prefs[layer].load(preferenceScope)}
    />{/key}
{/each}

{#if reasoningConflict}
  <Callout
    layout="block"
    tone="destructive"
    text="Reasoning conflict: the selected model does not support this explicit reasoning level. Choose a compatible model and reasoning level together."
  />
{/if}
{#if !ready}
  <Skeleton class="h-10 w-full" />
  <Skeleton class="h-10 w-full" />
{:else if userValues}
  {@const pv = projectValues ?? userValues}
  <SettingsSection
    id="new-conversations"
    title="New conversations"
    divided
    splitLabels={columns ? splitLabels : undefined}
  >
    <LayerRow
      label="Start new conversations with"
      description="The profile applied when a conversation starts. Plan approval switches to the profile set in Tools → Plan review."
      projectName={columns ? projectName : undefined}
      overriddenIn={overridden("startProfile")}
      {...resets("startProfile", (v) =>
        profileLabelFor(v.startProfile ?? DEFAULT_AGENT_PROFILE),
      )}
    >
      {#snippet user()}{@render profileSelect(
          "user",
          userValues.startProfile ?? DEFAULT_AGENT_PROFILE,
          false,
        )}{/snippet}
      {#snippet project()}{@render profileSelect(
          "project",
          pv.startProfile ?? DEFAULT_AGENT_PROFILE,
          locked,
        )}{/snippet}
    </LayerRow>
  </SettingsSection>

  <SettingsSection
    id="model"
    title="Model and permissions"
    divided
    splitLabels={columns ? splitLabels : undefined}
  >
    <LayerRow
      label="Model"
      description="The model decides which reasoning levels exist."
      projectName={columns ? projectName : undefined}
      overriddenIn={overridden("model")}
      {...resets("model", (v) => modelText(v.defaults))}
    >
      {#snippet hint()}{@render link("Scoped models", "models")}{/snippet}
      {#snippet user()}{@render modelPicker(
          "user",
          userValues,
          userLocked,
        )}{/snippet}
      {#snippet project()}{@render modelPicker("project", pv, locked)}{/snippet}
    </LayerRow>
    <LayerRow
      label="Permissions"
      description="Baseline guardrails always apply underneath."
      projectName={columns ? projectName : undefined}
      overriddenIn={overridden("permission")}
      {...resets("permission", (v) =>
        ruleSetText(v.defaults.permissionRuleSetId),
      )}
    >
      {#snippet hint()}{@render link(
          "Manage rules",
          "permission-rules",
        )}{/snippet}
      {#snippet user()}{@render permissionSelect(
          "user",
          userValues,
          userLocked,
        )}{/snippet}
      {#snippet project()}{@render permissionSelect(
          "project",
          pv,
          locked,
        )}{/snippet}
    </LayerRow>
  </SettingsSection>

  <SettingsSection
    id="compaction"
    title="Compaction"
    description="Keeps long conversations within the context limit: summarizes between agent iterations and can clear old tool output."
    divided
    splitLabels={columns ? splitLabels : undefined}
  >
    <SettingsRowGroup>
      {@render toggleRow(
        "auto",
        "Auto-compact",
        "Summarizes older messages near the context limit and keeps about 10,000 tokens of recent ones.",
      )}
      {#if autoAnywhere}
        {@render selectRow(
          "strategy",
          "Compaction strategy",
          compactionProfileItems,
        )}
        {#if customAnywhere}
          <LayerRow
            label="Compact at"
            description="60–90% of the context used."
            projectName={columns ? projectName : undefined}
            overriddenIn={overridden("percent")}
            {...resets(
              "percent",
              (v) => `${v.compaction.customTriggerPercent}%`,
            )}
          >
            {#snippet user()}{@render percentInput(
                "user",
                userValues,
                userLocked,
              )}{/snippet}
            {#snippet project()}{@render percentInput(
                "project",
                pv,
                locked,
              )}{/snippet}
          </LayerRow>
        {/if}
        <LayerRow
          label="Or at token count"
          description="Compacts at this many tokens even below the percent, whichever comes first. Leave empty for no limit."
          projectName={columns ? projectName : undefined}
          overriddenIn={overridden("tokenLimit")}
          {...resets("tokenLimit", (v) =>
            tokenLimitText(v.compaction.triggerTokenLimit),
          )}
        >
          {#snippet user()}{@render tokenLimitField(
              "user",
              userValues,
              userLocked,
            )}{/snippet}
          {#snippet project()}{@render tokenLimitField(
              "project",
              pv,
              locked,
            )}{/snippet}
        </LayerRow>
      {/if}
    </SettingsRowGroup>
    <SettingsRowGroup>
      {@render toggleRow(
        "clear",
        "Clear old tool output",
        "Replaces older large output with a note pointing to its saved file.",
      )}
      {#if clearAnywhere}
        {@render selectRow(
          "clearMode",
          "Clearing strategy",
          toolOutputClearingModeOptions,
        )}
      {/if}
    </SettingsRowGroup>
  </SettingsSection>

  <SettingsSection
    id="prompt-cache"
    title="Prompt cache"
    info="During long pauses Nerve resends the conversation's last request, capped at one output token, so the provider keeps it cached. Each refresh costs a cache read, usually much less than writing the cache again, and is included in the conversation's cost. “While working and idle” also refreshes after a reply and while waiting for your approval or answer, for up to 30 minutes, only when the expected savings justify it."
    divided
    splitLabels={columns ? splitLabels : undefined}
  >
    <SettingsRowGroup>
      {@render toggleRow(
        "warm",
        "Keep the cache warm",
        "Refreshes just before the provider's cache would expire.",
      )}
      {#if warmAnywhere}
        {@render selectRow(
          "warmMode",
          "When to refresh",
          cacheWarmingModeOptions,
        )}
      {/if}
    </SettingsRowGroup>
  </SettingsSection>
{/if}
