import { createHash } from "node:crypto";
import { createDebouncedTask, sleep } from "@nervekit/primitives";
import { createReadStream, createWriteStream } from "node:fs";
import {
  mkdir,
  readdir,
  readFile,
  rename,
  rm,
  stat,
  unlink,
  writeFile,
} from "node:fs/promises";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import {
  installedPackManifestSchema,
  type InstalledPackManifest,
  type PackDefinition,
  type PackFile,
  type PackId,
  type PackState,
  type PackVariant,
} from "@nervekit/contracts/packs";
import { ApplicationError } from "../../core/application-error.js";

export const PROGRESS_INTERVAL_MS = 250;

export interface ExtractEntryOptions {
  archivePath: string;
  format: "tgz" | "zip";
  entry: string;
  destination: string;
  maxBytes: number;
  signal?: AbortSignal;
}

export interface PackServiceDeps {
  /** `<NERVE_HOME>/packs`. */
  packsPath: string;
  catalog: readonly PackDefinition[];
  /** `${process.platform}-${process.arch}` of this machine. */
  platform: string;
  extractEntry(options: ExtractEntryOptions): Promise<{ bytes: number }>;
  /** Publishes `packs.changed`. Progress events are throttled by the service. */
  onChanged(pack: PackState): void;
  /** Called before a pack folder is deleted (the speech engine releases its files). */
  beforeRemove?(id: PackId): Promise<void>;
  warn?(message: string, context?: Record<string, unknown>): void;
  now?(): Date;
  /** Minimum time between progress events. */
  progressIntervalMs?: number;
  /** Tries per file when the connection drops (default 5). */
  downloadAttempts?: number;
  /** Pause before a resumed try, multiplied by the try number (default 1 s). */
  retryDelayMs?: number;
  /** A download that receives no bytes for this long fails and resumes (default 60 s). */
  stallTimeoutMs?: number;
}

interface InstalledPack {
  manifest: InstalledPackManifest;
  directory: string;
  diskBytes: number;
}

interface ActiveInstall {
  plan: readonly PackDefinition[];
  controller: AbortController;
  /** Bytes of the whole plan, fixed when the install starts. */
  totalBytes: number;
  /** Bytes received across the whole plan. */
  receivedBytes: number;
  done: Promise<void>;
}

const MANIFEST_FILE = "pack.json";
const STAGING_PREFIX = ".staging-";

/** Catalog, install state and downloads of packs under `<NERVE_HOME>/packs`. */
export class PackService {
  readonly #deps: PackServiceDeps;
  readonly #installed = new Map<PackId, InstalledPack>();
  readonly #failures = new Map<PackId, string>();
  #active: ActiveInstall | undefined;
  #lastProgressAt = 0;

  constructor(deps: PackServiceDeps) {
    this.#deps = deps;
  }

  /**
   * Reads installed packs from disk and removes interrupted installs and
   * damaged folders. Never throws: a failed scan logs and leaves packs
   * reported as not installed.
   */
  async scan(): Promise<void> {
    try {
      await this.#scan();
    } catch (error) {
      this.#deps.warn?.("Pack scan failed", { error: String(error) });
    }
  }

  async #scan(): Promise<void> {
    this.#installed.clear();
    const root = this.#deps.packsPath;
    let names: string[];
    try {
      names = await readdir(root);
    } catch {
      return;
    }
    for (const name of names) {
      const directory = join(root, name);
      if (name.startsWith(STAGING_PREFIX)) {
        await rm(directory, { recursive: true, force: true });
        continue;
      }
      const definition = this.#deps.catalog.find((pack) => pack.id === name);
      let versions: string[];
      try {
        versions = await readdir(directory);
      } catch {
        continue;
      }
      for (const version of versions) {
        const versionDir = join(directory, version);
        const installed = await readInstalled(versionDir, name, version);
        if (!installed) {
          await rm(versionDir, { recursive: true, force: true });
          continue;
        }
        if (definition?.version === version)
          this.#installed.set(name, installed);
      }
    }
  }

  list(): PackState[] {
    return this.#deps.catalog.map((definition) => this.#state(definition));
  }

  get(id: PackId): PackState {
    return this.#state(this.#definition(id));
  }

  /** Absolute folder of the installed pack (catalog version), when installed. */
  installedDirectory(id: PackId): string | undefined {
    return this.#installed.get(id)?.directory;
  }

  /** Absolute path of an installed runtime pack's shared library for this platform. */
  installedLibrary(id: PackId): string | undefined {
    const directory = this.installedDirectory(id);
    const library = this.#variant(this.#definition(id))?.library;
    return directory && library ? join(directory, library) : undefined;
  }

  /** Starts downloading a pack and its missing requirements; returns at once. */
  install(id: PackId): PackState {
    const definition = this.#definition(id);
    if (this.#active) {
      if (this.#active.plan.some((pack) => pack.id === id)) {
        return this.#state(definition);
      }
      throw new ApplicationError(
        409,
        "PACK_INSTALL_BUSY",
        "Another download is in progress. Wait for it to finish or cancel it.",
        { retryable: true },
      );
    }
    if (this.#installed.has(id)) return this.#state(definition);
    const plan = this.#plan(definition);
    const active: ActiveInstall = {
      plan,
      controller: new AbortController(),
      totalBytes: plan.reduce((sum, pack) => {
        const variant = this.#variant(pack);
        return sum + (variant ? variantBytes(variant) : 0);
      }, 0),
      receivedBytes: 0,
      done: Promise.resolve(),
    };
    for (const pack of plan) this.#failures.delete(pack.id);
    this.#active = active;
    this.#publishPlan(active, true);
    active.done = this.#run(active).finally(() => {
      this.#active = undefined;
      for (const pack of plan) this.#deps.onChanged(this.#state(pack));
    });
    return this.#state(definition);
  }

  /** Aborts the running install this pack belongs to. */
  cancel(id: PackId): PackState {
    const definition = this.#definition(id);
    if (this.#active?.plan.some((pack) => pack.id === id)) {
      this.#active.controller.abort();
    }
    return this.#state(definition);
  }

  async remove(id: PackId): Promise<PackState> {
    const definition = this.#definition(id);
    if (this.#active?.plan.some((pack) => pack.id === id)) {
      throw new ApplicationError(
        409,
        "PACK_INSTALL_BUSY",
        "This pack is downloading. Cancel the download first.",
      );
    }
    const downloading = this.#active?.plan.find((pack) =>
      pack.requires.includes(id),
    );
    if (downloading) {
      throw new ApplicationError(
        409,
        "PACK_INSTALL_BUSY",
        `${downloading.title} is downloading and needs ${definition.title}. Cancel the download first.`,
      );
    }
    const dependent = this.#deps.catalog.find(
      (pack) => pack.requires.includes(id) && this.#installed.has(pack.id),
    );
    if (dependent) {
      throw new ApplicationError(
        409,
        "PACK_REQUIRED",
        `${dependent.title} needs ${definition.title}. Remove ${dependent.title} first.`,
      );
    }
    await this.#deps.beforeRemove?.(id);
    // Renaming first is all-or-nothing: Windows refuses to rename a folder
    // holding a loaded library, so a pack still in use fails here untouched
    // instead of ending up half deleted. The leftover is swept by the next scan.
    const folder = join(this.#deps.packsPath, id);
    const trash = join(this.#deps.packsPath, `${STAGING_PREFIX}removed-${id}`);
    try {
      await rm(trash, { recursive: true, force: true });
      await rename(folder, trash);
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "ENOENT") {
        throw new ApplicationError(
          409,
          "PACK_IN_USE",
          `${definition.title} is still in use and could not be removed. Restart Nerve and try again.`,
          { retryable: true },
        );
      }
    }
    this.#installed.delete(id);
    this.#failures.delete(id);
    await rm(trash, { recursive: true, force: true }).catch((error) =>
      this.#deps.warn?.("Pack folder cleanup failed", {
        pack: id,
        error: String(error),
      }),
    );
    const state = this.#state(definition);
    this.#deps.onChanged(state);
    return state;
  }

  /** Cancels a running install and waits for it to stop. */
  async dispose(): Promise<void> {
    const active = this.#active;
    if (!active) return;
    active.controller.abort();
    await active.done.catch(() => undefined);
  }

  #definition(id: PackId): PackDefinition {
    const definition = this.#deps.catalog.find((pack) => pack.id === id);
    if (!definition) {
      throw new ApplicationError(404, "PACK_NOT_FOUND", `Unknown pack: ${id}`);
    }
    return definition;
  }

  #variant(definition: PackDefinition): PackVariant | undefined {
    return (
      definition.variants.find(
        (variant) => variant.platform === this.#deps.platform,
      ) ?? definition.variants.find((variant) => variant.platform === "any")
    );
  }

  /** Requirements first, then the pack; installed packs are skipped. */
  #plan(definition: PackDefinition): PackDefinition[] {
    const plan: PackDefinition[] = [];
    const visit = (pack: PackDefinition, trail: readonly PackId[]) => {
      if (plan.includes(pack) || this.#installed.has(pack.id)) return;
      if (trail.includes(pack.id)) {
        throw new Error(`Pack requirements form a cycle at ${pack.id}`);
      }
      if (!this.#variant(pack)) {
        throw new ApplicationError(
          400,
          "PACK_UNSUPPORTED",
          `${pack.title} is not available for this platform (${this.#deps.platform}).`,
        );
      }
      for (const required of pack.requires) {
        visit(this.#definition(required), [...trail, pack.id]);
      }
      plan.push(pack);
    };
    visit(definition, []);
    return plan;
  }

  #state(definition: PackDefinition): PackState {
    const variant = this.#variant(definition);
    const downloadBytes = variant ? variantBytes(variant) : 0;
    const installed = this.#installed.get(definition.id);
    // A plan member that finished while the rest downloads reports installed.
    const active =
      this.#active?.plan.includes(definition) && !installed
        ? this.#active
        : undefined;
    const failure = this.#failures.get(definition.id);
    const status: PackState["status"] = !variant
      ? "unsupported"
      : active
        ? "downloading"
        : installed
          ? "installed"
          : failure
            ? "failed"
            : "not_installed";
    const missingBytes = (pack: PackDefinition, seen: Set<PackId>): number => {
      if (seen.has(pack.id) || this.#installed.has(pack.id)) return 0;
      seen.add(pack.id);
      const own = this.#variant(pack);
      return (
        (own ? variantBytes(own) : 0) +
        pack.requires.reduce(
          (sum, id) => sum + missingBytes(this.#definition(id), seen),
          0,
        )
      );
    };
    const voices = definition.speech?.voices;
    return {
      id: definition.id,
      kind: definition.kind,
      title: definition.title,
      description: definition.description,
      license: definition.license,
      source: definition.source,
      version: definition.version,
      requires: [...definition.requires],
      status,
      downloadBytes,
      // While downloading, progress covers the whole plan (requirements included).
      totalDownloadBytes: active
        ? active.totalBytes
        : variant
          ? missingBytes(definition, new Set())
          : 0,
      ...(active ? { receivedBytes: active.receivedBytes } : {}),
      ...(installed && status === "installed"
        ? { diskBytes: installed.diskBytes }
        : {}),
      ...(failure && status === "failed" ? { error: failure } : {}),
      ...(voices
        ? { voices, defaultVoice: definition.speech?.defaultVoice }
        : {}),
      ...(definition.transcription
        ? { languages: [...definition.transcription.languages] }
        : {}),
    };
  }

  #publishPlan(active: ActiveInstall, force: boolean): void {
    const now = Date.now();
    if (
      !force &&
      now - this.#lastProgressAt <
        (this.#deps.progressIntervalMs ?? PROGRESS_INTERVAL_MS)
    ) {
      return;
    }
    this.#lastProgressAt = now;
    for (const pack of active.plan) this.#deps.onChanged(this.#state(pack));
  }

  async #run(active: ActiveInstall): Promise<void> {
    const { signal } = active.controller;
    let failed: { pack: PackDefinition; message: string } | undefined;
    let cancelled = false;
    for (const pack of active.plan) {
      try {
        await this.#installPack(pack, active);
      } catch (error) {
        if (signal.aborted) cancelled = true;
        else {
          const message =
            error instanceof Error ? error.message : String(error);
          failed = { pack, message };
          this.#deps.warn?.("Pack install failed", {
            pack: pack.id,
            error: message,
          });
        }
        break;
      }
    }
    if (cancelled) {
      for (const pack of active.plan) {
        await rm(this.#stagingPath(pack), {
          recursive: true,
          force: true,
        }).catch((error) =>
          this.#deps.warn?.("Pack staging cleanup failed", {
            pack: pack.id,
            error: String(error),
          }),
        );
      }
    }
    if (failed) {
      for (const pack of active.plan) {
        if (!this.#installed.has(pack.id)) {
          this.#failures.set(
            pack.id,
            pack === failed.pack
              ? failed.message
              : `${failed.pack.title} could not be downloaded: ${failed.message}`,
          );
        }
      }
    }
  }

  #stagingPath(pack: PackDefinition): string {
    return join(
      this.#deps.packsPath,
      `${STAGING_PREFIX}${pack.id}-${pack.version}`,
    );
  }

  async #installPack(
    pack: PackDefinition,
    active: ActiveInstall,
  ): Promise<void> {
    const variant = this.#variant(pack)!;
    const staging = this.#stagingPath(pack);
    const { signal } = active.controller;
    await mkdir(staging, { recursive: true });
    const manifestFiles: InstalledPackManifest["files"] = [];
    for (const file of variant.files) {
      signal.throwIfAborted();
      manifestFiles.push(await this.#fetchFile(file, staging, active));
    }
    signal.throwIfAborted();
    const manifest: InstalledPackManifest = {
      id: pack.id,
      version: pack.version,
      platform: variant.platform,
      installedAt: (this.#deps.now?.() ?? new Date()).toISOString(),
      files: manifestFiles,
    };
    await writeFile(
      join(staging, MANIFEST_FILE),
      `${JSON.stringify(manifest, null, 2)}\n`,
    );
    const packRoot = join(this.#deps.packsPath, pack.id);
    const target = join(packRoot, pack.version);
    await mkdir(packRoot, { recursive: true });
    // Versions live in separate folders, so an install never renames over a
    // folder whose library may be loaded; older versions are removed best-effort.
    await rm(target, { recursive: true, force: true });
    await rename(staging, target);
    for (const entry of await readdir(packRoot)) {
      if (entry === pack.version) continue;
      await rm(join(packRoot, entry), { recursive: true, force: true }).catch(
        (error) =>
          this.#deps.warn?.("Old pack version could not be removed", {
            pack: pack.id,
            version: entry,
            error: String(error),
          }),
      );
    }
    this.#installed.set(pack.id, {
      manifest,
      directory: target,
      diskBytes: manifestFiles.reduce((sum, file) => sum + file.size, 0),
    });
    this.#failures.delete(pack.id);
  }

  /** Downloads (resuming a partial file), verifies and, for archives, extracts one file. */
  async #fetchFile(
    file: PackFile,
    staging: string,
    active: ActiveInstall,
  ): Promise<InstalledPackManifest["files"][number]> {
    const { signal } = active.controller;
    const finalPath = join(staging, file.path);
    await mkdir(dirname(finalPath), { recursive: true });
    const done = await verifiedFile(finalPath);
    if (done && !file.extract && done.sha256 === file.sha256) {
      active.receivedBytes += file.size;
      this.#publishPlan(active, false);
      return { path: file.path, sha256: done.sha256, size: done.size };
    }
    const downloadPath = file.extract
      ? join(staging, `${file.path}.archive.part`)
      : `${finalPath}.part`;
    await this.#downloadWithRetries(file, downloadPath, active);
    const actual = await hashFile(downloadPath);
    if (actual.size !== file.size || actual.sha256 !== file.sha256) {
      await unlink(downloadPath).catch(() => undefined);
      throw new Error(
        `Downloaded file ${file.path} failed verification (expected sha256 ${file.sha256.slice(0, 12)}…, got ${actual.sha256.slice(0, 12)}…).`,
      );
    }
    signal.throwIfAborted();
    if (file.extract) {
      await this.#deps.extractEntry({
        archivePath: downloadPath,
        format: file.extract.format,
        entry: file.extract.entry,
        destination: finalPath,
        maxBytes: 512 * 1024 * 1024,
        signal,
      });
      await unlink(downloadPath).catch(() => undefined);
    } else {
      await rename(downloadPath, finalPath);
    }
    const extracted = await hashFile(finalPath);
    return { path: file.path, sha256: extracted.sha256, size: extracted.size };
  }

  /**
   * A dropped connection resumes from the partial file (HTTP Range) after a
   * short pause, a few times, before the install fails. HTTP errors and
   * cancellation are not retried.
   */
  async #downloadWithRetries(
    file: PackFile,
    path: string,
    active: ActiveInstall,
  ): Promise<void> {
    const base = active.receivedBytes;
    const attempts = this.#deps.downloadAttempts ?? DOWNLOAD_ATTEMPTS;
    for (let attempt = 1; ; attempt += 1) {
      // Each attempt recounts this file from what is on disk.
      active.receivedBytes = base;
      try {
        await this.#download(file, path, active);
        return;
      } catch (error) {
        const { signal } = active.controller;
        if (signal.aborted || error instanceof HttpDownloadError) throw error;
        const fatal = describeFatalError(error);
        if (fatal) throw new Error(fatal, { cause: error });
        if (attempt >= attempts) throw error;
        this.#deps.warn?.("Pack download interrupted; resuming", {
          file: file.path,
          attempt,
          error: String(error),
        });
        await sleep(
          (this.#deps.retryDelayMs ?? DOWNLOAD_RETRY_DELAY_MS) * attempt,
          signal,
        );
      }
    }
  }

  async #download(
    file: PackFile,
    path: string,
    active: ActiveInstall,
  ): Promise<void> {
    const { signal } = active.controller;
    let offset = await fileSize(path);
    if (offset > file.size) {
      await unlink(path).catch(() => undefined);
      offset = 0;
    }
    if (offset === file.size) {
      active.receivedBytes += offset;
      return;
    }
    // No bytes for the stall timeout aborts this attempt; the caller resumes it.
    const stalled = new AbortController();
    const stall = createDebouncedTask(
      () => stalled.abort(new Error("Download stalled: no data received.")),
      this.#deps.stallTimeoutMs ?? DOWNLOAD_STALL_MS,
    );
    const attemptSignal = AbortSignal.any([signal, stalled.signal]);
    stall.schedule();
    try {
      const response = await fetch(file.url, {
        signal: attemptSignal,
        redirect: "follow",
        headers: offset > 0 ? { Range: `bytes=${offset}-` } : undefined,
      });
      let append = false;
      if (response.status === 206 && offset > 0) append = true;
      else if (response.status === 416 && offset > 0) {
        await unlink(path).catch(() => undefined);
        return await this.#download(file, path, active);
      } else if (!response.ok) {
        throw new HttpDownloadError(
          `Download failed with HTTP ${response.status}.`,
        );
      }
      if (!response.body) throw new Error("Download returned no data.");
      active.receivedBytes += append ? offset : 0;
      const publish = () => this.#publishPlan(active, false);
      async function* count(source: AsyncIterable<Uint8Array>) {
        for await (const chunk of source) {
          stall.schedule();
          active.receivedBytes += chunk.byteLength;
          publish();
          yield chunk;
        }
      }
      await pipeline(
        Readable.fromWeb(response.body as never),
        count,
        createWriteStream(path, { flags: append ? "a" : "w" }),
        { signal: attemptSignal },
      );
    } catch (error) {
      if (stalled.signal.aborted && !signal.aborted) {
        throw new Error("Download stalled: no data received.", {
          cause: error,
        });
      }
      throw error;
    } finally {
      stall.cancel();
    }
  }
}

const DOWNLOAD_ATTEMPTS = 5;
const DOWNLOAD_RETRY_DELAY_MS = 1_000;
const DOWNLOAD_STALL_MS = 60_000;

/** A local failure retrying cannot fix (disk full, no permission): the message to show, else undefined. */
function describeFatalError(error: unknown): string | undefined {
  switch ((error as NodeJS.ErrnoException | undefined)?.code) {
    case "ENOSPC":
      return "Not enough disk space to download this pack. Free some space and try again.";
    case "EACCES":
    case "EPERM":
    case "EROFS":
      return "Nerve cannot write to its packs folder. Check the folder's permissions and try again.";
    default:
      return undefined;
  }
}

/** The server answered with an error status; retrying will not help. */
class HttpDownloadError extends Error {}

function variantBytes(variant: PackVariant): number {
  return variant.files.reduce((sum, file) => sum + file.size, 0);
}

async function fileSize(path: string): Promise<number> {
  try {
    return (await stat(path)).size;
  } catch {
    return 0;
  }
}

async function hashFile(
  path: string,
): Promise<{ sha256: string; size: number }> {
  const hash = createHash("sha256");
  let size = 0;
  for await (const chunk of createReadStream(path)) {
    hash.update(chunk as Buffer);
    size += (chunk as Buffer).length;
  }
  return { sha256: hash.digest("hex"), size };
}

async function verifiedFile(
  path: string,
): Promise<{ sha256: string; size: number } | undefined> {
  if ((await fileSize(path)) === 0) return undefined;
  return hashFile(path);
}

/** A version folder is installed when `pack.json` is valid for it and every listed file has its size. */
async function readInstalled(
  directory: string,
  id: string,
  version: string,
): Promise<InstalledPack | undefined> {
  try {
    const manifest = installedPackManifestSchema.parse(
      JSON.parse(await readFile(join(directory, MANIFEST_FILE), "utf8")),
    );
    if (manifest.id !== id || manifest.version !== version) return undefined;
    let diskBytes = 0;
    for (const file of manifest.files) {
      if ((await stat(join(directory, file.path))).size !== file.size) {
        return undefined;
      }
      diskBytes += file.size;
    }
    return { manifest, directory, diskBytes };
  } catch {
    return undefined;
  }
}
