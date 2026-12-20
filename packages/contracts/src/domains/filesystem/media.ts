/** Previewable media kinds; the extension decides the kind. */
export type MediaKind = "image" | "video" | "audio";

/**
 * Media files Nerve previews, by lowercase extension. Video and audio are
 * formats Chromium plays; `.mkv` is best-effort (Matroska with codecs
 * Chromium decodes) and relies on the player's error state otherwise.
 */
export const MEDIA_MIME_BY_EXTENSION: Readonly<Record<string, string>> = {
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".bmp": "image/bmp",
  ".avif": "image/avif",
  ".mp4": "video/mp4",
  ".m4v": "video/mp4",
  ".webm": "video/webm",
  ".ogv": "video/ogg",
  ".mov": "video/quicktime",
  ".mkv": "video/x-matroska",
  ".mp3": "audio/mpeg",
  ".wav": "audio/wav",
  ".ogg": "audio/ogg",
  ".oga": "audio/ogg",
  ".opus": "audio/ogg",
  ".m4a": "audio/mp4",
  ".aac": "audio/aac",
  ".flac": "audio/flac",
  ".weba": "audio/webm",
  // Served for download and native preview; not a `MediaKind` (no player).
  ".pdf": "application/pdf",
};

function extensionOf(path: string): string {
  const clean = path.split(/[?#]/, 1)[0] ?? "";
  const base = clean.slice(
    Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\")) + 1,
  );
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot).toLowerCase() : "";
}

/** MIME type of a previewable media file, from its extension. */
export function mediaMimeType(path: string | undefined): string | undefined {
  if (!path) return undefined;
  return MEDIA_MIME_BY_EXTENSION[extensionOf(path)];
}

/** `image`, `video` or `audio` for a previewable media file, else undefined. */
export function mediaKind(path: string | undefined): MediaKind | undefined {
  const mime = mediaMimeType(path);
  if (!mime) return undefined;
  const kind = mime.slice(0, mime.indexOf("/"));
  return kind === "image" || kind === "video" || kind === "audio"
    ? kind
    : undefined;
}
