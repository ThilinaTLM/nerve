import type { FileDisplayMode } from "@nervekit/ui-kit/display/file-display";

export type HtmlPreviewViewModel = {
  url?: string;
  loading?: boolean;
  error?: string;
  blocked?: boolean;
};

export type FilePaneContent = {
  path: string;
  relativePath?: string;
  name: string;
  size: number;
  /** Modification time; versions the media URL so rewrites reload. */
  mtimeMs?: number;
  /** `video`/`audio` carry no bytes; they stream from the media URL. */
  type: "text" | "image" | "video" | "audio" | "binary";
  text?: string;
  dataBase64?: string;
  mimeType?: string;
  lineStart?: number;
  targetLine?: number;
  truncated?: boolean;
  editable?: boolean;
};

export type FilePaneViewModel = {
  path: string;
  line?: number;
  content?: FilePaneContent;
  draft?: string;
  dirty?: boolean;
  saving?: boolean;
  saveError?: string;
  displayMode?: FileDisplayMode;
  wrapLines?: boolean;
  loading: boolean;
  error?: string;
};

/** Streaming URL of a video or audio file, versioned by its `mtimeMs`. */
export type FileMediaUrl = (path: string, mtimeMs?: number) => string;
