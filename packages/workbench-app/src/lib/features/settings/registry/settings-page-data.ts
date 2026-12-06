import type { SettingsScopeTarget } from "./settings-scope";

/**
 * Page ids, labels, sections and nav grouping as plain data. Icons are attached
 * in `settings-pages.ts`; keeping this file free of components lets guards and
 * tests read the page contract without a Svelte compiler.
 */
export type SettingsScopeKind = SettingsScopeTarget["kind"];

export type SubpageData = {
  id: string;
  label: string;
  description: string;
};

export type PageData = {
  label: string;
  description?: string;
  sections: { id: string; label: string }[];
  /**
   * The page drills into one item (`Page › Item`). `param` names the item
   * (e.g. "extension"); the item ids come from the page's own data unless
   * `items` fixes them.
   */
  detail?: { param: string; items?: { id: string; label: string }[] };
  /** Less-used settings opened from the page's More section. */
  subpages?: SubpageData[];
};

/** The section listing a page's sub-pages. */
export const SUBPAGES_SECTION = { id: "more", label: "More" } as const;

/** Adds sub-pages: a More section on the page and a fixed detail item per sub-page. */
function withSubpages(
  page: Omit<PageData, "detail" | "subpages">,
  subpages: SubpageData[],
): PageData {
  return {
    ...page,
    sections: [...page.sections, SUBPAGES_SECTION],
    detail: {
      param: "page",
      items: subpages.map(({ id, label }) => ({ id, label })),
    },
    subpages,
  };
}

const providers = withSubpages(
  {
    label: "Providers",
    description:
      "Where Nerve gets its models: subscriptions, API keys and custom endpoints.",
    sections: [
      { id: "subscriptions", label: "Subscriptions" },
      { id: "api-keys", label: "API keys" },
    ],
  },
  [
    {
      id: "custom-providers",
      label: "Custom providers",
      description: "Local or self-hosted endpoints with their own API key.",
    },
    {
      id: "custom-models",
      label: "Custom models",
      description:
        "Models the composer picker offers beyond the built-in list.",
    },
  ],
);
const extensions: PageData = {
  label: "Extensions",
  description: "Open an extension to set it up and add the accounts it uses.",
  sections: [{ id: "builtin", label: "Built-in" }],
  detail: { param: "extension" },
};
const accounts: PageData = {
  label: "Accounts",
  description: "Credentials extensions use to reach other services.",
  sections: [{ id: "accounts", label: "Accounts" }],
};
const mcpServers: PageData = {
  label: "MCP servers",
  description:
    "Programs and services that give the agent more tools. A project server replaces one of yours with the same name once you approve it.",
  sections: [{ id: "servers", label: "Servers" }],
  detail: { param: "server" },
};
const general = withSubpages(
  {
    label: "General",
    description: "Defaults for new conversations. Projects can override them.",
    sections: [
      { id: "new-conversations", label: "New conversations" },
      { id: "model", label: "Model" },
      { id: "compaction", label: "Compaction" },
      { id: "prompt-cache", label: "Prompt cache" },
    ],
  },
  [
    {
      id: "titles",
      label: "Titles",
      description: "Name new conversations with a small model.",
    },
  ],
);
const tools: PageData = {
  label: "Tools",
  description: "What the agent can use, grouped by where each tool comes from.",
  sections: [{ id: "tools", label: "Tools" }],
};
const skills: PageData = {
  label: "Skills",
  description:
    "Grouped by where each skill comes from. A project skill replaces one of yours with the same name.",
  sections: [{ id: "skills", label: "Skills" }],
};
const agents: PageData = {
  label: "Agent profiles",
  description:
    "Profiles that set a conversation's model, tools and instructions. Edits don't change conversations already started.",
  sections: [{ id: "agents", label: "Agent profiles" }],
  detail: { param: "profile" },
};
const subAgents: PageData = {
  label: "Sub-agents",
  description:
    "Profiles the lead agent can delegate to. Edits don't change sub-agents already started.",
  sections: [{ id: "sub-agents", label: "Sub-agents" }],
  detail: { param: "profile" },
};
const permissionRules: PageData = {
  label: "Permissions",
  description:
    "Rule sets decide which tool calls are allowed, asked about or blocked.",
  sections: [{ id: "rule-sets", label: "Rule sets" }],
  detail: { param: "rule-set" },
};
const models: PageData = {
  label: "Scoped models",
  description:
    "The models the composer offers, picked by hand. With none listed, it offers every authenticated model.",
  sections: [{ id: "models", label: "Scoped models" }],
};
const suggestions: PageData = {
  label: "Suggestions",
  description:
    "Prompts offered in the composer. A project suggestion replaces one with the same name.",
  sections: [{ id: "suggestions", label: "Suggestions" }],
  detail: { param: "suggestion" },
};

const userPages: Record<string, PageData> = {
  providers,
  extensions,
  accounts,
  "mcp-servers": mcpServers,
  general,
  tools,
  skills,
  agents,
  "sub-agents": subAgents,
  "permission-rules": permissionRules,
  models,
  workbench: {
    label: "Appearance",
    description: "How Nerve looks and behaves on this computer.",
    sections: [
      { id: "appearance", label: "Appearance" },
      { id: "desktop", label: "Desktop" },
    ],
  },
  notifications: {
    label: "Notifications",
    description: "When and how Nerve alerts you.",
    sections: [
      { id: "general", label: "General" },
      { id: "sounds", label: "Sounds" },
    ],
  },
  dictation: {
    label: "Dictation",
    description: "Speak instead of typing, with ChatGPT or on this computer.",
    sections: [
      { id: "model", label: "Model" },
      { id: "hints", label: "Hints" },
    ],
  },
  "read-aloud": {
    label: "Read aloud",
    description: "Hear replies and Markdown documents read to you.",
    sections: [
      { id: "model", label: "Model" },
      { id: "playback", label: "Playback" },
    ],
  },
  suggestions,
  storage: {
    label: "Storage",
    description: "What Nerve keeps on this computer, and how to free space.",
    sections: [{ id: "storage", label: "Storage" }],
  },
  "background-jobs": {
    label: "Jobs",
    description:
      "Work Nerve does on its own. A job that keeps failing shows in the notification bell.",
    sections: [{ id: "jobs", label: "Jobs" }],
  },
  "remote-access": withSubpages(
    {
      label: "Remote access",
      description:
        "Open Nerve from your phone or another computer, and manage the devices that can.",
      sections: [
        { id: "tailscale", label: "Tailscale" },
        { id: "local-network", label: "Same network" },
        { id: "devices", label: "Devices" },
        { id: "passkeys", label: "Passkeys" },
      ],
    },
    [
      {
        id: "activity",
        label: "Recent activity",
        description: "Pairing, sign-ins, failed attempts and revocations.",
      },
    ],
  ),
  system: {
    label: "Advanced",
    description: "Listener, diagnostics and daemon controls.",
    sections: [
      { id: "network", label: "Listener" },
      { id: "diagnostics", label: "Diagnostics" },
      { id: "resource-concurrency", label: "Resource concurrency" },
      { id: "daemon", label: "Daemon" },
      { id: "desktop-rendering", label: "Desktop rendering" },
      { id: "launch-context", label: "Launch context" },
      { id: "system-information", label: "System information" },
    ],
  },
  about: withSubpages(
    {
      label: "About",
      description: "The version you run, its license and where to learn more.",
      sections: [
        { id: "version", label: "Version" },
        { id: "license", label: "License" },
        { id: "links", label: "Links" },
      ],
    },
    [
      {
        id: "shortcuts",
        label: "Shortcuts",
        description: "Fixed keys; the primary modifier follows your platform.",
      },
    ],
  ),
};

const projectPages: Record<string, PageData> = {
  general: {
    ...general,
    description:
      "Overrides for this project; anything unset follows your user settings.",
  },
  tools,
  // A project skill opens its review page; user skills have none.
  skills: { ...skills, detail: { param: "skill" } },
  "mcp-servers": mcpServers,
  extensions: {
    ...extensions,
    description:
      "Overrides for this project; anything unset follows your user settings.",
  },
  agents: {
    ...agents,
    description:
      "Profiles stored in this project, shared with everyone who opens the repo.",
  },
  "sub-agents": {
    ...subAgents,
    description:
      "Sub-agent profiles stored in this project, shared with everyone who opens the repo.",
  },
  "permission-rules": permissionRules,
  suggestions,
};

export const pagesByScope: Record<
  SettingsScopeKind,
  Record<string, PageData>
> = {
  user: userPages,
  project: projectPages,
};

export type NavLayout = readonly {
  id: string;
  title: string;
  pages: readonly string[];
}[];

/** The settings nav: one layout, with or without an open project. */
export const settingsNavLayout: NavLayout = [
  {
    id: "connections",
    title: "Connections",
    pages: ["providers", "accounts"],
  },
  {
    id: "agent",
    title: "Agent",
    pages: [
      "general",
      "models",
      "agents",
      "sub-agents",
      "permission-rules",
      "tools",
      "skills",
      "mcp-servers",
      "extensions",
    ],
  },
  {
    id: "app",
    title: "App",
    pages: [
      "workbench",
      "notifications",
      "dictation",
      "read-aloud",
      "suggestions",
    ],
  },
  {
    id: "system",
    title: "System",
    pages: ["remote-access", "storage", "background-jobs", "system", "about"],
  },
];

/** Page ids of a scope in nav order. */
export function settingsPageIds(kind: SettingsScopeKind): string[] {
  return settingsNavLayout
    .flatMap((group) => group.pages)
    .filter((id) => Object.hasOwn(pagesByScope[kind], id));
}

/** General opens first in every scope, even though Connections leads the nav. */
export const DEFAULT_SETTINGS_PAGE_ID = "general";

/** Stale or foreign ids (restored state, links) fall back to the default page. */
export function resolveSettingsPageId(
  kind: SettingsScopeKind,
  pageId: string | undefined,
): string {
  return pageId && Object.hasOwn(pagesByScope[kind], pageId)
    ? pageId
    : DEFAULT_SETTINGS_PAGE_ID;
}

/** The page's detail declaration; undefined for pages without drill-in. */
export function settingsPageDetail(
  kind: SettingsScopeKind,
  pageId: string | undefined,
): PageData["detail"] {
  return pageId && Object.hasOwn(pagesByScope[kind], pageId)
    ? pagesByScope[kind][pageId]!.detail
    : undefined;
}

/** A deep link: a page, optionally one of its detail items and a section. */
export type SettingsTarget = {
  pageId?: string;
  item?: string;
  section?: string;
};

export type SettingsRedirect = {
  /** With `item`, only that detail item moved (a sub-page that became a page). */
  from: { pageId: string; item?: string; section?: string };
  to: { pageId: string; item?: string; section?: string };
};

/** Turned off only by tests that exercise targets without redirects. */
export const SETTINGS_REDIRECTS_ENABLED = true;

/**
 * The scope a deep link resolves in. The settings surface shows user and
 * project pages together, so user pages (Devices, Notifications…) stay user
 * pages while a project is open; only the rest resolve in the project.
 */
export function settingsScopeForPage(
  projectOpen: boolean,
  pageId: string | undefined,
  item?: string,
): SettingsScopeKind {
  if (!projectOpen) return "user";
  // An old id (Devices, Shortcuts, General › Voice) resolves where its page lives now.
  const page =
    (item ? movedSettingsItem(pageId, item)?.pageId : undefined) ??
    settingsRedirects.find((r) => r.from.pageId === pageId && !r.from.item)?.to
      .pageId ??
    pageId;
  return page && Object.hasOwn(pagesByScope.user, page) ? "user" : "project";
}

/** Old page/section targets and where they live now. */
export const settingsRedirects: readonly SettingsRedirect[] = [
  { from: { pageId: "integrations" }, to: { pageId: "extensions" } },
  {
    from: { pageId: "providers", section: "custom-providers" },
    to: { pageId: "providers", item: "custom-providers" },
  },
  {
    from: { pageId: "providers", section: "custom-models" },
    to: { pageId: "providers", item: "custom-models" },
  },
  // Voice was a General sub-page, then an App page, before dictation and
  // read aloud got a page each.
  { from: { pageId: "general", item: "voice" }, to: { pageId: "dictation" } },
  { from: { pageId: "voice" }, to: { pageId: "dictation" } },
  { from: { pageId: "titles" }, to: { pageId: "general", item: "titles" } },
  { from: { pageId: "shortcuts" }, to: { pageId: "about", item: "shortcuts" } },
  { from: { pageId: "remote" }, to: { pageId: "remote-access" } },
  {
    from: { pageId: "devices", section: "activity" },
    to: { pageId: "remote-access", item: "activity" },
  },
  { from: { pageId: "devices" }, to: { pageId: "remote-access" } },
];

/** Where a detail item that became its own page lives now, if it moved. */
function movedSettingsItem(
  pageId: string | undefined,
  item: string | undefined,
): SettingsRedirect["to"] | undefined {
  if (!pageId || !item) return undefined;
  return settingsRedirects.find(
    (r) => r.from.pageId === pageId && r.from.item === item,
  )?.to;
}

/**
 * Normalizes a deep link for a scope: applies redirects (section-specific
 * entries win over page-wide ones), and drops `item` for pages without a
 * detail. A redirect whose destination page is not in the scope is ignored.
 */
export function resolveSettingsTarget(
  kind: SettingsScopeKind,
  target: SettingsTarget,
  options: {
    redirects?: readonly SettingsRedirect[];
    enabled?: boolean;
  } = {},
): SettingsTarget {
  const {
    redirects = settingsRedirects,
    enabled = SETTINGS_REDIRECTS_ENABLED,
  } = options;
  let next = target;
  const { pageId } = target;
  if (enabled && pageId) {
    const match =
      redirects.find(
        (r) =>
          r.from.pageId === pageId &&
          r.from.item !== undefined &&
          r.from.item === target.item,
      ) ??
      redirects.find(
        (r) =>
          r.from.pageId === pageId &&
          !r.from.item &&
          r.from.section !== undefined &&
          r.from.section === target.section,
      ) ??
      redirects.find(
        (r) => r.from.pageId === pageId && !r.from.item && !r.from.section,
      );
    if (match && Object.hasOwn(pagesByScope[kind], match.to.pageId)) {
      next = {
        pageId: match.to.pageId,
        ...(match.to.item ? { item: match.to.item } : {}),
        ...((match.to.section ?? target.section)
          ? { section: match.to.section ?? target.section }
          : {}),
      };
    }
  }
  const resolvedPage = next.pageId
    ? resolveSettingsPageId(kind, next.pageId)
    : undefined;
  const detail = settingsPageDetail(kind, resolvedPage);
  // Fixed items (sub-pages) are known here; other lists validate themselves.
  const itemKept =
    !!next.item &&
    !!detail &&
    (!detail.items || detail.items.some((item) => item.id === next.item));
  return {
    ...(next.pageId ? { pageId: resolvedPage } : {}),
    ...(itemKept ? { item: next.item } : {}),
    ...(next.section ? { section: next.section } : {}),
  };
}
