export type SetupGuideArea =
  | "open-project"
  | "provider"
  | "voice"
  | "scoped-models"
  | "agent-defaults";

export type SetupGuidePreparation = {
  kind: "settings";
  pageId: string;
  /** Detail item of a page with detail views. */
  itemId?: string;
  sectionId: string;
};

export type SetupGuideStep = {
  id: string;
  title: string;
  description: string;
  targetId: string;
  fallback: string;
  preparation?: SetupGuidePreparation;
  advanceByClickingTarget?: boolean;
};

export const setupGuideSteps: Record<
  SetupGuideArea,
  readonly SetupGuideStep[]
> = {
  "open-project": [
    {
      id: "open-project-switcher",
      title: "Open the project switcher",
      description:
        "Use the project control in the titlebar to open or switch projects.",
      targetId: "guide-project-open",
      fallback: "Choose the project icon in the titlebar.",
      advanceByClickingTarget: true,
    },
    {
      id: "open-project-browse",
      title: "Open a project folder",
      description:
        "Choose Open to find and open a project folder from your computer.",
      targetId: "guide-project-browse",
      fallback:
        "The project browser is already open when there are no recent projects.",
    },
  ],
  provider: [
    {
      id: "provider-subscription",
      title: "Connect a subscription",
      description:
        "Use Settings → Providers to sign in to a supported subscription.",
      targetId: "setup-auth-connect-subscription",
      fallback:
        "Open Settings → Providers → Subscriptions and choose Connect subscription.",
      preparation: {
        kind: "settings",
        pageId: "providers",
        sectionId: "subscriptions",
      },
    },
    {
      id: "provider-api-key",
      title: "Add an API key",
      description:
        "API keys are another direct way to connect a model provider. Compatible local or self-hosted endpoints can instead be added from Custom providers.",
      targetId: "setup-auth-add-api-key",
      fallback:
        "Open Connections → API keys and choose Add API key. Custom providers remain available separately for compatible local or self-hosted endpoints.",
      preparation: {
        kind: "settings",
        pageId: "providers",
        sectionId: "api-keys",
      },
    },
  ],
  voice: [
    {
      id: "voice-connect",
      title: "Connect a subscription",
      description:
        "Voice input uses an OpenAI Codex/ChatGPT subscription connection.",
      targetId: "setup-auth-connect-subscription",
      fallback:
        "Open Settings → Providers → Subscriptions and choose Connect subscription.",
      preparation: {
        kind: "settings",
        pageId: "providers",
        sectionId: "subscriptions",
      },
      advanceByClickingTarget: true,
    },
    {
      id: "voice-codex-choice",
      title: "Choose OpenAI Codex",
      description:
        "Select OpenAI Codex and complete the ChatGPT subscription sign-in. The composer microphone becomes available after connection.",
      targetId: "setup-auth-openai-codex-choice",
      fallback:
        "In the provider dialog, select OpenAI Codex. If it is already connected, close the dialog to see the connected row.",
      preparation: {
        kind: "settings",
        pageId: "providers",
        sectionId: "subscriptions",
      },
    },
  ],
  "scoped-models": [
    {
      id: "scoped-models-add",
      title: "Add a model",
      description:
        "Choose Add model and pick a model. Repeat for each model the composer should offer.",
      targetId: "setup-scoped-models-add",
      fallback:
        "Open Settings → Scoped models, choose Add model and pick a model.",
      preparation: {
        kind: "settings",
        pageId: "models",
        sectionId: "models",
      },
      advanceByClickingTarget: true,
    },
    {
      id: "scoped-models-list",
      title: "Keep the list short",
      description:
        "The composer offers only the models listed here. Remove one with its × button; with none listed, every authenticated model is offered.",
      targetId: "setup-scoped-models-list",
      fallback:
        "In Settings → Scoped models, remove a model with its × button.",
      preparation: {
        kind: "settings",
        pageId: "models",
        sectionId: "models",
      },
    },
  ],
  "agent-defaults": [
    {
      id: "agent-default-permission",
      title: "Choose default permissions",
      description: "Set the approval level new agents use by default.",
      targetId: "setup-agent-default-permission",
      fallback:
        "Open Settings → General and choose a default under Model and permissions.",
      preparation: {
        kind: "settings",
        pageId: "general",
        sectionId: "model",
      },
    },
    {
      id: "agent-profiles",
      title: "Review agent profiles",
      description:
        "Choose the model, permissions and instructions the Coding, Planning, Explore and Developer profiles use.",
      targetId: "setup-agent-profiles",
      fallback: "Open Settings → Agents and edit a built-in profile.",
      preparation: {
        kind: "settings",
        pageId: "agents",
        sectionId: "agents",
      },
    },
  ],
};
