import type { GitProjectReadError } from "@nervekit/contracts/git";
import { isTransientGitReadError } from "@nervekit/tools/git";
import type { ActivityService } from "../activity/activity.service.js";

type NoticePort = Pick<ActivityService, "reportNotice" | "removeNotice">;

/**
 * Producer-owned bell notices for repositories the Git workspace cannot read.
 * One per failing repository; it clears itself once the repository reads again
 * or disappears. Transient failures (busy, cancelled) never notify.
 */
export class GitReadNotices {
  /** Shown notices by project: id to the text last reported. */
  readonly #shown = new Map<string, Map<string, string>>();

  constructor(
    private readonly activities: NoticePort,
    private readonly projectName: (projectId: string) => string | undefined,
  ) {}

  /** The project's complete current read errors. */
  report(projectId: string, errors: readonly GitProjectReadError[]): void {
    const projectName = this.projectName(projectId);
    const shown = this.#shown.get(projectId);
    const next = new Map<string, string>();
    for (const error of errors) {
      if (isTransientGitReadError(error.category)) continue;
      const id = noticeId(projectId, error.repo);
      const name =
        error.repo === "."
          ? (projectName ?? "repository")
          : (error.repo.split(/[\\/]/).filter(Boolean).pop() ?? error.repo);
      const title = `Couldn't read ${name}`;
      const key = `${title}\0${error.message}`;
      next.set(id, key);
      if (shown?.get(id) === key) continue;
      this.activities.reportNotice({
        id,
        kind: "git.read-error",
        title,
        message: error.message,
        scope: { projectId, projectName, repositoryPath: error.repo },
      });
    }
    for (const id of shown?.keys() ?? [])
      if (!next.has(id)) this.activities.removeNotice(id);
    if (next.size) this.#shown.set(projectId, next);
    else this.#shown.delete(projectId);
  }
}

function noticeId(projectId: string, repo: string): string {
  return `activity_git_read_${projectId}_${repo}`;
}
