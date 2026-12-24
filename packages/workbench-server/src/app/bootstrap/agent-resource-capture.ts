import { resolveAgentModel } from "@nervekit/harness/models";
import type { Skill } from "@nervekit/harness/resources";
import { listAvailableSkills } from "../../core-host/resources/resource-loader.js";

type Models = Parameters<typeof resolveAgentModel>[1];

/** Whether the model a `/model` pointer names is still in the catalog (for `missing-reference` diagnostics). */
export const referenceAvailable =
  (models: Models) =>
  (pointer: string, value: unknown): boolean => {
    if (!pointer.endsWith("/model")) return true;
    const selection = value as { provider: string; modelId: string };
    try {
      const model = resolveAgentModel(selection, models);
      return (
        model.provider === selection.provider && model.id === selection.modelId
      );
    } catch {
      return false;
    }
  };

/** The names of the user and project skills of a project, which its conversations' settings can switch. */
export async function discoverFileSkillNames(
  projectDirectory: string,
  storageHome: string,
): Promise<string[]> {
  const { skills } = await listAvailableSkills(projectDirectory, {
    storageHome,
  });
  return skills
    .filter((skill) => skill.source === "project" || skill.source === "user")
    .map((skill) => skill.name);
}

/**
 * Reads a project's file skill names on every call, so a skill added while the server runs is
 * offered. Calls that overlap share one discovery; nothing is kept once it settles.
 */
export function fileSkillRefresh(
  storageHome: string,
  record: (projectId: string, names: string[]) => void,
): (projectId: string, projectDirectory: string) => Promise<void> {
  const running = new Map<string, Promise<void>>();
  return (projectId, projectDirectory) => {
    const key = `${projectId}:${projectDirectory}`;
    let pending = running.get(key);
    if (!pending) {
      pending = discoverFileSkillNames(projectDirectory, storageHome)
        .then((names) => record(projectId, names))
        .finally(() => running.delete(key));
      running.set(key, pending);
    }
    return pending;
  };
}

/** The names of a skill catalog's current skills. */
export const skillNames = (catalog: { skills: readonly Skill[] }): string[] =>
  catalog.skills.map((skill) => skill.name);

/** A counter that advances whenever the fingerprint of the resources a configuration depends on changes. */
export function resourceGenerationOf(fingerprint: () => string): () => number {
  let version = 0;
  let previous = "";
  return () => {
    const current = fingerprint();
    if (current !== previous) {
      version++;
      previous = current;
    }
    return version;
  };
}
