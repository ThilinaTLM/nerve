import type { PackState } from "@nervekit/contracts/packs";

/** `103 MB`, `1.2 GB`, `512 KB`. */
export function formatPackBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
}

/** Download progress in percent, while downloading. */
export function packProgress(pack: PackState): number | undefined {
  if (pack.status !== "downloading") return undefined;
  const total = pack.totalDownloadBytes || pack.downloadBytes;
  if (!total) return undefined;
  return Math.min(100, Math.round(((pack.receivedBytes ?? 0) / total) * 100));
}

/** `Downloading · 46 MB of 115 MB`, while downloading. */
export function packDownloadingLine(pack: PackState): string {
  const total = pack.totalDownloadBytes || pack.downloadBytes;
  const received = Math.min(pack.receivedBytes ?? 0, total);
  return `Downloading · ${formatPackBytes(received)} of ${formatPackBytes(total)}`;
}

const SOURCE_NAMES: Record<string, string> = {
  "huggingface.co": "Hugging Face",
};

/** Where the model comes from: a short name, and the full URL for its tooltip and link. */
export function packSource(
  pack: PackState,
): { label: string; url: string } | undefined {
  if (!pack.source) return undefined;
  const url = /^[a-z][a-z0-9+.-]*:\/\//i.test(pack.source)
    ? pack.source
    : `https://${pack.source}`;
  let host: string;
  try {
    host = new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return { label: pack.source, url };
  }
  return { label: SOURCE_NAMES[host] ?? host, url };
}
