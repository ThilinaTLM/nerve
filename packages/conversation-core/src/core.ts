import type { ConversationTitleCapability } from "./conversations/ai-title.js";
import { ReferenceExtraction } from "./conversations/references/reference-extraction.js";
import { publishSummary } from "./runtime/publish-summary.js";
import type { AgentConfigurationPort } from "./configuration.js";
import { createId } from "@nervekit/contracts";
import {
  cacheWarmPayloadSchema,
  storedToolResultSchema,
} from "@nervekit/contracts/core";
import type { CacheWarmingMode } from "@nervekit/contracts/settings";
import { streamSimpleWithModel } from "@nervekit/harness/models";
import type { TransferredConversationEvent } from "@nervekit/contracts/core";
import { submitInputRequestSchema } from "@nervekit/contracts/core";
import type {
  PreviewSystemPromptParams,
  QueuedInput,
  ConversationSnapshot,
  ConversationConfig,
  ListConversationsRequest,
  ResolveInteractionRequest,
  SubmitInputRequest,
  UpdateConversationRequest,
} from "@nervekit/contracts/core";
import { loadProjectionOptions } from "./context/asset-projection.js";
import { toolOutputClearingPolicy } from "./context/tool-output-clearing.js";
import { estimatePathUsage } from "./context/context-usage.js";
import { AssetStore, MissingAssetError } from "./assets/asset-store.js";
import { AsyncBashService } from "./async-bash/async-bash.service.js";
import { BackgroundTaskService } from "./background-tasks/background-task.service.js";
import {
  ConversationService,
  type CreateConversationInput,
  type DefaultConversationConfig,
} from "./conversations/conversation.service.js";
import { ConversationForker } from "./conversations/conversation-fork.js";
import { ProjectService } from "./conversations/project.service.js";
import { TrustedResourceService } from "./conversations/trusted-resource.service.js";
import { InputQueueService } from "./inputs/input-queue.service.js";
import type {
  ClockPort,
  ModelPort,
  PermissionPort,
  ProcessPort,
  ToolHostPort,
} from "./ports.js";
import type { CoreStorage } from "./storage/core-storage.js";
import { ToolCallService } from "./tool-calls/tool-call.service.js";
import {
  createCoreToolHandlers,
  type CoreToolHandlerOptions,
} from "./tool-calls/core-tool-handlers.js";
import type { CoreToolHandler } from "./tool-calls/core-tool.js";
import type { CoreChange } from "./runtime/core-change.js";
import {
  ConversationRunner,
  type ExecutionFinished,
} from "./runtime/conversation-runner.js";
import { ModelTurn } from "./runtime/model-turn.js";
import { CacheWarmer, type CacheWarmerTimers } from "./runtime/cache-warmer.js";
import { recoverCore } from "./runtime/recovery.js";
import { CompactionOperations } from "./runtime/compaction-operations.js";
import { ConversationScheduler } from "./runtime/scheduler.js";
import { openExecutionId, StatusService } from "./runtime/status.js";

export interface ConversationCoreOptions {
  /** Read project git remote URLs locally, without contacting the remote. */
  gitRemotes?(projectId: string): Promise<string[]>;
  titles?: ConversationTitleCapability;
  configuration: AgentConfigurationPort;
  storage: CoreStorage;
  dataDir: string;
  models: ModelPort;
  permissions: PermissionPort;
  toolHost: ToolHostPort;
  processes: ProcessPort;
  clock?: ClockPort;
  defaultConfig(
    projectId: string,
  ): DefaultConversationConfig | Promise<DefaultConversationConfig>;
  /**
   * Awaited after durable project removal. Rejection does not roll back deletion;
   * handle recoverable cleanup failures inside the callback.
   */
  onProjectDeleted?(projectId: string): void | Promise<void>;
  coreTools?: Iterable<CoreToolHandler>;
  readPlan?: CoreToolHandlerOptions["readPlan"];
  planApprovalProfile?: CoreToolHandlerOptions["planApprovalProfile"];
  /** Prompt cache refreshes during pauses; each conversation's mode comes from its configuration. */
  cacheWarming?: {
    debug?(message: string, details: Record<string, unknown>): void;
    timers?: CacheWarmerTimers;
    stream?: ConstructorParameters<typeof CacheWarmer>[0]["stream"];
  };
}
export interface ContextUsage {
  tokens: number;
  /** Model context window; 0 when the model cannot be resolved. */
  window: number;
  /** Rounded usage percentage, or null when the window is unknown. */
  percent: number | null;
}
export class ConversationCore {
  readonly projects: ProjectService;
  readonly trust: TrustedResourceService;
  readonly conversations: ConversationService;
  readonly inputs: InputQueueService;
  readonly toolCalls: ToolCallService;
  readonly tasks: BackgroundTaskService;
  readonly asyncBash: AsyncBashService;
  readonly assets: AssetStore;
  readonly dataDir: string;
  private readonly emit: (change: CoreChange) => void;
  private readonly listeners = new Set<(change: CoreChange) => void>();
  private readonly finishedListeners = new Set<
    (result: ExecutionFinished) => void
  >();
  private readonly coreTools = new Map<string, CoreToolHandler>();
  private readonly compactions: CompactionOperations;
  private readonly scheduler: ConversationScheduler;
  private readonly runner: ConversationRunner;
  private readonly modelTurn: ModelTurn;
  private readonly cacheWarmer: CacheWarmer;
  private readonly status: StatusService;
  private readonly forker: ConversationForker;
  private readonly creations = new Map<string, Promise<ConversationSnapshot>>();
  private readonly referenceTasks = new Set<Promise<void>>();
  private starting?: Promise<void>;
  private closing?: Promise<void>;
  constructor(private readonly options: ConversationCoreOptions) {
    this.dataDir = options.dataDir;
    const now = () => options.clock?.now() ?? new Date().toISOString();
    const publish = (change: CoreChange) => {
      for (const listener of this.listeners) {
        // A host observer must not roll back core work or break a model stream.
        try {
          listener(change);
        } catch {
          /* Observers own their error reporting. */
        }
      }
    };
    this.status = new StatusService(
      options.storage,
      publish,
      now,
      (result) => {
        // Runs inside the terminal-state transaction: a throwing listener (for example a
        // parent notice that cannot be enqueued) aborts it rather than being swallowed.
        for (const listener of this.finishedListeners) listener(result);
      },
      (id) => this.scheduler?.isProcessing(id) ?? false,
    );
    const references = new ReferenceExtraction({
      storage: options.storage,
      emit: publish,
      gitRemotes: options.gitRemotes,
    });
    const emit = (change: CoreChange) => {
      // The cached prefix no longer matches what the next request will send.
      if (
        change.kind === "conversation_deleted" ||
        change.kind === "head_changed" ||
        (change.kind === "event_appended" && change.event.type === "compaction")
      )
        this.cacheWarmer?.cancel(change.conversationId);
      if (change.kind === "event_appended") {
        const task = references
          .committed(change.event)
          .catch((error: unknown) =>
            options.storage.conversations.reportFailure(
              change.conversationId,
              "references.extract",
              error,
            ),
          );
        this.referenceTasks.add(task);
        void task.finally(() => this.referenceTasks.delete(task));
      }
      if (change.kind === "event_appended")
        this.status.refresh(change.conversationId);
      if (change.kind === "tool_call_changed") {
        // The oldest pending request can change without a status transition.
        this.status.refresh(change.conversationId, false);
        publishSummary(options.storage, publish, change.conversationId);
      }
      if (
        change.kind === "event_appended" &&
        change.event.type === "user_message"
      )
        this.conversations?.autoTitle(change.conversationId);
      if (
        change.kind === "tool_call_changed" &&
        !("removed" in change.toolCall) &&
        (change.toolCall.state === "awaiting_input" ||
          change.toolCall.state === "awaiting_approval")
      ) {
        const executionId = openExecutionId(
          options.storage,
          change.conversationId,
        );
        if (executionId)
          this.status.transition(change.conversationId, {
            subtype: "execution_state",
            transition: "waiting",
            executionId,
            waiting: { toolCallId: change.toolCall.id },
          });
      }
      publish(change);
      if (change.kind === "tool_call_changed" && "removed" in change.toolCall)
        queueMicrotask(() => this.scheduler?.wake(change.conversationId));
    };
    this.emit = emit;
    this.compactions = new CompactionOperations(emit, now);
    this.assets = new AssetStore(options.dataDir, options.storage);
    this.inputs = new InputQueueService({
      storage: options.storage,
      emit,
      requestWake: (id) => this.scheduler?.wake(id),
    });
    this.tasks = new BackgroundTaskService({
      storage: options.storage,
      inputs: this.inputs,
    });
    this.asyncBash = new AsyncBashService({
      storage: options.storage,
      assets: this.assets,
      processes: options.processes,
      tasks: this.tasks,
      emit,
    });
    this.toolCalls = new ToolCallService({
      inputs: this.inputs,
      storage: options.storage,
      assets: this.assets,
      permissions: options.permissions,
      host: options.toolHost,
      emit,
      onSettled: (id) => this.status.refresh(id),
      coreTools: this.coreTools,
      asyncBash: this.asyncBash,
      context: async (id) => {
        const conversation = options.storage.conversations.get(id);
        const config = options.storage.conversations.getContext(id);
        const project =
          conversation && options.storage.projects.get(conversation.projectId);
        if (!project || !config)
          throw new Error("Conversation context not found");
        if (!options.configuration.resolveConfig)
          throw new Error("Agent configuration resolver is unavailable");
        return {
          projectDir: project.directory,
          config: await options.configuration.resolveConfig(id, config),
        };
      },
    });
    this.cacheWarmer = this.createCacheWarmer(emit, now);
    this.modelTurn = new ModelTurn(
      options.models,
      options.configuration,
      () => [...this.coreTools.values()].map((handler) => handler.definition),
      emit,
      this.assets,
      this.cacheWarmer,
    );
    this.runner = new ConversationRunner({
      assets: this.assets,
      storage: options.storage,
      inputs: this.inputs,
      toolCalls: this.toolCalls,
      models: options.models,
      modelTurn: this.modelTurn,
      status: this.status,
      emit,
      now,
      configuration: options.configuration,
      compactions: this.compactions,
    });
    this.scheduler = new ConversationScheduler({
      storage: options.storage,
      inputs: this.inputs,
      toolCalls: this.toolCalls,
      asyncBash: this.asyncBash,
      runner: this.runner,
      compactions: this.compactions,
      status: this.status,
      emit,
    });
    this.conversations = new ConversationService({
      titles: options.titles,
      storage: options.storage,
      summary: (id) => options.configuration.summary?.(id) ?? {},
      historyContext: (id) => options.configuration.historyContext?.(id) ?? {},
      configureContext: (id, patch) =>
        options.configuration.configureContext(id, patch),
      assets: this.assets,
      inputs: this.inputs,
      emit,
      now,
      compactions: this.compactions,
      isExecuting: (id) => this.scheduler.isExecuting(id),
      discard: (ids, remove) => this.scheduler.discard(ids, remove),
      status: this.status,
    });
    this.forker = new ConversationForker({
      storage: options.storage,
      dataDir: options.dataDir,
      configuration: options.configuration,
      emit,
      now,
      assertQuiescent: (id) => this.conversations.assertQuiescent(id),
      snapshot: (id) => this.conversations.snapshot(id),
    });
    this.projects = new ProjectService(
      options.storage,
      (id) => this.delete(id),
      now,
      options.onProjectDeleted,
    );
    this.trust = new TrustedResourceService(options.storage, now);
    for (const handler of createCoreToolHandlers({
      assets: this.assets,
      profiles: options.configuration.profiles,
      readPlan: options.readPlan,
      planApprovalProfile: options.planApprovalProfile,
      onPlanRejected: (id) => this.scheduler.pause(id),
    }).values())
      this.registerCoreTool(handler);
    for (const handler of options.coreTools ?? [])
      this.registerCoreTool(handler);
  }
  private createCacheWarmer(
    emit: (change: CoreChange) => void,
    now: () => string,
  ): CacheWarmer {
    const { storage, configuration, models, cacheWarming } = this.options;
    return new CacheWarmer({
      mode: (id) =>
        configuration
          .captureCompaction(id)
          .then((capture) => capture.cacheWarming)
          .catch((): CacheWarmingMode => "off"),
      debug: cacheWarming?.debug,
      timers: cacheWarming?.timers,
      stream: cacheWarming?.stream ?? streamSimpleWithModel,
      phase: (id) => {
        const conversation = storage.conversations.get(id);
        if (!conversation || conversation.paused) return;
        // A person may not answer before the entry expires, so these waits count as idle.
        if (
          storage.toolCalls
            .list(id)
            .some(
              (call) =>
                call.state === "awaiting_approval" ||
                call.state === "awaiting_input",
            )
        )
          return "idle";
        // Async bash commands and sub-agents wake the conversation when they finish. A lead
        // whose turn ended after delegating is still working while any sub-agent works.
        const working = (conversationId: string) =>
          openExecutionId(storage, conversationId) !== null ||
          this.tasks.hasRunning(conversationId);
        if (
          working(id) ||
          storage.conversations.descendantConversationIds(id).some(working)
        )
          return "streaming";
        // A finished sub-agent is only resumed by its lead, which rarely happens.
        return conversation.parentConversationId ? undefined : "idle";
      },
      credentials: async (id, selection) => {
        const { model } = await configuration.captureCompaction(id);
        if (
          model.provider !== selection.provider ||
          model.modelId !== selection.modelId
        )
          return;
        const { apiKey, headers } = await models.resolve(selection);
        return { apiKey, headers };
      },
      persist: (id, message) => {
        const event = storage.events.append({
          id: createId("evt"),
          conversationId: id,
          type: "system_event",
          llmRepresentation: "none",
          turnId: null,
          inputId: null,
          payload: cacheWarmPayloadSchema.parse({
            subtype: "cache_warm",
            usage: message.usage,
            api: message.api,
            provider: message.provider,
            model: message.model,
          }),
          createdAt: now(),
        });
        emit({ kind: "event_appended", conversationId: id, event });
      },
    });
  }
  publishAgentSummary(id: string): void {
    publishSummary(this.options.storage, this.emit, id);
  }
  publishConfigurationEvent(
    event: import("@nervekit/contracts/core").ConversationEvent,
  ): void {
    this.emit({
      kind: "event_appended",
      conversationId: event.conversationId,
      event,
    });
  }
  registerCoreTool(handler: CoreToolHandler): void {
    this.coreTools.set(handler.definition.name, handler);
  }
  createConversation(
    input: CreateConversationInput,
  ): Promise<ConversationSnapshot> {
    input = { ...input, id: input.id ?? createId("conv") };
    const pending = this.creations.get(input.id!);
    if (pending) return pending.then(() => this.conversations.create(input));
    const creating = Promise.resolve().then(() =>
      this.createAndApplyProfile(input),
    );
    if (input.id) {
      const id = input.id;
      this.creations.set(id, creating);
      const finished = () => {
        if (this.creations.get(id) === creating) this.creations.delete(id);
      };
      void creating.then(finished, finished);
    }
    return creating;
  }
  private async createAndApplyProfile(
    input: CreateConversationInput,
  ): Promise<ConversationSnapshot> {
    const existing =
      input.id && this.options.storage.conversations.get(input.id);
    const prepared = existing
      ? undefined
      : await this.options.configuration.prepareCreation(input);
    const created = await this.conversations.create(input, prepared);
    // A crash can leave the row without configuration; a repeated create finishes it.
    if (existing && !this.isBlank(created.conversation.id)) return created;
    try {
      await this.options.configuration.initializeConversation({
        ...input,
        id: created.conversation.id,
      });
    } catch (error) {
      await this.delete(created.conversation.id);
      throw error;
    }
    return this.getSnapshot(created.conversation.id);
  }
  /** No history and no queued input: nothing shows that creation ever finished. */
  isBlank(id: string): boolean {
    return (
      this.options.storage.events.lastSequence(id) === 0 &&
      this.options.storage.inputs.list(id).length === 0
    );
  }
  /** Finishes a creation a crash may have interrupted; a no-op once configured. */
  async initializeBlankConversation(
    input: CreateConversationInput & { id: string },
  ): Promise<void> {
    if (this.isBlank(input.id))
      await this.options.configuration.initializeConversation(input);
  }
  listConversations(input: ListConversationsRequest) {
    return this.options.storage.conversations.list(input);
  }
  getSnapshot(id: string): ConversationSnapshot {
    return this.conversations.snapshot(id);
  }
  getUsage(id: string) {
    return this.options.storage.events.getUsage(id);
  }
  getHistory(
    id: string,
    page: { beforeEventId?: string; limit: number },
  ): TransferredConversationEvent[] {
    return this.options.storage.events.historyPage(id, page);
  }
  getEventsSince(id: string, sequence: number): TransferredConversationEvent[] {
    return this.options.storage.events.sincePage(id, sequence);
  }
  async getToolCallDetails(conversationId: string, toolCallId: string) {
    const event = this.options.storage.events.toolResponse(
      conversationId,
      toolCallId,
    );
    if (!event) throw new Error("Tool call response not found in conversation");
    const payload = this.options.storage.assets
      .list(conversationId)
      .find(
        (asset) =>
          asset.toolCallId === toolCallId &&
          asset.logicalPath.endsWith("/result.json"),
      );
    if (!payload) throw new MissingAssetError();
    const result = storedToolResultSchema.parse(
      JSON.parse((await this.assets.read(payload.id)).toString("utf8")),
    );
    for (const block of result.contentBlocks ?? []) {
      if (block.type !== "image") continue;
      const image = this.options.storage.assets.get(block.assetId);
      if (!image) throw new MissingAssetError();
      if (
        image.conversationId !== conversationId ||
        image.toolCallId !== toolCallId
      )
        throw new Error("Image asset does not belong to tool call");
      block.byteLength = image.byteLength;
    }
    return { agentProjection: event.payload.agentProjection, result };
  }
  /** Arguments of a model tool call: the open row, or its recorded response. */
  toolCallArguments(
    conversationId: string,
    toolCallId: string,
  ): Record<string, unknown> | null {
    const open = this.options.storage.toolCalls.get(toolCallId);
    if (open?.conversationId === conversationId) return open.arguments;
    return (
      this.options.storage.events.toolResponse(conversationId, toolCallId)
        ?.payload.arguments ?? null
    );
  }
  /** Snapshot of the next request's current system prompt; does not run a model. */
  async previewSystemPrompt(input: PreviewSystemPromptParams) {
    const saved = "conversationId" in input;
    const conversation = saved
      ? this.options.storage.conversations.get(input.conversationId)
      : { projectId: input.projectId, parentConversationId: null };
    if (!conversation) throw new Error("Conversation not found");
    const project = this.options.storage.projects.get(conversation.projectId);
    if (!project) throw new Error("Project not found");
    const config = saved
      ? this.options.storage.conversations.getContext(input.conversationId)
      : input.config;
    return this.options.configuration.capturePreview({
      conversation,
      projectDir: project.directory,
      config: {
        ...(!saved
          ? {
              systemPrompt: input.config?.systemPrompt ?? null,
              instructions: input.config?.instructions ?? null,
            }
          : {}),
        workingDirectory: config?.workingDirectory ?? project.directory,
      },
      coreTools: [...this.coreTools.values()].map(
        (handler) => handler.definition,
      ),
      ...(!saved
        ? { overrides: input.overrides, agentProfile: input.agentProfile }
        : {}),
    });
  }
  async contextUsage(id: string): Promise<ContextUsage> {
    const path = this.runner.path(id);
    const capture = await this.options.configuration
      .captureCompaction(id)
      .catch(() => undefined);
    const projection = await loadProjectionOptions(path, this.assets);
    const tokens = Math.round(
      estimatePathUsage(path, {
        ...projection,
        toolOutputClearing: toolOutputClearingPolicy(
          capture?.toolOutputClearing ?? "off",
        ),
      }).tokens,
    );
    const window = capture
      ? await this.options.models
          .resolve(capture.model)
          .then(({ model }) => model.contextWindow)
          .catch(() => 0)
      : 0;
    return {
      tokens,
      window,
      percent: window > 0 ? Math.round((tokens / window) * 100) : null,
    };
  }
  getTree(id: string) {
    return this.options.storage.events.treeNodes(id);
  }
  update(id: string, patch: UpdateConversationRequest["patch"]) {
    this.conversations.update(id, patch);
  }
  setAgentProfile(
    input: import("@nervekit/contracts/agent-configuration").SetConversationAgentProfileRequest,
  ) {
    if (this.creations.has(input.conversationId))
      throw new Error("Conversation configuration is still being initialized");
    return this.options.configuration.profiles.apply({
      ...input,
      kind: "profile",
    });
  }
  previewAgentProfile(id: string, profile: string) {
    return this.options.configuration.profiles.preview(id, profile);
  }
  configure(
    id: string,
    patch: Partial<
      Pick<
        ConversationConfig,
        "systemPrompt" | "instructions" | "workingDirectory"
      >
    >,
  ) {
    return this.conversations.configure(id, patch);
  }
  selectHead(id: string, eventId: string | null) {
    this.conversations.selectHead(id, eventId);
  }
  /** New idle top-level conversation holding the source's history up to `eventId`. */
  fork(id: string, eventId: string): Promise<ConversationSnapshot> {
    return this.forker.fork(id, eventId);
  }
  compact(id: string): void {
    if (!this.options.storage.conversations.get(id))
      throw new Error("Conversation not found");
    this.scheduler.requestCompaction(id);
  }
  cancelCompaction(id: string): void {
    this.scheduler.cancelCompaction(id);
  }
  delete(id: string) {
    return this.conversations.delete(id);
  }
  pause(id: string) {
    this.cacheWarmer.cancel(id);
    this.scheduler.pause(id);
  }
  resume(id: string) {
    this.scheduler.resume(id);
  }
  stop(id: string) {
    return this.scheduler.stop(id);
  }
  async reconcilePlanReviews(conversationId?: string): Promise<void> {
    for (const call of this.options.storage.toolCalls.listAll()) {
      if (
        (conversationId && call.conversationId !== conversationId) ||
        call.interaction?.kind !== "plan_review" ||
        call.interaction.resolution?.decision !== "approve" ||
        !call.interaction.resolutionRequestId
      )
        continue;
      await this.resolveInteraction({
        toolCallId: call.id,
        resolutionRequestId: call.interaction.resolutionRequestId,
        resolution: call.interaction.resolution,
      });
    }
  }
  retryConfigurationBlocked(conversationId?: string): Promise<void> {
    return this.toolCalls.retryConfigurationBlocked(conversationId);
  }
  retryResponse(id: string): void {
    this.modelTurn.retryResponse(id);
  }
  forcePush(id: string) {
    return this.scheduler.forcePush(id);
  }
  continue(id: string) {
    this.scheduler.continue(id);
  }
  submitInput(request: SubmitInputRequest): QueuedInput | "delivered" {
    const input = submitInputRequestSchema.parse(request);
    if (this.creations.has(input.conversationId))
      throw new Error("Conversation configuration is still being initialized");
    this.inputs.assertAcceptsSource(input.conversationId, input.source);
    return this.inputs.submit(input);
  }
  cancelInput(inputId: string) {
    this.inputs.cancel(inputId);
  }
  async resolveInteraction(
    input: ResolveInteractionRequest,
  ): Promise<
    import("@nervekit/contracts/agent-configuration").InteractionResolveResult
  > {
    const conversationId = this.options.storage.toolCalls.get(
      input.toolCallId,
    )?.conversationId;
    const result = await this.toolCalls.resolveInteraction(input);
    if (
      conversationId &&
      (result.status === "applied" || result.status === "resolved")
    )
      this.scheduler.wake(conversationId);
    return result;
  }
  cancelAsyncBash(bashId: string) {
    return this.asyncBash.cancel(bashId);
  }
  subscribe(listener: (change: CoreChange) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }
  onExecutionFinished(
    listener: (result: ExecutionFinished) => void,
  ): () => void {
    this.finishedListeners.add(listener);
    return () => {
      this.finishedListeners.delete(listener);
    };
  }
  start(): Promise<void> {
    if (this.closing) throw new Error("Conversation core is closed");
    return (this.starting ??= this.assets
      .removeUnownedConversationDirectories()
      .catch(() => undefined)
      .then(() =>
        recoverCore({
          storage: this.options.storage,
          inputs: this.inputs,
          asyncBash: this.asyncBash,
          toolCalls: this.toolCalls,
          status: this.status,
          scheduler: this.scheduler,
        }),
      ));
  }
  close(): Promise<void> {
    return (this.closing ??= this.shutdown().catch((error) => {
      this.closing = undefined;
      throw error;
    }));
  }
  private async shutdown(): Promise<void> {
    if (this.starting) await this.starting;
    this.cacheWarmer.close();
    await this.scheduler.close();
    await this.asyncBash.cancelForConversations(
      this.options.storage.conversations
        .listAll()
        .map((conversation) => conversation.id),
    );
    await Promise.all(this.referenceTasks);
    this.options.storage.close();
  }
}
export type { CoreChange } from "./runtime/core-change.js";
export type { ExecutionFinished } from "./runtime/conversation-runner.js";
