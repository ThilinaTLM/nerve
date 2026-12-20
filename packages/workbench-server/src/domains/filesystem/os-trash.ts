import { execFile } from "node:child_process";
import { cp, mkdir, open, rename, rm } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, join } from "node:path";
import { promisify } from "node:util";
import { ApplicationError } from "../../core/application-error.js";

const run = promisify(execFile);

export type TrashCommand = {
  command: string;
  args: string[];
  env?: Record<string, string>;
};

const MAC_SCRIPT = [
  "on run argv",
  "repeat with p in argv",
  'tell application "Finder" to delete (POSIX file (contents of p) as alias)',
  "end repeat",
  "end run",
];

// Paths travel in an environment variable so no quoting rule applies to them.
const WINDOWS_SCRIPT = [
  "$ErrorActionPreference = 'Stop'",
  "Add-Type -AssemblyName Microsoft.VisualBasic",
  "foreach ($p in (ConvertFrom-Json $env:NERVE_TRASH_PATHS)) {",
  "  if (Test-Path -LiteralPath $p -PathType Container) {",
  "    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin')",
  "  } else {",
  "    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin')",
  "  }",
  "}",
].join("\n");

/** The command that trashes `paths` on `platform`; undefined on Linux-like systems without a command. */
export function buildTrashCommand(
  platform: NodeJS.Platform,
  paths: readonly string[],
): TrashCommand | undefined {
  if (platform === "darwin")
    return {
      command: "osascript",
      args: [...MAC_SCRIPT.flatMap((line) => ["-e", line]), ...paths],
    };
  if (platform === "win32")
    return {
      command: "powershell.exe",
      args: ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT],
      env: { NERVE_TRASH_PATHS: JSON.stringify(paths) },
    };
  if (platform === "linux")
    return { command: "gio", args: ["trash", "--", ...paths] };
  return undefined;
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

/** `YYYY-MM-DDThh:mm:ss` in local time, as the freedesktop trash spec asks. */
export function trashDeletionDate(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

/** The `.trashinfo` file body; the path is percent-encoded per segment. */
export function buildTrashInfo(absolutePath: string, date: Date): string {
  const encoded = absolutePath
    .split("/")
    .map((segment) => encodeURIComponent(segment))
    .join("/");
  return `[Trash Info]\nPath=${encoded}\nDeletionDate=${trashDeletionDate(date)}\n`;
}

export function xdgTrashDirectory(
  env: NodeJS.ProcessEnv = process.env,
  home = homedir(),
): string {
  const dataHome = env.XDG_DATA_HOME?.startsWith("/")
    ? env.XDG_DATA_HOME
    : join(home, ".local", "share");
  return join(dataHome, "Trash");
}

/** Freedesktop trash in the home trash directory (used when `gio` is missing). */
export async function trashIntoXdgDirectory(
  absolutePaths: readonly string[],
  trashDirectory = xdgTrashDirectory(),
  now = new Date(),
): Promise<void> {
  const filesDirectory = join(trashDirectory, "files");
  const infoDirectory = join(trashDirectory, "info");
  await mkdir(filesDirectory, { recursive: true, mode: 0o700 });
  await mkdir(infoDirectory, { recursive: true, mode: 0o700 });
  for (const path of absolutePaths) {
    const name = basename(path);
    // The info file is created exclusively, which reserves the trashed name.
    for (let attempt = 0; ; attempt++) {
      const candidate = attempt === 0 ? name : `${name}.${attempt + 1}`;
      const infoPath = join(infoDirectory, `${candidate}.trashinfo`);
      let handle;
      try {
        handle = await open(infoPath, "wx", 0o600);
      } catch (error) {
        if (
          error instanceof Error &&
          "code" in error &&
          error.code === "EEXIST"
        )
          continue;
        throw error;
      }
      try {
        await handle.writeFile(buildTrashInfo(path, now));
      } finally {
        await handle.close();
      }
      const target = join(filesDirectory, candidate);
      try {
        try {
          await rename(path, target);
        } catch (error) {
          if (
            !(
              error instanceof Error &&
              "code" in error &&
              error.code === "EXDEV"
            )
          )
            throw error;
          await cp(path, target, {
            recursive: true,
            dereference: false,
            verbatimSymlinks: true,
            errorOnExist: true,
            force: false,
          });
          await rm(path, { recursive: true, force: true });
        }
      } catch (error) {
        await rm(infoPath, { force: true });
        throw error;
      }
      break;
    }
  }
}

function isMissingCommand(error: unknown): boolean {
  return error instanceof Error && "code" in error && error.code === "ENOENT";
}

/** Moves absolute paths into the OS trash of the machine running the daemon. */
export async function moveToOsTrash(
  absolutePaths: readonly string[],
  platform: NodeJS.Platform = process.platform,
): Promise<void> {
  const command = buildTrashCommand(platform, absolutePaths);
  if (!command)
    throw new ApplicationError(
      501,
      "TRASH_UNSUPPORTED",
      `Moving to trash is not supported on ${platform}.`,
    );
  try {
    await run(command.command, command.args, {
      env: { ...process.env, ...command.env },
      windowsHide: true,
      timeout: 120_000,
    });
  } catch (error) {
    if (platform === "linux" && isMissingCommand(error)) {
      await trashIntoXdgDirectory(absolutePaths);
      return;
    }
    const detail =
      error instanceof Error && "stderr" in error && error.stderr
        ? String(error.stderr).trim()
        : error instanceof Error
          ? error.message
          : String(error);
    throw new ApplicationError(
      500,
      "TRASH_FAILED",
      `Could not move to trash: ${detail}`,
    );
  }
}
