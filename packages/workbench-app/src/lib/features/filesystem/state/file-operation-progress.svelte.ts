import { SvelteSet } from "svelte/reactivity";
import {
  activityInbox,
  type LocalWorkHandle,
} from "$lib/application/activity/activity-state.svelte";

const pending = new SvelteSet<string>();
const pendingKey = (projectId: string, path: string) => `${projectId}\n${path}`;

/** Paths a file operation is working on in a project: the tree dims them and shows a spinner. */
export function fileOperationPendingPaths(
  projectId: string,
): ReadonlySet<string> {
  const prefix = pendingKey(projectId, "");
  return new SvelteSet(
    [...pending]
      .filter((key) => key.startsWith(prefix))
      .map((key) => key.slice(prefix.length)),
  );
}

/**
 * One file operation over items, reported to Activity (and the bell island):
 * progress per item, Cancel between items when there are several, and the
 * outcome. The entry starts at the first item, so an operation the user backs
 * out of before any item leaves nothing behind.
 */
export class FileWork {
  #handle?: LocalWorkHandle;
  #cancelled = false;
  #pendingKeys: string[] = [];

  constructor(
    private readonly options: {
      projectId: string;
      kind: "files.copy" | "files.move" | "files.trash" | "files.delete";
      /** "Copying 3 items", "Moving “a.ts”". */
      title: string;
      total: number;
      /** Paths dimmed in the tree until the work ends. */
      pendingPaths: readonly string[];
    },
  ) {
    for (const path of options.pendingPaths) {
      const key = pendingKey(options.projectId, path);
      pending.add(key);
      this.#pendingKeys.push(key);
    }
  }

  /** Cancel was chosen: the loop stops before its next item. */
  get cancelled(): boolean {
    return this.#cancelled;
  }

  /** Reports the item about to run (0-based) and its path; the title already names a single item. */
  step(index: number, itemPath: string): void {
    const several = this.options.total > 1;
    const progress = several
      ? { completed: index, total: this.options.total }
      : undefined;
    const path = several ? itemPath : undefined;
    if (!this.#handle) {
      this.#handle = activityInbox.startLocal(
        {
          kind: this.options.kind,
          title: this.options.title,
          message: path,
          scope: { projectId: this.options.projectId },
          progress,
        },
        this.options.total > 1 ? () => this.#cancel() : undefined,
      );
      return;
    }
    this.#handle.update({ message: path, progress });
  }

  #cancel(): void {
    this.#cancelled = true;
    this.#handle?.update({
      cancellable: false,
      message: "Stopping after the current item",
    });
  }

  /** Ends the work; without a result a started entry ends as stopped. */
  finish(result: Parameters<LocalWorkHandle["finish"]>[0] | undefined): void {
    for (const key of this.#pendingKeys) pending.delete(key);
    this.#pendingKeys = [];
    this.#handle?.finish(
      result ?? { status: "cancelled", title: this.options.title },
    );
  }
}
