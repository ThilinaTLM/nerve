import { SvelteSet } from "svelte/reactivity";
import type { FilesystemProjectEntry } from "@nervekit/contracts/filesystem";
import { confirmFileTabsAtPath } from "$lib/application/workspace";
import { getDesktopBridge } from "$lib/platform/desktop/desktop-bridge.svelte";
import {
  copyProjectEntry,
  createProjectEntry,
  deleteProjectEntries,
  moveProjectEntry,
} from "../api/filesystem.api";
import { describeFileOperationError } from "./file-operation-errors";
import { FileWork } from "./file-operation-progress.svelte";
import {
  discardFileExplorerPath,
  retargetFileExplorerPath,
} from "./file-explorer-actions.svelte";
import {
  baseName,
  duplicateName,
  joinPath,
  parentPath,
} from "./file-explorer-paths";
import { ensureFileExplorerProject } from "./file-explorer-state.svelte";
import {
  closeFileTabsAtPath,
  retargetFileTabsAtPath,
} from "./file-tabs.svelte";

export type FileOperationContext = {
  projectId: string;
  /** Re-lists the loaded directories and Git status. */
  refresh: (directories: string[]) => Promise<void>;
  /** Pushes expansion changes to the live-update monitor. */
  syncMonitorDemand: () => void;
};

export type PathPair = { from: string; to: string };

function uniqueDirectories(paths: readonly string[]): string[] {
  return [...new SvelteSet(paths)];
}

function describeNames(paths: readonly string[]): string {
  const [first] = paths;
  return paths.length === 1 && first
    ? `“${baseName(first)}”`
    : `${paths.length} items`;
}

const RUNNING_VERBS: Record<string, string> = {
  Moved: "Moving",
  Renamed: "Renaming",
  Restored: "Restoring",
  Copied: "Copying",
  Duplicated: "Duplicating",
};
const runningVerb = (verb: string) => RUNNING_VERBS[verb] ?? verb;

/** Names present in `directory` (as last listed), for collision-free copies. */
export function listedNames(projectId: string, directory: string): Set<string> {
  const project = ensureFileExplorerProject(projectId);
  return new SvelteSet(
    (project.directories[directory]?.entries ?? []).map((e) => e.name),
  );
}

export async function createFileExplorerEntry(
  context: FileOperationContext,
  parent: string,
  kind: "file" | "directory",
  name: string,
): Promise<FilesystemProjectEntry> {
  const response = await createProjectEntry({
    projectId: context.projectId,
    parentPath: parent,
    name,
    kind,
  });
  await context.refresh([parent]);
  return response.entry;
}

/**
 * Moves entries one by one, following open tabs and expansion. Reports
 * progress and failures to Activity and offers a single Undo (inverse moves)
 * for what moved.
 */
export async function moveFileExplorerEntries(
  context: FileOperationContext,
  moves: readonly PathPair[],
  options: { undoable?: boolean; verb?: string } = {},
): Promise<PathPair[]> {
  const verb = options.verb ?? "Moved";
  const sources = moves.map((move) => move.from);
  const work = new FileWork({
    projectId: context.projectId,
    kind: "files.move",
    title: `${runningVerb(verb)} ${describeNames(sources)}`,
    total: moves.length,
    pendingPaths: sources,
  });
  const done: PathPair[] = [];
  let failure: unknown;
  for (const [index, move] of moves.entries()) {
    if (work.cancelled) break;
    work.step(index, move.from);
    try {
      await moveProjectEntry(context.projectId, move.from, move.to);
      retargetFileExplorerPath(context.projectId, move.from, move.to);
      retargetFileTabsAtPath({
        projectId: context.projectId,
        from: move.from,
        to: move.to,
      });
      done.push(move);
    } catch (caught) {
      failure = caught;
      break;
    }
  }
  if (done.length > 0) {
    context.syncMonitorDemand();
    await context.refresh(
      uniqueDirectories(
        done.flatMap((move) => [parentPath(move.from), parentPath(move.to)]),
      ),
    );
  }
  const partial = `${verb} ${done.length} of ${moves.length} items`;
  if (failure) {
    work.finish({
      status: "failed",
      title:
        done.length > 0
          ? partial
          : `Could not ${verb.toLowerCase().replace(/d$/, "")} ${describeNames(sources)}`,
      message: describeFileOperationError(failure),
    });
  } else if (done.length < moves.length) {
    work.finish({ status: "cancelled", title: partial });
  } else {
    const undo = done.map(({ from, to }) => ({ from: to, to: from })).reverse();
    work.finish({
      status: "succeeded",
      title: `${verb} ${describeNames(sources)}`,
      undo:
        options.undoable === false
          ? undefined
          : () =>
              void moveFileExplorerEntries(context, undo, {
                undoable: false,
                verb: "Restored",
              }),
    });
  }
  return done;
}

export async function copyFileExplorerEntries(
  context: FileOperationContext,
  copies: readonly PathPair[],
  options: { verb?: string } = {},
): Promise<PathPair[]> {
  const verb = options.verb ?? "Copied";
  const sources = copies.map((copy) => copy.from);
  const work = new FileWork({
    projectId: context.projectId,
    kind: "files.copy",
    title: `${runningVerb(verb)} ${describeNames(sources)}`,
    total: copies.length,
    pendingPaths: sources,
  });
  const done: PathPair[] = [];
  let failure: unknown;
  for (const [index, copy] of copies.entries()) {
    if (work.cancelled) break;
    work.step(index, copy.from);
    try {
      await copyProjectEntry(context.projectId, copy.from, copy.to);
      done.push(copy);
    } catch (caught) {
      failure = caught;
      break;
    }
  }
  if (done.length > 0)
    await context.refresh(uniqueDirectories(done.map((c) => parentPath(c.to))));
  if (failure) {
    work.finish({
      status: "failed",
      title:
        done.length > 0
          ? `${verb} ${done.length} of ${copies.length} items`
          : `Could not copy ${describeNames(sources)}`,
      message: describeFileOperationError(failure),
    });
  } else if (done.length < copies.length) {
    work.finish({
      status: "cancelled",
      title: `${verb} ${done.length} of ${copies.length} items`,
    });
  } else {
    work.finish({
      status: "succeeded",
      title: `${verb} ${describeNames(sources)}`,
    });
  }
  return done;
}

/** Destination paths for copying `sources` into `target`, renaming on collision. */
export function planCopyNames(
  projectId: string,
  sources: ReadonlyArray<{ path: string; kind: "file" | "directory" }>,
  target: string,
): PathPair[] {
  const taken = listedNames(projectId, target);
  return sources.map((source) => {
    const name = baseName(source.path);
    const unique = taken.has(name)
      ? duplicateName(name, source.kind === "directory", taken)
      : name;
    taken.add(unique);
    return { from: source.path, to: joinPath(target, unique) };
  });
}

export type DeleteMethod = "trash" | "delete";

/** Trashes (desktop) or permanently deletes entries, closing their tabs. */
export async function deleteFileExplorerEntries(
  context: FileOperationContext,
  entries: readonly FilesystemProjectEntry[],
  method: DeleteMethod,
): Promise<void> {
  const removed: string[] = [];
  let failure: unknown;
  const bridge = method === "trash" ? getDesktopBridge() : undefined;
  if (method === "trash" && !bridge) return;
  const paths = entries.map((entry) => entry.path);
  const names = describeNames(paths);
  const work = new FileWork({
    projectId: context.projectId,
    kind: method === "trash" ? "files.trash" : "files.delete",
    title:
      method === "trash" ? `Moving ${names} to trash` : `Deleting ${names}`,
    total: entries.length,
    pendingPaths: paths,
  });
  try {
    for (const [index, entry] of entries.entries()) {
      if (work.cancelled) break;
      const descendants = entry.kind === "directory";
      if (
        !(await confirmFileTabsAtPath({
          projectId: context.projectId,
          path: entry.path,
          descendants,
        }))
      )
        break;
      work.step(index, entry.path);
      if (bridge) {
        await bridge.files.trashProjectEntry({
          projectId: context.projectId,
          relativePath: entry.path,
        });
      } else {
        await deleteProjectEntries(context.projectId, [entry.path]);
      }
      closeFileTabsAtPath({
        projectId: context.projectId,
        path: entry.path,
        descendants,
      });
      discardFileExplorerPath(context.projectId, entry.path);
      removed.push(entry.path);
    }
  } catch (caught) {
    failure = caught;
  }
  if (removed.length > 0) {
    context.syncMonitorDemand();
    await context.refresh(uniqueDirectories(removed.map(parentPath)));
  }
  const removedNames = describeNames(removed);
  if (failure) {
    work.finish({
      status: "failed",
      title:
        method === "trash"
          ? "Could not move entry to trash"
          : "Could not delete entry",
      message: describeFileOperationError(failure),
    });
  } else if (work.cancelled) {
    work.finish({
      status: "cancelled",
      title: `${method === "trash" ? "Moved to trash:" : "Deleted"} ${removed.length} of ${entries.length} items`,
    });
  } else {
    // Declining a tab's unsaved changes stops quietly; what was removed counts.
    work.finish(
      removed.length > 0
        ? {
            status: "succeeded",
            title:
              method === "trash"
                ? `Moved ${removedNames} to trash`
                : `Deleted ${removedNames}`,
          }
        : undefined,
    );
  }
}
