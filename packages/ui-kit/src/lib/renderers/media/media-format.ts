/** A played or buffered span of a media file, in seconds. */
export type MediaTimeSpan = { start: number; end: number };

/** The part of `TimeRanges` the timeline reads. */
type TimeRangesLike = {
  readonly length: number;
  start(index: number): number;
  end(index: number): number;
};

function clockParts(seconds: number): [number, number, number] {
  const total = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
  return [
    Math.floor(total / 3600),
    Math.floor((total % 3600) / 60),
    total % 60,
  ];
}

/**
 * Media time as a clock: "0:07", "12:34", "1:02:03". `reference` (usually the
 * duration) switches to the hour format so a time and its total line up.
 */
export function formatMediaTime(seconds: number, reference = seconds): string {
  const [hours, minutes, secs] = clockParts(seconds);
  const pad = (value: number) => String(value).padStart(2, "0");
  if (hours > 0 || clockParts(reference)[0] > 0)
    return `${hours}:${pad(minutes)}:${pad(secs)}`;
  return `${minutes}:${pad(secs)}`;
}

/** Spoken position of a timeline: "0:12 of 0:42". */
export function mediaPositionText(current: number, duration: number): string {
  if (!Number.isFinite(duration) || duration <= 0)
    return formatMediaTime(current);
  return `${formatMediaTime(current, duration)} of ${formatMediaTime(duration)}`;
}

/** File size for readouts: "820 B", "12.4 KB", "1.2 GB". */
export function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 1024)
    return `${Math.max(0, Math.round(bytes || 0))} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/** Buffered ranges of a media element as sorted spans clamped to `duration`. */
export function bufferedSpans(
  ranges: TimeRangesLike | null | undefined,
  duration: number,
): MediaTimeSpan[] {
  if (!ranges || !Number.isFinite(duration) || duration <= 0) return [];
  const spans: MediaTimeSpan[] = [];
  for (let index = 0; index < ranges.length; index++) {
    const start = Math.max(0, Math.min(duration, ranges.start(index)));
    const end = Math.max(start, Math.min(duration, ranges.end(index)));
    if (end > start) spans.push({ start, end });
  }
  return spans.sort((left, right) => left.start - right.start);
}
