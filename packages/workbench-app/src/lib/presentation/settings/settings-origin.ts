import type { Layer } from "@nervekit/contracts/core";
/** Where a group of settings items comes from. Lists order groups Project, User, other sources, Built-in. */
export type SettingsOrigin =
  | { kind: "project" }
  | { kind: "user" }
  | { kind: "builtin" }
  | { kind: "agent-browser" }
  | { kind: "browser-valet" }
  | { kind: "extension"; name: string };

/** The layer a switch, value or action applies to. */
export type SettingsLayer = Layer;

export const USER_COLUMN_TIP =
  "Your setting. Applies in every project unless the project sets its own.";

export function projectColumnTip(project: string): string {
  return `Project: settings for ${project} only. Follows User until set.`;
}

/** Why a project column is disabled: its settings file is not trusted yet. */
export function lockedColumnTip(project: string): string {
  return `Not applied until you review ${project}'s settings file`;
}

export function originLabel(origin: SettingsOrigin): string {
  switch (origin.kind) {
    case "project":
      return "Project";
    case "user":
      return "User";
    case "builtin":
      return "Built-in";
    case "agent-browser":
      return "Agent Browser";
    case "browser-valet":
      return "Browser Valet";
    case "extension":
      return origin.name;
  }
}

export function originTip(origin: SettingsOrigin, project?: string): string {
  switch (origin.kind) {
    case "project": {
      const name = project ?? "the project";
      return `Defined in ${name}'s .nerve folder and shared with everyone who opens the repository. Only exists in ${name}.`;
    }
    case "user":
      return "Defined in your Nerve home. Available in every project.";
    case "builtin":
      return "Comes with Nerve.";
    case "agent-browser":
      return "Provided by Agent Browser.";
    case "browser-valet":
      return "Provided by Browser Valet (bvl). Drives your own Chrome.";
    case "extension":
      return `Provided by ${origin.name}.`;
  }
}

/** Why the User controls are read-only while the user's settings file is not trusted. */
export const lockedUserTip =
  "In effect now. Your agent settings file is not trusted, so this can't be changed here.";
