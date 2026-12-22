import type {
  GetAgentConfigurationResult,
  LeadSettingsOverrides,
} from "@nervekit/contracts/agent-configuration";
import type { TrustState } from "@nervekit/contracts/core";

/**
 * The user's `agent.json` waits for review or was declined: the daemon keeps
 * using the last version the user trusted, while `agentConfiguration.get`
 * returns the file on disk. Nothing may be shown from the file or saved to it
 * (a save would report success and change nothing).
 */
export type HeldUserSettings = {
  trust: Exclude<TrustState, "trusted">;
  /** The user settings in effect; absent without a project to read them from. */
  settings?: LeadSettingsOverrides;
};

export const HELD_USER_FILE_UNSHOWN =
  "Your agent settings file is not trusted, so it is not in use. The settings in effect can be shown once a project is open.";

export const HELD_USER_FILE_UNSAVED =
  "Not saved: your agent settings file waits for your decision. Trust it before changing settings here.";

/**
 * Whether the user's file is held back, and the settings in effect if so. A
 * project's `inherited` settings are resolved by the daemon from the last
 * trusted user file, so they show it without the daemon telling more. (For
 * tools and skills they include that project's trusted capabilities file.)
 */
export async function readHeldUserSettings(
  digest: string,
  projectId: string | undefined,
  api: {
    reviewState(): Promise<TrustState>;
    projectDocument(projectId: string): Promise<GetAgentConfigurationResult>;
  },
): Promise<HeldUserSettings | undefined> {
  if (digest === "missing") return undefined;
  const trust = await api.reviewState();
  if (trust === "trusted") return undefined;
  if (!projectId) return { trust };
  const project = await api.projectDocument(projectId);
  return {
    trust,
    settings: project.status === "available" ? project.inherited : undefined,
  };
}
