import { createHash } from "node:crypto";
import { constants, createReadStream } from "node:fs";
import {
  chmod,
  lstat,
  mkdir,
  open,
  readdir,
  readFile,
  rename,
  rm,
  writeFile,
} from "node:fs/promises";
import { dirname, resolve, sep } from "node:path";
import { createId } from "@nervekit/contracts";
import type { Asset, AssetCategory } from "@nervekit/contracts/core";
import type { CoreStorage } from "../storage/core-storage.js";

export interface RegisterAsset {
  conversationId: string;
  toolCallId?: string;
  asyncBashId?: string;
  category: AssetCategory;
  logicalPath: string;
  mediaType?: string;
}
export interface WriteAsset extends RegisterAsset {
  content: string | Uint8Array;
}

export class MissingAssetError extends Error {
  constructor() {
    super("Asset not found.");
    this.name = "MissingAssetError";
  }
}

export class AssetStore {
  readonly dataDir: string;

  constructor(
    dataDir: string,
    private readonly storage: CoreStorage,
  ) {
    this.dataDir = resolve(dataDir);
  }

  path(logicalPath: string): string {
    if (
      !logicalPath ||
      logicalPath.includes("\\") ||
      logicalPath
        .split("/")
        .some((part) => part === ".." || part === "" || part === ".") ||
      /^[A-Za-z]:/.test(logicalPath)
    ) {
      throw new Error("Invalid managed asset path");
    }
    const path = resolve(this.dataDir, logicalPath);
    if (!path.startsWith(`${this.dataDir}${sep}`))
      throw new Error("Asset escapes data directory");
    return path;
  }

  /** A tool call's readable full output: the process capture when present, else the complete payload. */
  toolOutputPath(assetIds: string[]): string | undefined {
    const paths = assetIds.flatMap((id) => {
      const asset = this.storage.assets.get(id);
      return asset ? [asset.logicalPath] : [];
    });
    const path =
      paths.find((item) => item.endsWith("/files/output.txt")) ??
      paths.find((item) => item.endsWith("/result.json"));
    return path && this.path(path);
  }

  async directory(logicalPath: string): Promise<string> {
    const path = this.path(logicalPath);
    await this.ensureDirectory(path);
    return path;
  }

  async write(input: WriteAsset): Promise<Asset> {
    this.assertOwnership(input);
    const path = this.path(input.logicalPath);
    if (
      this.storage.assets
        .list(input.conversationId)
        .some(
          (asset) =>
            asset.logicalPath === input.logicalPath && asset.eventId !== null,
        )
    )
      throw new Error("Cannot overwrite an event-linked asset");
    await this.ensureDirectory(dirname(path));
    const temp = `${path}.${createId("asset")}.tmp`;
    try {
      await writeFile(temp, input.content, { mode: 0o600, flag: "wx" });
      await rename(temp, path);
      return await this.register(input);
    } finally {
      await rm(temp, { force: true });
    }
  }

  async register(input: RegisterAsset): Promise<Asset> {
    this.assertOwnership(input);
    const path = this.path(input.logicalPath);
    await this.ensureDirectory(dirname(path));
    const info = await lstat(path);
    if (!info.isFile() || info.isSymbolicLink())
      throw new Error("Asset must be a regular file");
    await chmod(path, 0o600);
    const hash = createHash("sha256");
    let byteLength = 0;
    for await (const chunk of createReadStream(path)) {
      hash.update(chunk);
      byteLength += (chunk as Buffer).byteLength;
    }
    const digest = input.category === "bash_output" ? null : hash.digest("hex");
    const existing = this.storage.assets
      .list(input.conversationId)
      .find((asset) => asset.logicalPath === input.logicalPath);
    if (existing) {
      if (
        existing.toolCallId !== (input.toolCallId ?? null) ||
        (input.asyncBashId !== undefined &&
          existing.asyncBashId !== input.asyncBashId)
      )
        throw new Error("Asset already belongs to another producer");
      if (existing.eventId !== null || existing.asyncBashId !== null)
        return existing;
      return this.storage.assets.update(existing.id, {
        digest,
        byteLength,
        category: input.category,
        mediaType: input.mediaType ?? null,
      });
    }
    return this.storage.assets.insert({
      id: createId("asset"),
      conversationId: input.conversationId,
      eventId: null,
      toolCallId: input.toolCallId ?? null,
      asyncBashId: input.asyncBashId ?? null,
      category: input.category,
      logicalPath: input.logicalPath,
      digest,
      byteLength,
      mediaType: input.mediaType ?? null,
      createdAt: new Date().toISOString(),
    });
  }

  linkToEvent(assetIds: string[], eventId: string): void {
    for (const id of assetIds) this.storage.assets.update(id, { eventId });
  }

  async readImage(
    assetId: string,
  ): Promise<{ bytes: Buffer; mediaType: string } | null> {
    const asset = this.storage.assets.get(assetId);
    if (
      !asset ||
      asset.category !== "image" ||
      !this.storage.conversations.get(asset.conversationId) ||
      !asset.mediaType ||
      !["image/png", "image/jpeg", "image/gif", "image/webp"].includes(
        asset.mediaType,
      )
    )
      return null;
    return { bytes: await this.read(assetId), mediaType: asset.mediaType };
  }

  /** Bounded UTF-8 byte page. Never reads an entire output file. */
  async readTextPage(
    assetId: string,
    offset: number | undefined,
    limit: number,
  ): Promise<{
    text: string;
    offset: number;
    nextOffset: number;
    totalBytes: number;
  }> {
    const asset = this.storage.assets.get(assetId);
    if (!asset) throw new Error("Asset not found");
    if (
      !Number.isSafeInteger(limit) ||
      limit < 0 ||
      limit > 65536 ||
      (offset !== undefined && (!Number.isSafeInteger(offset) || offset < 0))
    )
      throw new Error("Invalid log page");
    const empty = { text: "", offset: 0, nextOffset: 0, totalBytes: 0 };
    let file;
    try {
      const path = this.path(asset.logicalPath);
      // Validate the managed directory chain without creating missing files.
      let current = this.dataDir;
      for (const part of [
        "",
        ...dirname(path).slice(this.dataDir.length).split(sep).filter(Boolean),
      ]) {
        if (part) current = resolve(current, part);
        const info = await lstat(current);
        if (!info.isDirectory() || info.isSymbolicLink())
          throw new Error("Invalid asset directory");
      }
      const info = await lstat(path);
      if (!info.isFile() || info.isSymbolicLink())
        throw new Error("Invalid asset file");
      file = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
      const totalBytes = (await file.stat()).size;
      const start = Math.min(
        offset ?? Math.max(0, totalBytes - limit),
        totalBytes,
      );
      const buffer = Buffer.alloc(Math.min(limit, totalBytes - start));
      const { bytesRead } = await file.read(buffer, 0, buffer.length, start);
      let from = 0;
      const continuation = (byte: number) => (byte & 0xc0) === 0x80;
      while (from < bytesRead && continuation(buffer[from]!)) from++;
      let end = bytesRead;
      if (end > from) {
        let lead = end - 1;
        while (lead > from && continuation(buffer[lead]!)) lead--;
        const byte = buffer[lead]!;
        const width =
          byte >= 0xf0 ? 4 : byte >= 0xe0 ? 3 : byte >= 0xc0 ? 2 : 1;
        if (end - lead < width) end = lead;
      }
      return {
        text: buffer.subarray(from, end).toString("utf8"),
        offset: start + from,
        nextOffset: start + end,
        totalBytes,
      };
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return empty;
      throw new Error("Unable to read log asset", { cause: error });
    } finally {
      await file?.close();
    }
  }

  async read(assetId: string): Promise<Buffer> {
    const asset = this.storage.assets.get(assetId);
    if (!asset) throw new MissingAssetError();
    try {
      await this.ensureDirectory(dirname(this.path(asset.logicalPath)));
      const info = await lstat(this.path(asset.logicalPath));
      if (!info.isFile() || info.isSymbolicLink())
        throw new Error("Asset must be a regular file");
      const bytes = await readFile(this.path(asset.logicalPath));
      if (
        asset.category !== "bash_output" &&
        asset.digest !== null &&
        createHash("sha256").update(bytes).digest("hex") !== asset.digest
      )
        throw new Error("Asset digest mismatch");
      return bytes;
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT")
        throw new MissingAssetError();
      throw error;
    }
  }

  async deleteConversationFiles(conversationIds: string[]): Promise<void> {
    for (const id of conversationIds) {
      this.assertSegment(id);
      const path = this.path(`conversations/${id}`);
      await this.ensureDirectory(dirname(path));
      await rm(path, { recursive: true, force: true });
    }
  }

  async cleanupOrphans(): Promise<void> {
    for (const conversation of this.storage.conversations.listAll()) {
      for (const asset of this.storage.assets.list(conversation.id)) {
        if (asset.eventId !== null) continue;
        if (asset.toolCallId && this.storage.toolCalls.get(asset.toolCallId))
          continue;
        if (asset.asyncBashId && this.storage.asyncBash.get(asset.asyncBashId))
          continue;
        await this.ensureDirectory(dirname(this.path(asset.logicalPath)));
        await rm(this.path(asset.logicalPath), { force: true });
        this.storage.assets.delete(asset.id);
      }
    }
  }

  /**
   * Removes `conversations/{id}` directories left by a crash between a fork's file copy
   * and its database commit. Only well-formed conversation IDs without a row are touched.
   */
  async removeUnownedConversationDirectories(): Promise<string[]> {
    const root = this.path("conversations");
    let names: string[];
    try {
      names = await readdir(root);
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return [];
      throw error;
    }
    const known = new Set(
      this.storage.conversations.identities().map(({ id }) => id),
    );
    const removed: string[] = [];
    for (const name of names) {
      if (!/^conv_[0-9A-Za-z]{26}$/.test(name) || known.has(name)) continue;
      const path = resolve(root, name);
      const info = await lstat(path).catch(() => undefined);
      if (!info?.isDirectory() || info.isSymbolicLink()) continue;
      await rm(path, { recursive: true, force: true });
      removed.push(name);
    }
    return removed;
  }

  private assertSegment(value: string): void {
    if (!/^[A-Za-z0-9_-]+$/.test(value))
      throw new Error("Invalid asset owner ID");
  }

  private assertOwnership(input: RegisterAsset): void {
    this.assertSegment(input.conversationId);
    const owner = input.asyncBashId ?? input.toolCallId;
    if (!owner)
      throw new Error("Asset requires a tool call or async bash owner");
    this.assertSegment(owner);
    const prefix = `conversations/${input.conversationId}/${input.asyncBashId ? "bash" : "tool-calls"}/${owner}/`;
    if (!input.logicalPath.startsWith(prefix))
      throw new Error("Asset path does not match its owner");
    this.path(input.logicalPath);
  }

  private async ensureDirectory(path: string): Promise<void> {
    await mkdir(this.dataDir, { recursive: true, mode: 0o700 });
    const parts = path.slice(this.dataDir.length).split(sep).filter(Boolean);
    let current = this.dataDir;
    for (const part of ["", ...parts]) {
      if (part) current = resolve(current, part);
      await mkdir(current, { mode: 0o700 }).catch(
        (error: NodeJS.ErrnoException) => {
          if (error.code !== "EEXIST") throw error;
        },
      );
      const info = await lstat(current);
      if (!info.isDirectory() || info.isSymbolicLink())
        throw new Error("Managed asset directory must not be a symlink");
      await chmod(current, 0o700);
    }
  }
}
