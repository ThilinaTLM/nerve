import {
  resolveAgentConfiguration,
  type AgentScope,
  type GetAgentConfigurationResult,
  type ResolutionResult,
  type ResolutionOptions,
  type LeadSettingsOverrides,
} from "@nervekit/contracts/agent-configuration";
import {
  observeConversationChannel,
  requestConversation,
} from "$lib/application/startup/conversation-connection";

import { settingsOverrideView } from "./override-view";
import {
  HELD_USER_FILE_UNSAVED,
  HELD_USER_FILE_UNSHOWN,
  readHeldUserSettings,
  type HeldUserSettings,
} from "./held-user-settings";
import { protocolReviewApi } from "$lib/application/configuration-review/configuration-review-queue.svelte";
import { requestWorkbench } from "$lib/application/startup/workbench-connection";

/** One loaded editor, with the exact source version displayed to its user. */
export class ScopedAgentState {
  document = $state<GetAgentConfigurationResult>();
  role = $state<"lead" | "child">("lead");
  resolution = $state<ResolutionResult>();
  get inherited(): { settings: LeadSettingsOverrides } | undefined {
    return this.document?.status === "available"
      ? { settings: this.document.inherited }
      : undefined;
  }
  error = $state<string>();
  saving = $state(false);
  /** User scope: the file on disk is not in effect, so it is neither shown nor saved. */
  held = $state<HeldUserSettings>();
  scope: AgentScope | undefined;
  private generation = 0;
  constructor(
    private readonly clampThinking?: ResolutionOptions["clampThinking"],
    /** A project whose inherited settings show the user's while the user file is held. */
    private readonly userProjectId?: () => string | undefined,
  ) {}

  get overrides(): LeadSettingsOverrides {
    return settingsOverrideView(
      this.held
        ? (this.held.settings ?? {})
        : this.document?.status === "available"
          ? this.document.overrides
          : {},
      this.document?.status === "available"
        ? this.document.inherited
        : undefined,
    );
  }
  async load(scope: AgentScope): Promise<void> {
    const generation = ++this.generation;
    if (JSON.stringify(this.scope) !== JSON.stringify(scope)) {
      this.document = undefined;
      this.resolution = undefined;
      this.held = undefined;
    }
    this.scope = scope;
    try {
      const document = await requestConversation("agentConfiguration.get", {
        scope,
      });
      if (generation !== this.generation) return;
      const held =
        scope.scope === "user" && document.status === "available"
          ? await this.readHeld(document.source.digest, this.userProjectId?.())
          : undefined;
      if (generation !== this.generation) return;
      this.held = held;
      this.document = document;
      if (document.status !== "available")
        throw new Error(
          "Scoped configuration unavailable. Repair the document, then reload.",
        );
      if (scope.scope === "conversation") {
        const effective = await requestConversation(
          "agentConfiguration.getEffective",
          { conversationId: scope.conversationId },
        );
        if (generation !== this.generation) return;
        if (effective.status !== "available")
          throw new Error("Effective configuration unavailable.");
        this.role = effective.role;
        this.resolution = effective.resolution;
      } else {
        this.role = "lead";
        const user =
          scope.scope === "project"
            ? await requestConversation("agentConfiguration.get", {
                scope: { scope: "user" },
              })
            : undefined;
        if (generation !== this.generation) return;
        if (user && user.status !== "available")
          throw new Error(
            "User configuration unavailable. Project values cannot be resolved.",
          );
        // A held user file: the project inherits the version in effect.
        const userHeld =
          user?.status === "available" &&
          !!(await this.readHeld(user.source.digest, undefined));
        if (generation !== this.generation) return;
        if (held && !held.settings) throw new Error(HELD_USER_FILE_UNSHOWN);
        const layers =
          scope.scope === "user"
            ? { user: held ? held.settings : document.overrides }
            : {
                user: userHeld
                  ? document.inherited
                  : user?.status === "available"
                    ? user.overrides
                    : undefined,
                project: document.overrides,
              };
        this.resolution = resolveAgentConfiguration({
          role: "lead",
          // The server baseline includes authored profile launch defaults. Scoped
          // values still layer above it; catalog enablement is not availability.
          subagentDefaults: Object.fromEntries(
            Object.entries(document.inherited.subagents ?? {}).map(
              ([name, launch]) => [name, launch.enabled ?? true],
            ),
          ),
          ...layers,
          clampThinking: this.clampThinking,
        });
      }
      this.error = undefined;
    } catch (error) {
      if (generation === this.generation) {
        this.resolution = undefined;
        this.error = error instanceof Error ? error.message : String(error);
      }
    }
  }
  private readHeld(digest: string, projectId: string | undefined) {
    return readHeldUserSettings(digest, projectId, {
      reviewState: async () =>
        (
          await protocolReviewApi.review({
            kind: "agent-preferences",
            scope: "user",
            id: "agent.json",
          })
        ).state,
      projectDocument: (id) =>
        requestConversation("agentConfiguration.get", {
          scope: { scope: "project", projectId: id },
        }),
    });
  }
  /** Explicit health reload republishes disk state before fetching the displayed version. */
  async reload(): Promise<void> {
    const scope = this.scope;
    if (!scope) return;
    try {
      await requestWorkbench("agentConfiguration.reload", {
        target: { document: "agent", scope },
      });
      if (this.scope === scope) await this.load(scope);
    } catch (error) {
      if (this.scope === scope)
        this.error = error instanceof Error ? error.message : String(error);
    }
  }
  async save(
    changes: LeadSettingsOverrides,
    resets: string[] = [],
  ): Promise<void> {
    const scope = this.scope;
    const document = this.document;
    if (!scope || document?.status !== "available" || this.saving) return;
    if (this.held) {
      this.error = HELD_USER_FILE_UNSAVED;
      return;
    }
    this.saving = true;
    try {
      const result = await requestConversation("agentConfiguration.save", {
        scope,
        expectedRevision: document.source.revision,
        expectedDigest: document.source.digest,
        changes,
        resets,
      });
      if (this.scope !== scope) return;
      await this.load(scope);
      if (result.status !== "saved")
        this.error = `Configuration ${result.status}. Reload and review your changes before trying again.`;
    } catch (error) {
      if (this.scope === scope)
        this.error = error instanceof Error ? error.message : String(error);
    } finally {
      this.saving = false;
    }
  }
  observe(): () => void {
    return observeConversationChannel({
      recover: () => (this.scope ? this.load(this.scope) : Promise.resolve()),
      disconnected() {},
      event() {},
      notice: (notice) => {
        if (notice.type === "agentConfiguration.changed" && this.scope)
          void this.load(this.scope);
      },
    });
  }
}
