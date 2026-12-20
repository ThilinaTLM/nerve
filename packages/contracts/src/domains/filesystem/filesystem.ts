import { z } from "zod";

export const filesystemSignalSchema = z.enum([
  "git",
  "package",
  "workspace",
  "python",
  "rust",
  "go",
]);
export type FilesystemSignal = z.infer<typeof filesystemSignalSchema>;

export const filesystemEntrySchema = z.object({
  name: z.string().min(1),
  path: z.string().min(1),
  kind: z.literal("directory"),
  hidden: z.boolean(),
  signals: z.array(filesystemSignalSchema),
});
export type FilesystemEntry = z.infer<typeof filesystemEntrySchema>;

export const filesystemDirectoryResponseSchema = z.object({
  path: z.string().min(1),
  parent: z.string().min(1).optional(),
  signals: z.array(filesystemSignalSchema),
  entries: z.array(filesystemEntrySchema),
});
export type FilesystemDirectoryResponse = z.infer<
  typeof filesystemDirectoryResponseSchema
>;

export const filesystemDirectoryQuerySchema = z.object({
  path: z.string().optional(),
  showHidden: z.coerce.boolean().optional(),
});
export type FilesystemDirectoryQuery = z.infer<
  typeof filesystemDirectoryQuerySchema
>;

export const filesystemPlaceSchema = z.object({
  id: z.enum(["home", "desktop", "documents", "downloads", "projects"]),
  label: z.string().min(1),
  path: z.string().min(1),
});
export type FilesystemPlace = z.infer<typeof filesystemPlaceSchema>;

export const filesystemLocationSchema = z.object({
  kind: z.enum(["root", "drive", "volume", "removable", "network"]),
  label: z.string().min(1),
  path: z.string().min(1),
});
export type FilesystemLocation = z.infer<typeof filesystemLocationSchema>;

export const filesystemLocationsSchema = z.object({
  platform: z.enum(["linux", "darwin", "win32", "other"]),
  separator: z.enum(["/", "\\"]),
  home: z.string().min(1),
  caseInsensitive: z.boolean(),
  places: z.array(filesystemPlaceSchema),
  locations: z.array(filesystemLocationSchema),
});
export type FilesystemLocations = z.infer<typeof filesystemLocationsSchema>;

export const filesystemDirectoryCreateRequestSchema = z.object({
  parent: z.string().min(1),
  name: z.string().min(1),
});
export const filesystemDirectoryCreateResponseSchema = z.object({
  path: z.string().min(1),
});

export const filesystemProjectEntrySchema = z.object({
  name: z.string().min(1),
  path: z.string().min(1),
  kind: z.enum(["file", "directory", "other"]),
  symlink: z.boolean(),
  /** Matched by ignore rules (.gitignore, .ignore, Git excludes). */
  ignored: z.boolean().optional(),
});
export type FilesystemProjectEntry = z.infer<
  typeof filesystemProjectEntrySchema
>;

export const filesystemProjectEntriesQuerySchema = z.object({
  projectId: z.string().min(1),
  path: z.string().optional(),
  cursor: z.string().min(1).optional(),
  limit: z.coerce.number().int().positive().max(2_000).optional(),
});
export type FilesystemProjectEntriesQuery = z.infer<
  typeof filesystemProjectEntriesQuerySchema
>;

export const filesystemProjectEntriesResponseSchema = z.object({
  projectId: z.string().min(1),
  path: z.string(),
  entries: z.array(filesystemProjectEntrySchema),
  nextCursor: z.string().min(1).optional(),
});
export type FilesystemProjectEntriesResponse = z.infer<
  typeof filesystemProjectEntriesResponseSchema
>;

/** Maximum directories one client may ask the project monitor to watch. */
export const FILESYSTEM_PROJECT_MONITOR_MAX_DIRECTORIES = 512;

export const filesystemProjectMonitorSyncRequestSchema = z.object({
  projectId: z.string().startsWith("proj_"),
  directories: z
    .array(z.string().max(4_096))
    .max(FILESYSTEM_PROJECT_MONITOR_MAX_DIRECTORIES),
});
export type FilesystemProjectMonitorSyncRequest = z.infer<
  typeof filesystemProjectMonitorSyncRequestSchema
>;

export const filesystemProjectMonitorStateSchema = z.object({
  active: z.boolean(),
  degraded: z.boolean(),
  watchedDirectoryCount: z.number().int().nonnegative(),
});
export type FilesystemProjectMonitorState = z.infer<
  typeof filesystemProjectMonitorStateSchema
>;

export const filesystemProjectMonitorClearRequestSchema = z.object({
  projectId: z.string().startsWith("proj_"),
});

export const filesystemProjectRefreshRequestSchema = z.object({
  projectId: z.string().startsWith("proj_"),
});

export const monitorRefreshResponseSchema = z.object({
  /** False when no live client is monitoring this scope; nothing was refreshed. */
  active: z.boolean(),
  /** Monitor generation after the refresh; 0 when inactive. */
  generation: z.number().int().nonnegative(),
});
export type MonitorRefreshResponse = z.infer<
  typeof monitorRefreshResponseSchema
>;

export const filesystemProjectEntryCreateRequestSchema = z.object({
  projectId: z.string().min(1),
  parentPath: z.string().optional(),
  name: z.string().min(1),
  kind: z.enum(["file", "directory"]),
});
export type FilesystemProjectEntryCreateRequest = z.infer<
  typeof filesystemProjectEntryCreateRequestSchema
>;

export const filesystemProjectEntryCreateResponseSchema = z.object({
  entry: filesystemProjectEntrySchema,
});
export type FilesystemProjectEntryCreateResponse = z.infer<
  typeof filesystemProjectEntryCreateResponseSchema
>;

const projectRelativePathSchema = z.string().min(1).max(4_096);

/** Rename or move within the project. Fails when `to` exists. */
export const filesystemProjectEntryMoveRequestSchema = z.object({
  projectId: z.string().min(1),
  from: projectRelativePathSchema,
  to: projectRelativePathSchema,
});
export type FilesystemProjectEntryMoveRequest = z.infer<
  typeof filesystemProjectEntryMoveRequestSchema
>;

/** Copy a file or directory (recursively) within the project. Fails when `to` exists. */
export const filesystemProjectEntryCopyRequestSchema = z.object({
  projectId: z.string().min(1),
  from: projectRelativePathSchema,
  to: projectRelativePathSchema,
});
export type FilesystemProjectEntryCopyRequest = z.infer<
  typeof filesystemProjectEntryCopyRequestSchema
>;

/** Shared response for create, move, copy and upload. */
export const filesystemProjectEntryResponseSchema = z.object({
  entry: filesystemProjectEntrySchema,
});
export type FilesystemProjectEntryResponse = z.infer<
  typeof filesystemProjectEntryResponseSchema
>;

export const FILESYSTEM_PROJECT_DELETE_MAX_PATHS = 1_000;

/** Permanently delete entries. */
export const filesystemProjectEntriesDeleteRequestSchema = z.object({
  projectId: z.string().min(1),
  paths: z
    .array(projectRelativePathSchema)
    .min(1)
    .max(FILESYSTEM_PROJECT_DELETE_MAX_PATHS),
});
export type FilesystemProjectEntriesDeleteRequest = z.infer<
  typeof filesystemProjectEntriesDeleteRequestSchema
>;
export const filesystemProjectEntriesDeleteResponseSchema = z.object({
  deleted: z.array(z.string()),
});
export type FilesystemProjectEntriesDeleteResponse = z.infer<
  typeof filesystemProjectEntriesDeleteResponseSchema
>;

/** Moves entries to the daemon host's OS trash (recoverable there). */
export const filesystemProjectEntriesTrashRequestSchema = z.object({
  projectId: z.string().min(1),
  paths: z
    .array(projectRelativePathSchema)
    .min(1)
    .max(FILESYSTEM_PROJECT_DELETE_MAX_PATHS),
});
export type FilesystemProjectEntriesTrashRequest = z.infer<
  typeof filesystemProjectEntriesTrashRequestSchema
>;
export const filesystemProjectEntriesTrashResponseSchema = z.object({
  /** Paths moved to the trash; missing paths are skipped. */
  deleted: z.array(z.string()),
});
export type FilesystemProjectEntriesTrashResponse = z.infer<
  typeof filesystemProjectEntriesTrashResponseSchema
>;

/** Fuzzy project path search (quick open). Respects ignore rules. */
export const filesystemProjectPathSearchRequestSchema = z.object({
  projectId: z.string().min(1),
  query: z.string().max(1_024),
  limit: z.number().int().positive().max(500).optional(),
  kinds: z.array(z.enum(["file", "directory"])).optional(),
});
export type FilesystemProjectPathSearchRequest = z.infer<
  typeof filesystemProjectPathSearchRequestSchema
>;
export const filesystemProjectPathMatchSchema = z.object({
  path: z.string().min(1),
  kind: z.enum(["file", "directory"]),
  score: z.number(),
  /** Matched character indices into `path` for highlighting. */
  positions: z.array(z.number().int().nonnegative()),
});
export type FilesystemProjectPathMatch = z.infer<
  typeof filesystemProjectPathMatchSchema
>;
export const filesystemProjectPathSearchResponseSchema = z.object({
  matches: z.array(filesystemProjectPathMatchSchema),
  /** The index was still building or hit its entry budget. */
  incomplete: z.boolean(),
});
export type FilesystemProjectPathSearchResponse = z.infer<
  typeof filesystemProjectPathSearchResponseSchema
>;

/** Content search (grep) over project files. Respects ignore rules. */
export const filesystemProjectContentSearchRequestSchema = z.object({
  projectId: z.string().min(1),
  query: z.string().min(1).max(1_024),
  regex: z.boolean().optional(),
  caseSensitive: z.boolean().optional(),
  wholeWord: z.boolean().optional(),
  /** Glob patterns relative to the project root, e.g. `src/**`, `!*.test.ts`. */
  include: z.array(z.string().max(1_024)).max(64).optional(),
  exclude: z.array(z.string().max(1_024)).max(64).optional(),
  includeIgnored: z.boolean().optional(),
  maxResults: z.number().int().positive().max(10_000).optional(),
});
export type FilesystemProjectContentSearchRequest = z.infer<
  typeof filesystemProjectContentSearchRequestSchema
>;
export const filesystemProjectContentMatchSchema = z.object({
  line: z.number().int().positive(),
  /** Line text, truncated to a bounded preview length. */
  text: z.string(),
  /** Match ranges as UTF-16 [start, end) offsets into `text`. */
  ranges: z.array(z.tuple([z.number().int(), z.number().int()])),
});
export type FilesystemProjectContentMatch = z.infer<
  typeof filesystemProjectContentMatchSchema
>;
export const filesystemProjectContentFileResultSchema = z.object({
  path: z.string().min(1),
  matches: z.array(filesystemProjectContentMatchSchema),
});
export type FilesystemProjectContentFileResult = z.infer<
  typeof filesystemProjectContentFileResultSchema
>;
export const filesystemProjectContentSearchResponseSchema = z.object({
  files: z.array(filesystemProjectContentFileResultSchema),
  /** Result cap or time budget reached. */
  truncated: z.boolean(),
  searchedFiles: z.number().int().nonnegative(),
});
export type FilesystemProjectContentSearchResponse = z.infer<
  typeof filesystemProjectContentSearchResponseSchema
>;

/**
 * Project upload (HTTP `POST /api/filesystem/project/upload`, multipart/form-data).
 * Form fields: `projectId`, `path` (target directory, project-relative, "" = root),
 * optional `overwrite` ("true"), and one or more `files` parts. A part filename may
 * contain "/" separated subdirectories (folder drops); they are created under `path`.
 * Without `overwrite`, any existing target fails the whole request with 409
 * `PROJECT_ENTRY_EXISTS` before anything is written.
 */
export const FILESYSTEM_PROJECT_UPLOAD_MAX_FILE_BYTES = 50 * 1024 * 1024;
export const FILESYSTEM_PROJECT_UPLOAD_MAX_TOTAL_BYTES = 128 * 1024 * 1024;
export const FILESYSTEM_PROJECT_UPLOAD_MAX_FILES = 500;
export const filesystemProjectUploadResponseSchema = z.object({
  /** Written files, in request order. */
  entries: z.array(filesystemProjectEntrySchema),
});
export type FilesystemProjectUploadResponse = z.infer<
  typeof filesystemProjectUploadResponseSchema
>;

export const filesystemFileQuerySchema = z.object({
  projectId: z.string().min(1),
  path: z.string().min(1),
  line: z.coerce.number().int().positive().optional(),
});
export type FilesystemFileQuery = z.infer<typeof filesystemFileQuerySchema>;

export const filesystemFileResponseSchema = z.object({
  projectId: z.string().min(1),
  path: z.string().min(1),
  relativePath: z.string(),
  name: z.string().min(1),
  size: z.number().nonnegative(),
  mtimeMs: z.number().nonnegative(),
  /** `video`/`audio` carry no bytes; play them from `/api/filesystem/media`. */
  type: z.enum(["text", "image", "video", "audio", "binary"]),
  binary: z.boolean(),
  text: z.string().optional(),
  dataBase64: z.string().optional(),
  mimeType: z.string().optional(),
  lineStart: z.number().int().positive().optional(),
  targetLine: z.number().int().positive().optional(),
  truncated: z.boolean(),
  editable: z.boolean().optional(),
  revision: z
    .string()
    .regex(/^[a-f0-9]{64}$/)
    .optional(),
});
export type FilesystemFileResponse = z.infer<
  typeof filesystemFileResponseSchema
>;

export const filesystemFileSaveRequestSchema = z.object({
  projectId: z.string().min(1),
  path: z.string().min(1),
  text: z.string(),
  expectedRevision: z.string().regex(/^[a-f0-9]{64}$/),
});
export type FilesystemFileSaveRequest = z.infer<
  typeof filesystemFileSaveRequestSchema
>;

export const ATTACHMENT_UPLOAD_MAX_BYTES = 20 * 1024 * 1024;

export const attachmentUploadRequestSchema = z.object({
  name: z.string().max(1024).optional(),
  type: z.string().max(256).default("application/octet-stream"),
  dataBase64: z
    .string()
    .max(
      Math.ceil(ATTACHMENT_UPLOAD_MAX_BYTES / 3) * 4,
      "Attachments must be 20 MiB or smaller.",
    ),
});
export type AttachmentUploadRequest = z.infer<
  typeof attachmentUploadRequestSchema
>;

export const attachmentUploadResponseSchema = z.object({
  path: z.string().min(1),
});
export type AttachmentUploadResponse = z.infer<
  typeof attachmentUploadResponseSchema
>;

export const htmlPreviewResourceCategorySchema = z.enum([
  "script",
  "style",
  "image",
  "font",
]);
export type HtmlPreviewResourceCategory = z.infer<
  typeof htmlPreviewResourceCategorySchema
>;

export const htmlPreviewApprovalSchema = z.object({
  origin: z
    .string()
    .max(2_048)
    .refine((value) => {
      try {
        const url = new URL(value);
        return (
          (url.protocol === "https:" || url.protocol === "http:") &&
          url.origin === value
        );
      } catch {
        return false;
      }
    }, "Expected an exact HTTP(S) origin"),
  category: htmlPreviewResourceCategorySchema,
});
export type HtmlPreviewApproval = z.infer<typeof htmlPreviewApprovalSchema>;

export const htmlPreviewCreateRequestSchema = z.object({
  projectId: z.string().min(1),
  path: z.string().min(1).max(4_096),
  text: z.string().max(1_048_576),
  approvals: z.array(htmlPreviewApprovalSchema).max(128).optional(),
});
export type HtmlPreviewCreateRequest = z.infer<
  typeof htmlPreviewCreateRequestSchema
>;
export const htmlPreviewCreateResponseSchema = z.object({
  id: z.string().regex(/^[a-f0-9]{64}$/),
  url: z.string().regex(/^\/html-preview\/[a-f0-9]{64}\/document$/),
});
export type HtmlPreviewCreateResponse = z.infer<
  typeof htmlPreviewCreateResponseSchema
>;
export const htmlPreviewRevokeRequestSchema = z.object({
  id: z.string().regex(/^[a-f0-9]{64}$/),
});
export const htmlPreviewResourceMessageSchema = z.object({
  type: z.literal("nerve:html-preview-resource"),
  category: htmlPreviewResourceCategorySchema,
  url: z.string().max(4_096).url(),
});
