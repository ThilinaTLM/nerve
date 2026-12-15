import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { resolve } from "node:path";
import { Readable } from "node:stream";
import { mediaMimeType } from "@nervekit/contracts/filesystem";
import { ApplicationError } from "../../core/application-error.js";
import { normalizeIncomingFilePath } from "./filesystem.service.js";

export type ByteRange = { start: number; end: number };

/**
 * Parses a single-range `Range` header against a file size.
 * Returns `undefined` for no/malformed/multi-range headers (serve the full
 * body) and `"unsatisfiable"` when the range lies outside the file.
 */
export function parseByteRange(
  header: string | undefined,
  size: number,
): ByteRange | "unsatisfiable" | undefined {
  const match = /^bytes=(\d*)-(\d*)$/.exec(header?.trim() ?? "");
  if (!match) return undefined;
  const [, first = "", last = ""] = match;
  if (!first && !last) return undefined;
  if (!first) {
    const suffix = Number(last);
    if (suffix === 0 || size === 0) return "unsatisfiable";
    return { start: Math.max(0, size - suffix), end: size - 1 };
  }
  const start = Number(first);
  const end = last ? Number(last) : size - 1;
  if (last && end < start) return undefined;
  if (start >= size) return "unsatisfiable";
  return { start, end: Math.min(end, size - 1) };
}

function notFound(): ApplicationError {
  return new ApplicationError(404, "MEDIA_NOT_FOUND", "Media file not found.");
}

/** Streams a project media file with HTTP Range support. */
export async function openMediaResponse(
  input: {
    projectId: string | undefined;
    path: string | undefined;
    range?: string;
    ifNoneMatch?: string;
  },
  getProjectDirectory: (projectId: string) => string,
): Promise<Response> {
  if (!input.projectId || !input.path?.trim()) {
    throw new ApplicationError(
      400,
      "INVALID_MEDIA_REQUEST",
      "projectId and path are required.",
    );
  }
  const target = normalizeIncomingFilePath(
    resolve(getProjectDirectory(input.projectId)),
    input.path.trim(),
  );
  const mimeType = mediaMimeType(target);
  if (!mimeType) throw notFound();
  const info = await stat(target).catch(() => undefined);
  if (!info?.isFile()) throw notFound();

  const { size } = info;
  const etag = `W/"${size.toString(16)}-${Math.trunc(info.mtimeMs).toString(16)}"`;
  const headers = new Headers({
    "Content-Type": mimeType,
    "Accept-Ranges": "bytes",
    "X-Content-Type-Options": "nosniff",
    "Content-Disposition": "inline",
    ETag: etag,
    "Cache-Control": "private, no-cache",
  });

  const candidates = input.ifNoneMatch?.split(",").map((tag) => tag.trim());
  if (candidates?.includes(etag) || candidates?.includes("*"))
    return new Response(null, { status: 304, headers });

  const range = parseByteRange(input.range, size);
  if (range === "unsatisfiable") {
    headers.set("Content-Range", `bytes */${size}`);
    return new Response(null, { status: 416, headers });
  }
  const start = range?.start ?? 0;
  const end = range?.end ?? size - 1;
  const length = size === 0 ? 0 : end - start + 1;
  headers.set("Content-Length", String(length));
  if (range) headers.set("Content-Range", `bytes ${start}-${end}/${size}`);
  if (length === 0) return new Response(null, { status: 200, headers });

  // Readable.toWeb destroys the file stream when the web stream is cancelled
  // (the node adapter cancels it when the client disconnects).
  const body = Readable.toWeb(
    createReadStream(target, { start, end }),
  ) as ReadableStream<Uint8Array>;
  return new Response(body, { status: range ? 206 : 200, headers });
}
