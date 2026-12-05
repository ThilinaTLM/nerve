import type { PackId, PackState } from "@nervekit/contracts/packs";
import type {
  ActivityHandle,
  ActivityProducerPort,
} from "../activity/activity.service.js";

/**
 * Mirrors user-facing pack downloads (speech and transcription models; their runtime downloads
 * with them) in the Activity inbox: progress, Cancel, Retry, then the outcome.
 * The pack service stays authoritative; this only reports.
 */
export class PackActivityProducer {
  readonly #handles = new Map<PackId, ActivityHandle>();

  constructor(
    private readonly activities: ActivityProducerPort,
    private readonly packs: {
      install(id: PackId): unknown;
      cancel(id: PackId): unknown;
    },
  ) {}

  report(pack: PackState): void {
    if (pack.kind === "runtime") return;
    let handle = this.#handles.get(pack.id);
    if (pack.status === "downloading") {
      if (!handle) {
        handle = this.activities.start(
          {
            kind: "packs.install",
            title: `Download ${pack.title}`,
            settingsPage: settingsPageFor(pack),
          },
          {
            cancel: async () => {
              await this.packs.cancel(pack.id);
            },
            retry: () => {
              this.packs.install(pack.id);
              const next = this.#handles.get(pack.id);
              if (!next) throw new Error(`${pack.title} did not start.`);
              return next.id;
            },
          },
        );
        this.#handles.set(pack.id, handle);
      }
      const total = pack.totalDownloadBytes;
      const received = Math.min(pack.receivedBytes ?? 0, total);
      handle.progress({
        status: "running",
        message: `${formatMegabytes(received)} of ${formatMegabytes(total)}`,
        ...(total > 0 ? { progress: { completed: received, total } } : {}),
      });
      return;
    }
    if (!handle) return;
    this.#handles.delete(pack.id);
    if (pack.status === "installed") handle.succeed();
    else if (pack.status === "failed")
      handle.fail({ message: pack.error ?? "The download failed." });
    else handle.cancelled();
  }
}

/** The Settings page that owns a model pack, so its Activity entry links to it. */
function settingsPageFor(pack: PackState): string {
  return pack.kind === "transcription-model" ? "dictation" : "read-aloud";
}

function formatMegabytes(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}
