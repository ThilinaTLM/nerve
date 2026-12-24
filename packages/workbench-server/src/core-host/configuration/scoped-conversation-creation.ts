import { stat } from "node:fs/promises";
import {
  childLaunchOverridesSchema,
  freezeChildPreferences,
  resolveAgentConfiguration,
  normalizeSettingsOverrides,
  resolveInheritedConversationSettings,
  type AppliedProfile,
  type LeadSettingsOverrides,
  leadSettingsOverridesSchema,
} from "@nervekit/contracts/agent-configuration";
import type {
  AgentConfigurationPort,
  SubagentHost,
} from "@nervekit/conversation-core";
import type { AgentConfigurationService } from "../../infrastructure/configuration/agent-configuration/agent-configuration-service.js";
import type { ExtensionSettingsService } from "../../infrastructure/configuration/extensions/extension-settings-service.js";
import { requireReady } from "./scoped-agent-configuration.js";

const conversationScope = (conversationId: string) => ({
  scope: "conversation" as const,
  conversationId,
});

async function exists(path: string): Promise<boolean> {
  try {
    await stat(path);
    return true;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return false;
    throw error;
  }
}

/** Preflight advertises names; new-child creation revalidates them at the actual launch boundary. */
export function scopedConversationCreation(
  service: AgentConfigurationService,
  validateChildPermission: (id: string) => Promise<void>,
  extensions?: Pick<
    ExtensionSettingsService,
    "resolve" | "freezeEntries" | "freezeForChild"
  >,
) {
  const launches = new WeakMap<
    Awaited<ReturnType<SubagentHost["resolveProfile"]>>["application"],
    { parentId: string; profile: string }
  >();
  async function resolve(
    projectId: string,
    name: string,
    parentId?: string,
    choices?: LeadSettingsOverrides,
    targetDigest?: string,
  ) {
    while (true) {
      const defaults = await service.captureDefaults(projectId);
      const profile = await service.profiles.get(
        name,
        projectId,
        parentId ? "child" : "lead",
      );
      if (profile.status !== "available")
        throw new Error(`Profile unavailable: ${name}`);
      if (targetDigest && profile.digest !== targetDigest)
        throw new Error("Selected creation profile changed; refresh selection");
      const applied: AppliedProfile = {
        name,
        source: profile.source,
        sourceDigest: profile.digest,
        instructions: profile.definition.instructions,
        recommendations: profile.definition.recommendations ?? {},
        requirements: profile.definition.requirements ?? {},
        ...(profile.definition.extensions
          ? { extensions: profile.definition.extensions }
          : {}),
      };
      let launch;
      let currentParent: (() => boolean) | undefined;
      if (parentId) {
        const parent = await service.captureEffective(parentId);
        if (parent.view.status !== "available" || parent.view.role !== "lead")
          throw new Error("Children cannot delegate");
        const selected = parent.view.resolution.settings.subagents?.[name];
        if (
          !selected ||
          selected.enabled === false ||
          parent.view.resolution.settings.tools?.subagents?.enabled !== true
        )
          throw new Error(`Sub-agent profile disabled: ${name}`);
        const choices = { ...selected };
        delete choices.enabled;
        launch = childLaunchOverridesSchema.parse(choices);
        currentParent = parent.isCurrent;
      }
      const resolution = resolveAgentConfiguration({
        ...defaults.options,
        role: parentId ? "child" : "lead",
        appliedProfile: applied,
        ...(!parentId && choices
          ? {
              conversation: normalizeSettingsOverrides(
                choices,
                resolveInheritedConversationSettings({
                  ...defaults.options,
                  role: "lead",
                  appliedProfile: applied,
                }),
              ),
            }
          : {}),
        ...(launch ? { launch } : {}),
      });
      requireReady(resolution);
      if (parentId)
        await validateChildPermission(resolution.settings.permissionRuleSetId!);
      const frozenDefaults = parentId
        ? freezeChildPreferences({
            ...defaults.options,
            appliedProfile: applied,
            launch,
          })
        : undefined;
      if (!defaults.isCurrent() || (currentParent && !currentParent()))
        continue;
      return {
        applied,
        resolution,
        frozenDefaults,
        isCurrent: () =>
          defaults.isCurrent() && (!currentParent || currentParent()),
      };
    }
  }
  const childHost: SubagentHost = {
    async usableProfiles(parentId) {
      const capture = await service.captureEffective(parentId);
      if (capture.view.status !== "available" || capture.view.role !== "lead")
        throw new Error("Children cannot delegate");
      const owner = service.paths.locations.conversationOwner(parentId);
      const usable: string[] = [];
      for (const name of Object.keys(
        capture.view.resolution.settings.subagents ?? {},
      )) {
        try {
          await resolve(owner.projectId, name, parentId);
          usable.push(name);
        } catch {
          /* Isolated unavailable candidates do not hide usable profiles. */
        }
      }
      return usable;
    },
    async resolveProfile({ parentId, profile }) {
      const capture = await service.captureEffective(parentId);
      if (capture.view.status !== "available" || capture.view.role !== "lead")
        throw new Error("Children cannot delegate");
      const scope = service.paths.locations.conversationOwner(parentId);
      const lookup = await service.profiles.get(
        profile,
        scope.projectId,
        "child",
      );
      const waiting =
        lookup.status === "unavailable" &&
        lookup.diagnostics.find(
          (item) => item.code === "needs-review" || item.code === "declined",
        );
      if (waiting)
        throw new Error(
          waiting.code === "declined"
            ? `Profile "${profile}" is unavailable: the user declined it. Do not retry; choose another profile or tell the user.`
            : `Profile "${profile}" is unavailable: it waits for the user's review in Settings → Sub-agents and cannot be used until they approve it. Do not retry; choose another profile or tell the user.`,
        );
      const resolved = await resolve(scope.projectId, profile, parentId);
      const settings = resolved.resolution.settings;
      const application: Awaited<
        ReturnType<SubagentHost["resolveProfile"]>
      >["application"] = {
        config: {
          agentProfile: profile,
          model: settings.model!,
          reasoningLevel: settings.reasoningLevel!,
          permissionRuleSetId: settings.permissionRuleSetId!,
        },
      };
      launches.set(application, { parentId, profile });
      return { name: profile, application };
    },
  };
  const resolveCreationInput = async (
    input:
      | Parameters<AgentConfigurationPort["initializeConversation"]>[0]
      | Omit<
          Parameters<AgentConfigurationPort["initializeConversation"]>[0],
          "id"
        >,
  ) => {
    const child = Boolean(input.parentConversationId);
    const selection = input.application && launches.get(input.application);
    if (
      child &&
      (!selection || selection.parentId !== input.parentConversationId)
    )
      throw new Error("Child creation requires a trusted launch selection");
    const creation = child
      ? undefined
      : await service.getCreationPreferences(input.projectId);
    if (creation?.status === "unavailable")
      throw new Error("Creation preferences unavailable");
    const name = child
      ? selection!.profile
      : (input.agentProfile?.name ?? creation!.overrides.defaultAgentProfile);
    const resolved = await resolve(
      input.projectId,
      name,
      input.parentConversationId ?? undefined,
      child
        ? undefined
        : leadSettingsOverridesSchema.parse(input.overrides ?? {}),
      child ? undefined : input.agentProfile?.digest,
    );
    return { child, resolved };
  };
  const initializeConversation: AgentConfigurationPort["initializeConversation"] =
    async (input) => {
      // The core repeats this for a creation it cannot prove finished.
      if (await exists(service.paths.agent(conversationScope(input.id))))
        return;
      const { child, resolved } = await resolveCreationInput(input);
      // A sub-agent's extension settings are frozen like its tool settings:
      // user → project → child profile at creation, never the parent's layer.
      if (child && extensions)
        await extensions.freezeForChild(
          input.id,
          extensions.freezeEntries(
            await extensions.resolve({
              projectId: input.projectId,
              role: "lead",
              appliedProfile: resolved.applied,
            }),
          ),
        );
      const context = {
        ...(input.config?.instructions != null
          ? { instructions: input.config.instructions }
          : {}),
        ...(input.config?.systemPrompt != null
          ? { systemPrompt: input.config.systemPrompt }
          : {}),
      };
      await service.createConversation(
        input.id,
        {
          schemaVersion: 1,
          revision: 1,
          overrides: child
            ? {}
            : leadSettingsOverridesSchema.parse(input.overrides ?? {}),
          appliedProfile: resolved.applied,
          ...(Object.keys(context).length ? { context } : {}),
          ...(child ? { frozenDefaults: resolved.frozenDefaults } : {}),
        },
        resolved.isCurrent,
      );
    };
  return {
    childHost,
    initializeConversation,
    async prepareCreation(
      input:
        | Parameters<AgentConfigurationPort["initializeConversation"]>[0]
        | Omit<
            Parameters<AgentConfigurationPort["initializeConversation"]>[0],
            "id"
          >,
    ) {
      const { resolved } = await resolveCreationInput(input);
      return {
        model: resolved.resolution.settings.model!,
        reasoningLevel: resolved.resolution.settings.reasoningLevel!,
        permissionRuleSetId: resolved.resolution.settings.permissionRuleSetId!,
        agentProfile: resolved.applied.name,
        systemPrompt: input.config?.systemPrompt ?? null,
        instructions: input.config?.instructions ?? null,
        workingDirectory:
          input.config?.workingDirectory ??
          service.paths.locations.projectDirectory(input.projectId)!,
      };
    },
    async defaults(projectId: string) {
      const creation = await service.getCreationPreferences(projectId);
      if (creation.status !== "available")
        throw new Error("Creation preferences unavailable");
      const resolved = await resolve(
        projectId,
        creation.overrides.defaultAgentProfile,
      );
      return {
        settings: resolved.resolution.settings,
        profile: resolved.applied.name,
      };
    },
  };
}
