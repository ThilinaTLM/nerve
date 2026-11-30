import type { ComposerDragReference } from "$lib/presentation/dnd/composer-reference-drag";
import { formatProjectEntryReference } from "$lib/presentation/dnd/project-entry-drag";
import type { ComposerReference } from "./composer-editor-api";
import { pathMentionReference } from "./composer-path-references";

/** `@launch:<id>`, as inserted by the launch completion source. */
export function launchMentionReference(
  id: string,
  label: string,
  title?: string,
): ComposerReference {
  return {
    insert: `@launch:${id}`,
    label,
    kind: "launch_definition",
    title: title ?? `@launch:${id}`,
  };
}

/** `@<url>` with the `#<number> <title>` chip the PR completion inserts. */
export function pullRequestMentionReference(
  url: string,
  number: number,
  title: string,
): ComposerReference {
  return {
    insert: `@${url}`,
    label: title ? `#${number} ${title}` : `#${number}`,
    kind: "pull_request",
    title: url,
  };
}

/** Mention chips for a dropped internal drag payload. */
export function composerReferencesFromDrag(
  references: readonly ComposerDragReference[],
): ComposerReference[] {
  return references.map((reference) => {
    switch (reference.type) {
      case "launch":
        return launchMentionReference(
          reference.id,
          reference.label,
          reference.title,
        );
      case "pull-request":
        return pullRequestMentionReference(
          reference.url,
          reference.number,
          reference.title,
        );
      default:
        return pathMentionReference(formatProjectEntryReference(reference));
    }
  });
}
